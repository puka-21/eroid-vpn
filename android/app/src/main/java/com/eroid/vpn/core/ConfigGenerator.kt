package com.eroid.vpn.core

import com.eroid.vpn.model.*
import com.google.gson.GsonBuilder
import com.google.gson.JsonArray
import com.google.gson.JsonObject
import java.io.File

class ConfigGenerator {

    private val gson = GsonBuilder().setPrettyPrinting().create()

    fun generateJson(node: Node, core: CoreConfig, rulesDir: File? = null, available: List<Node> = emptyList()): String {
        val traffic = core.traffic
        require(!traffic.empty) { "Список для VPN пуст" }
        require(supportedNode(node)) { "Требуется защищённый профиль. Для VLESS включите TLS или Reality." }
        require(validDnsAddress(core.dnsRemote) && validDnsAddress(core.dnsDirect))
        require(core.customBypassDomains.all { normalizeSite(it) == it })
        require(traffic.sites.all { normalizeSite(it) == it })
        val root = JsonObject()

        val geoipFile = rulesDir?.let { File(it, "geoip-ru.srs") }
        val geositeFile = rulesDir?.let { File(it, "geosite-category-ru.srs") }
        val hasGeoip = traffic.mode == TrafficMode.ALL && core.enableGeoIpRu && geoipFile?.exists() == true
        val hasGeosite = traffic.mode == TrafficMode.ALL && core.enableGeoSiteRu && geositeFile?.exists() == true

        // 1. Log
        val log = JsonObject().apply {
            addProperty("disabled", true)
            addProperty("timestamp", true)
        }
        root.add("log", log)

        // 2. DNS
        val dns = JsonObject().apply {
            val servers = JsonArray().apply {
                fun resolver(tag: String, address: String) = JsonObject().apply {
                    val encrypted = address in setOf("8.8.8.8", "8.8.4.4", "1.1.1.1", "1.0.0.1")
                    addProperty("type", if (encrypted) "https" else "udp")
                    addProperty("tag", tag)
                    addProperty("server", address)
                    if (tag == "dns-remote") addProperty("detour", "proxy")
                }
                add(resolver("dns-remote", core.dnsRemote))
                add(resolver("dns-direct", core.dnsDirect))
            }
            add("servers", servers)

            when (traffic.mode) {
                TrafficMode.ALL -> defaultDns(core, hasGeosite)
                // The Android VPN only captures the allowed apps in this mode.
                TrafficMode.APPS -> addProperty("final", "dns-remote")
                TrafficMode.SITES -> {
                    addProperty("reverse_mapping", true)
                    add("rules", JsonArray().apply {
                        add(JsonObject().apply {
                            add("domain_suffix", gson.toJsonTree(traffic.sites))
                            addProperty("server", "dns-remote")
                        })
                    })
                    addProperty("final", "dns-direct")
                }
            }
            addProperty("strategy", "ipv4_only")
        }
        if (core.enableAdBlock) {
            val blocked = JsonArray()
            blocked.add(JsonObject().apply {
                addProperty("action","reject")
                add("domain_suffix",gson.toJsonTree("doubleclick.net googleadservices.com googlesyndication.com googletagservices.com adservice.google.com google-analytics.com analytics.google.com app-measurement.com ads.yahoo.com ads.twitter.com ads.linkedin.com adfox.ru an.yandex.ru mc.yandex.ru mc.yandex.com metrika.yandex.ru ads.adfox.ru adriver.ru ad.mail.ru top.mail.ru pixel.vk.com ads.vk.com top-fwz1.mail.ru criteo.com criteo.net hotjar.com hotjar.io mouseflow.com scorecardresearch.com quantserve.com taboola.com outbrain.com adnxs.com rubiconproject.com pubmatic.com openx.net adsrvr.org smartadserver.com adform.net casalemedia.com adsymptotic.com amazon-adsystem.com unityads.unity3d.com ads.unity.com applovin.com applvn.com ads.mopub.com adcolony.com inmobi.com vungle.com chartboost.com analytics.tiktok.com app.adjust.com api.amplitude.com api.mixpanel.com api.segment.io".split(' ')))
            })
            dns.getAsJsonArray("rules")?.let { blocked.addAll(it) }
            dns.add("rules",blocked)
        }
        root.add("dns", dns)

        // 3. Inbounds
        val inbounds = JsonArray()
        val tun = JsonObject().apply {
            addProperty("type", "tun")
            addProperty("tag", "tun-in")
            val addr = JsonArray().apply {
                add("172.19.0.1/30")
            }
            add("address", addr)
            addProperty("mtu", core.mtu)
            val stackName = if (core.stack.equals("mixed", ignoreCase = true) || core.stack.isBlank()) "gvisor" else core.stack
            addProperty("stack", stackName)
            addProperty("auto_route", true)
            addProperty("strict_route", true)
        }
        inbounds.add(tun)
        root.add("inbounds", inbounds)

        // 4. Outbounds
        val outbounds = JsonArray()
        if (node.type == NodeType.WIREGUARD) {
            val wg = requireNotNull(node.wireguard)
            val peer = mutableMapOf<String,Any>("address" to node.address, "port" to node.port,
                "public_key" to wg.peerPublicKey, "allowed_ips" to listOf("0.0.0.0/0", "::/0"))
            wg.preSharedKey?.let { peer["pre_shared_key"] = it }
            root.add("endpoints", gson.toJsonTree(listOf(mapOf("type" to "wireguard",
                "tag" to "proxy", "system" to false, "address" to wg.localAddress, "private_key" to wg.privateKey,
                "mtu" to wg.mtu, "peers" to listOf(peer)))))
        } else outbounds.add(buildNodeOutbound(node, core))

        // Direct outbound
        outbounds.add(JsonObject().apply {
            addProperty("type", "direct")
            addProperty("tag", "direct")
        })

        root.add("outbounds", outbounds)

        // 5. Route
        val route = JsonObject().apply {
            addProperty("auto_detect_interface", false)
            val defaultResolver = JsonObject().apply {
                addProperty("server", "dns-direct")
                addProperty("strategy", "ipv4_only")
            }
            add("default_domain_resolver", defaultResolver)

            if (hasGeoip || hasGeosite) {
                val ruleSets = JsonArray()
                if (hasGeoip) {
                    ruleSets.add(JsonObject().apply {
                        addProperty("tag", "geoip-ru")
                        addProperty("type", "local")
                        addProperty("format", "binary")
                        addProperty("path", geoipFile!!.absolutePath)
                    })
                }
                if (hasGeosite) {
                    ruleSets.add(JsonObject().apply {
                        addProperty("tag", "geosite-ru")
                        addProperty("type", "local")
                        addProperty("format", "binary")
                        addProperty("path", geositeFile!!.absolutePath)
                    })
                }
                add("rule_set", ruleSets)
            }

            val rules = JsonArray()

            // Identify HTTP, TLS and QUIC before evaluating domain rules.
            rules.add(JsonObject().apply {
                addProperty("action", "sniff")
                addProperty("timeout", if (traffic.mode == TrafficMode.SITES) "500ms" else "300ms")
            })

            // Hijack DNS
            rules.add(JsonObject().apply {
                addProperty("protocol", "dns")
                addProperty("action", "hijack-dns")
            })
            rules.add(JsonObject().apply {
                addProperty("port", 53)
                addProperty("action", "hijack-dns")
            })

            // Reject all IPv6 traffic immediately — nodes are IPv4-only
            rules.add(JsonObject().apply {
                addProperty("ip_version", 6)
                addProperty("action", "reject")
                addProperty("method", "default")
            })

            // Block QUIC (HTTP/3 via UDP 443) to force browsers to use TCP/TLS HTTP/2
            // which prevents ISP UDP throttling and ensures maximum speed and instant loading
            if (core.blockQuic && traffic.mode != TrafficMode.SITES) {
                rules.add(JsonObject().apply {
                    addProperty("action", "reject")
                    addProperty("method", "default")
                    addProperty("network", "udp")
                    addProperty("port", 443)
                })
                rules.add(JsonObject().apply {
                    addProperty("action", "reject")
                    addProperty("method", "default")
                    addProperty("protocol", "quic")
                })
            }

            if (traffic.mode == TrafficMode.ALL) {
                defaultRoutes(rules, core, hasGeoip, hasGeosite)
            } else {
                rules.add(JsonObject().apply {
                    addProperty("ip_is_private", true)
                    addProperty("outbound", "direct")
                })
                if (traffic.mode == TrafficMode.SITES) {
                    rules.add(JsonObject().apply {
                        add("domain_suffix", gson.toJsonTree(traffic.sites))
                        addProperty("outbound", "proxy")
                    })
                }
                if (traffic.mode == TrafficMode.APPS && !traffic.exclude && traffic.assigned.isNotEmpty()) {
                    val byKey = available.associateBy { it.key() }
                    val groups = traffic.apps.filter { it in traffic.assigned }.groupBy { traffic.assigned.getValue(it) }
                    groups.entries.forEachIndexed { index, (id, apps) ->
                        val assigned = requireNotNull(byKey[id]) { "Назначенный сервер исчез" }
                        require(supportedNode(assigned))
                        val tag = "app-$index"
                        if (assigned.type == NodeType.WIREGUARD) {
                            val item = com.google.gson.JsonParser.parseString(generateJson(assigned, core.copy(traffic = Traffic()))).asJsonObject
                                .getAsJsonArray("endpoints")[0].asJsonObject
                            item.addProperty("tag",tag)
                            if (!root.has("endpoints")) root.add("endpoints",JsonArray())
                            root.getAsJsonArray("endpoints").add(item)
                        } else outbounds.add(buildNodeOutbound(assigned,core).apply { addProperty("tag",tag) })
                        rules.add(JsonObject().apply {
                            add("package_name",gson.toJsonTree(apps))
                            addProperty("outbound",tag)
                        })
                    }
                }
                add("rules", rules)
                addProperty("final", if (traffic.mode == TrafficMode.SITES) "direct" else "proxy")
            }
        }
        root.add("route", route)

        return gson.toJson(root)
    }

