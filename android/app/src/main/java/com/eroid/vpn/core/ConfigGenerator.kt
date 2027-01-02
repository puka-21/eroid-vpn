package com.eroid.vpn.core
import com.eroid.vpn.tr

import com.eroid.vpn.model.*
import com.google.gson.GsonBuilder
import com.google.gson.JsonArray
import com.google.gson.JsonObject
import java.io.File

internal const val AD_DOMAINS="doubleclick.net googleadservices.com googlesyndication.com googletagservices.com adservice.google.com google-analytics.com analytics.google.com app-measurement.com ads.yahoo.com ads.twitter.com ads.linkedin.com adfox.ru an.yandex.ru mc.yandex.ru mc.yandex.com metrika.yandex.ru ads.adfox.ru adriver.ru ad.mail.ru top.mail.ru pixel.vk.com ads.vk.com top-fwz1.mail.ru criteo.com criteo.net hotjar.com hotjar.io mouseflow.com scorecardresearch.com quantserve.com taboola.com outbrain.com adnxs.com rubiconproject.com pubmatic.com openx.net adsrvr.org smartadserver.com adform.net casalemedia.com adsymptotic.com amazon-adsystem.com unityads.unity3d.com ads.unity.com applovin.com applvn.com ads.mopub.com adcolony.com inmobi.com vungle.com chartboost.com analytics.tiktok.com app.adjust.com api.amplitude.com api.mixpanel.com api.segment.io"
class ProxySession(val port: Int, val password: String = java.util.UUID.randomUUID().toString()) {
    init { require(port in 1..65535 && password.length>=16) }
    fun inbound()=JsonObject().apply {
        addProperty("type","mixed")
        addProperty("tag","local-proxy")
        addProperty("listen","127.0.0.1")
        addProperty("listen_port",port)
        add("users",JsonArray().apply { add(JsonObject().apply {
            addProperty("username","eroid")
            addProperty("password",password)
        }) })
    }
    companion object {
        fun create()=java.net.ServerSocket().use { socket ->
            socket.bind(java.net.InetSocketAddress("127.0.0.1",0))
            ProxySession(socket.localPort)
        }
    }
}

class ConfigGenerator {

    private val gson = GsonBuilder().setPrettyPrinting().create()

    fun generateJson(node: Node, core: CoreConfig, rulesDir: File? = null, available: List<Node> = emptyList(), session:ProxySession?=null): String {
        val traffic = core.traffic
        require(!traffic.empty) { tr("Список для VPN пуст") }
        require(supportedNode(node)) { tr("Требуется защищённый профиль. Для VLESS включите TLS или Reality.") }
        require(validDnsAddress(core.dnsRemote) && validDnsAddress(core.dnsDirect))
        require(core.customBypassDomains.all { normalizeSite(it) == it })
        require(traffic.sites.all { normalizeSite(it) == it })
        val root = JsonObject()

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
                TrafficMode.ALL -> defaultDns(core)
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
                add("domain_suffix",gson.toJsonTree(AD_DOMAINS.split(' ')))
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
        if(core.localProxy){
            require(traffic.mode==TrafficMode.ALL)
            inbounds.add(requireNotNull(session).inbound())
        }else inbounds.add(tun)
        root.add("inbounds", inbounds)

        // 4. Outbounds
        val outbounds = JsonArray()
        if (node.type in setOf(NodeType.OPENCONNECT,NodeType.OPENVPN)) {
            root.add("endpoints",JsonArray().apply { add(buildNodeOutbound(node,core)) })
        } else if (node.type == NodeType.WIREGUARD) {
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
                defaultRoutes(rules, core)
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
                        val assigned = requireNotNull(byKey[id]) { tr("Назначенный сервер исчез") }
                        require(supportedNode(assigned))
                        val tag = "app-$index"
                        val dnsTag = "dns-$tag"
                        val resolvers = dns.getAsJsonArray("servers")
                        resolvers.add(resolvers[0].asJsonObject.deepCopy().apply {
                            addProperty("tag", dnsTag)
                            addProperty("detour", tag)
                        })
                        if (!dns.has("rules")) dns.add("rules", JsonArray())
                        dns.getAsJsonArray("rules").add(JsonObject().apply {
                            add("package_name", gson.toJsonTree(apps))
                            addProperty("server", dnsTag)
                        })
                        if (assigned.type in setOf(NodeType.WIREGUARD,NodeType.OPENCONNECT,NodeType.OPENVPN)) {
                            val item = com.google.gson.JsonParser.parseString(generateJson(assigned, core.copy(traffic = Traffic(),rules=emptyList(),localProxy=false))).asJsonObject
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
        GeoRules.attach(root,core,rulesDir)

        return gson.toJson(root)
    }

    private fun JsonObject.defaultDns(core: CoreConfig) {
        addProperty("reverse_mapping", true)
        val dnsRules = JsonArray()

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

    private fun JsonObject.defaultRoutes(rules: JsonArray, core: CoreConfig) {
        // Private addresses stay on the local network.
        rules.add(JsonObject().apply {
            addProperty("ip_is_private", true)
            addProperty("outbound", "direct")
        })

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
                when (v.type) {
                    "ws" -> obj.add("transport", JsonObject().apply {
                        addProperty("type","ws")
                        addProperty("path",v.path ?: "/")
                        v.host?.let { add("headers",JsonObject().apply { addProperty("Host",it) }) }
                    })
                    "grpc" -> obj.add("transport",JsonObject().apply {
                        addProperty("type","grpc")
                        addProperty("service_name",v.path.orEmpty())
                    })
                }
            }
            NodeType.TROJAN -> {
                val t = node.trojan ?: throw IllegalArgumentException("Missing Trojan config")
                obj.addProperty("type", "trojan")
                obj.addProperty("server", node.address)
                obj.addProperty("server_port", node.port)
                obj.addProperty("password", t.password)
                node.trojanTransport?.let { transport ->
                    require(transport.type in setOf("ws", "grpc"))
                    obj.add("transport", JsonObject().apply {
                        addProperty("type", transport.type)
                        if (transport.type == "grpc") {
                            addProperty("service_name", transport.path.orEmpty())
                        } else {
                            addProperty("path", transport.path ?: "/")
                            transport.host?.let { add("headers", JsonObject().apply { addProperty("Host", it) }) }
                        }
                    })
                }
                val tls = JsonObject().apply {
                    addProperty("enabled", true)
                    addProperty("server_name", t.sni ?: node.address)
                }
                obj.add("tls", tls)
            }
            else -> {
                val data = com.google.gson.JsonParser.parseString(requireNotNull(node.extra)).asJsonObject
                require(data["type"].asString in setOf("hysteria","hysteria2","anytls","tuic","vmess","snell","naive","http","ssh","openvpn-client","openconnect","shadowsocks"))
                data.addProperty("tag","proxy")
                return data
            }
        }
        return obj
    }
}