    private fun JsonObject.defaultDns(core: CoreConfig, hasGeosite: Boolean) {
        addProperty("reverse_mapping", true)
        val dnsRules = JsonArray()

        if (hasGeosite) {
            dnsRules.add(JsonObject().apply {
                addProperty("rule_set", "geosite-ru")
                addProperty("server", "dns-direct")
            })
        }

        if (core.enableGeoSiteRu) {
            dnsRules.add(JsonObject().apply {
                val domains = JsonArray().apply {
                    listOf(
                        ".ru", ".su", ".xn--p1ai", "vk.com", "vk.ru", "mail.ru",
                        "yandex.ru", "ya.ru", "yandex.net", "yastatic.net", "yandex.com",
                        "tbank.ru", "tinkoff.ru", "t-static.ru", "cdn-tinkoff.ru",
                        "sberbank.ru", "sber.ru", "vtb.ru", "alfabank.ru", "alfa-bank.ru",
                        "gosuslugi.ru", "nalog.gov.ru", "mos.ru", "avito.ru", "avito.st",
                        "ozon.ru", "ozonusercontent.com", "wildberries.ru", "wb.ru",
                        "wbpay.ru", "wbbasket.ru", "2gis.ru", "2gis.com", "kinopoisk.ru",
                        "rutube.ru", "rzd.ru"
                    ).forEach { add(it) }
                }
                add("domain_suffix", domains)
                addProperty("server", "dns-direct")
            })
        }
        if (core.customBypassDomains.isNotEmpty()) {
            dnsRules.add(JsonObject().apply {
                val domains = JsonArray()
                core.customBypassDomains.forEach { domains.add(it) }
                add("domain_suffix", domains)
                addProperty("server", "dns-direct")
            })
        }
        add("rules", dnsRules)
        addProperty("final", "dns-remote")
    }

    private fun JsonObject.defaultRoutes(rules: JsonArray, core: CoreConfig, hasGeoip: Boolean, hasGeosite: Boolean) {
        // Private addresses stay on the local network.
        rules.add(JsonObject().apply {
            addProperty("ip_is_private", true)
            addProperty("outbound", "direct")
        })

        // Direct Russian IPs via offline GeoIP rule-set (e.g. Rostelecom, Yandex, etc.)
        if (hasGeoip) {
            rules.add(JsonObject().apply {
                addProperty("rule_set", "geoip-ru")
                addProperty("outbound", "direct")
            })
        }

        // Direct Russian sites via offline GeoSite rule-set
        if (hasGeosite) {
            rules.add(JsonObject().apply {
                addProperty("rule_set", "geosite-ru")
                addProperty("outbound", "direct")
            })
        }

        // Direct Russian services by domain list fallback
        if (core.enableGeoSiteRu) {
            rules.add(JsonObject().apply {
                val domains = JsonArray().apply {
                    listOf(
                        ".ru", ".su", ".xn--p1ai", "vk.com", "vk.ru", "mail.ru",
                        "yandex.ru", "ya.ru", "yandex.net", "yastatic.net", "yandex.com",
                        "tbank.ru", "tinkoff.ru", "t-static.ru", "cdn-tinkoff.ru",
                        "sberbank.ru", "sber.ru", "vtb.ru", "alfabank.ru", "alfa-bank.ru",
                        "gosuslugi.ru", "nalog.gov.ru", "mos.ru", "avito.ru", "avito.st",
                        "ozon.ru", "ozonusercontent.com", "wildberries.ru", "wb.ru",
                        "wbpay.ru", "wbbasket.ru", "2gis.ru", "2gis.com", "kinopoisk.ru",
                        "rutube.ru", "rzd.ru"
                    ).forEach { add(it) }
                }
                add("domain_suffix", domains)
                addProperty("outbound", "direct")
            })
        }

        // Custom bypass domains
        if (core.customBypassDomains.isNotEmpty()) {
            rules.add(JsonObject().apply {
                val domains = JsonArray()
                core.customBypassDomains.forEach { domains.add(it) }
                add("domain_suffix", domains)
                addProperty("outbound", "direct")
            })
        }

        add("rules", rules)
        addProperty("final", "proxy")
    }

    private fun buildNodeOutbound(node: Node, core: CoreConfig): JsonObject {
        val obj = JsonObject()
        obj.addProperty("tag", "proxy")

        when (node.type) {
            NodeType.VLESS -> {
                val v = node.vless ?: throw IllegalArgumentException("Missing VLESS config")
                obj.addProperty("type", "vless")
                obj.addProperty("server", node.address)
                obj.addProperty("server_port", node.port)
                obj.addProperty("uuid", v.uuid)
                obj.addProperty("packet_encoding", "xudp")
                if (!v.flow.isNullOrBlank()) {
                    obj.addProperty("flow", v.flow)
                }

                val chosenFp = if (!v.fp.isNullOrBlank()) v.fp else core.utlsFingerprint.ifBlank { "firefox" }

                if (v.security == "reality" || !v.pbk.isNullOrBlank()) {
                    val tls = JsonObject().apply {
                        addProperty("enabled", true)
                        addProperty("server_name", v.sni ?: node.address)
                        val utls = JsonObject().apply {
                            addProperty("enabled", true)
                            addProperty("fingerprint", chosenFp)
                        }
                        add("utls", utls)

                        val reality = JsonObject().apply {
                            addProperty("enabled", true)
                            addProperty("public_key", v.pbk.orEmpty())
                            if (!v.sid.isNullOrBlank()) {
                                addProperty("short_id", v.sid)
                            }
                        }
                        add("reality", reality)
                    }
                    obj.add("tls", tls)
                } else if (v.security == "tls") {
                    val tls = JsonObject().apply {
                        addProperty("enabled", true)
                        addProperty("server_name", v.sni ?: node.address)
                        val utls = JsonObject().apply {
                            addProperty("enabled", true)
                            addProperty("fingerprint", chosenFp)
                        }
                        add("utls", utls)
                    }
                    obj.add("tls", tls)
                }
            }
            NodeType.TROJAN -> {
                val t = node.trojan ?: throw IllegalArgumentException("Missing Trojan config")
                obj.addProperty("type", "trojan")
                obj.addProperty("server", node.address)
                obj.addProperty("server_port", node.port)
                obj.addProperty("password", t.password)
                val tls = JsonObject().apply {
                    addProperty("enabled", true)
                    addProperty("server_name", t.sni ?: node.address)
                }
                obj.add("tls", tls)
            }
            else -> error("Неподдерживаемый тип сервера")
        }
        return obj
    }
}
