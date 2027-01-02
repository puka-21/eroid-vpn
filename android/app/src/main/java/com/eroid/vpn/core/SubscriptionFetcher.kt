package com.eroid.vpn.core
import com.eroid.vpn.tr

import okio.ByteString.Companion.decodeBase64
import com.eroid.vpn.model.*
import com.google.gson.JsonParser
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import java.net.URI
import java.net.URLDecoder
import java.nio.charset.StandardCharsets
import java.util.concurrent.TimeUnit

class SubscriptionFetcher() {

    private val client = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .followRedirects(false)
        .followSslRedirects(false)
        .callTimeout(30, TimeUnit.SECONDS)
        .build()

    internal fun request(url: String, hwid: String?): Request {
        require(subscriptionLink(url) && url.startsWith("https://"))
        val builder = Request.Builder().url(url).header("User-Agent", "EROID-VPN/1.8")
        if (!hwid.isNullOrEmpty()) {
            require(validHwid(hwid))
            builder.header("X-HWID", hwid)
        }
        return builder.build()
    }

    suspend fun fetch(url: String, customHwid: String? = null): FetchResult = withContext(Dispatchers.IO) {
        if (url.isBlank()) return@withContext FetchResult.Error(tr("Добавьте ссылку на подписку."))
        try {
            if (!url.startsWith("https://")) {
                val nodes = parseNodes(url)
                return@withContext if (nodes.isEmpty()) FetchResult.Error(tr("Некорректная ссылка на сервер."))
                else FetchResult.Success(nodes, "", false, false)
            }
            client.newCall(request(url, customHwid)).execute().use { response ->
                if (!response.isSuccessful) {
                    return@withContext FetchResult.Error("HTTP Error: ${response.code}")
                }

                val maxDevices = response.header("X-Hwid-Max-Devices-Reached")?.toBoolean() ?: false
                val notSupported = response.header("X-Hwid-Not-Supported")?.toBoolean() ?: false
                val announceHeader = response.header("Announce")

                val source = requireNotNull(response.body).source()
                if (source.request(2_097_153L)) return@withContext FetchResult.Error(tr("Подписка превышает 2 МиБ"))
                val rawBody = source.readUtf8()
                val trimmed = rawBody.removePrefix("\uFEFF").trim()

                val textToParse = if (trimmed.startsWith("[") || trimmed.startsWith("{") || trimmed.contains("proxies:") || trimmed.contains("://")) {
                    trimmed
                } else {
                    tryDecodeBase64(trimmed)
                }

                val hasLimitInBody = textToParse.contains("Лимит устройств") ||
                        textToParse.contains("максимального количества устройств") ||
                        rawBody.contains("X-Hwid-Max-Devices-Reached")
                val isLimit = maxDevices || hasLimitInBody

                var announce = announceHeader
                if (announce?.startsWith("base64:") == true) {
                    announce = tryDecodeBase64(announce.removePrefix("base64:"))
                }

                val nodes = parseNodes(textToParse).take(512)

                if (nodes.isEmpty()) {
                    if (isLimit) {
                        return@withContext FetchResult.Error(tr("Провайдер сообщил о лимите устройств. Обратитесь к нему для уточнения."))
                    } else if (textToParse.contains("Приложение не подходит")) {
                        return@withContext FetchResult.Error(tr("Провайдер не поддерживает этот клиент."))
                    } else {
                        return@withContext FetchResult.Error(tr("Сервер не вернул доступных узлов для подключения."))
                    }
                }

                FetchResult.Success(
                    nodes = nodes,
                    hwidUsed = "",
                    isDeviceLimitReached = isLimit,
                    isHwidNotSupported = notSupported,
                    announce = announce,
                    usage = Quota.parse(response.header("Subscription-Userinfo"))
                )
            }
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (_: IllegalArgumentException) {
            FetchResult.Error(tr("Проверьте ссылку на подписку. Она должна начинаться с https:// без логина и пароля."))
        } catch (_: Exception) {
            FetchResult.Error(tr("Не удалось загрузить подписку. Проверьте сеть и повторите попытку."))
        }
    }

    private fun tryDecodeBase64(input: String): String {
        val cleaned = input.trim().replace("\r", "").replace("\n", "")
        return try {
            cleaned.decodeBase64()?.utf8() ?: input
        } catch (_: Exception) {
            input
        }
    }

    fun parseNodes(text: String): List<Node> {
        val cleaned=text.trim().removePrefix("\uFEFF")
        val trimmedText=if(cleaned.none{it==':'} && !cleaned.startsWith("{") && !cleaned.startsWith("["))tryDecodeBase64(cleaned).trim() else cleaned
        if (trimmedText.contains("proxies:") && !trimmedText.startsWith("{") && !trimmedText.startsWith("[")) {
            Protocols.yaml(trimmedText)?.let { return parseRemnawaveJson(it.toString()) }
        }
        if (trimmedText.startsWith("[") || trimmedText.startsWith("{")) {
            val jsonNodes = parseRemnawaveJson(trimmedText)
            if (jsonNodes.isNotEmpty()) {
                return jsonNodes
            }
        }

        val result = mutableListOf<Node>()
        val lines = trimmedText.lineSequence().take(4096)

        for (line in lines) {
            val trimmed = line.trim()
            if (trimmed.length > 16384 || trimmed.isEmpty() || trimmed.startsWith("#")) continue

            try {
                when {
                    trimmed.startsWith("vless://") -> parseVless(trimmed)?.let { result.add(it) }
                    trimmed.startsWith("trojan://") -> parseTrojan(trimmed)?.let { result.add(it) }
                    trimmed.substringBefore("://") in setOf("wireguard","wg","awg") -> parseWireguard(trimmed)?.let { result.add(it) }
                    else -> Protocols.link(trimmed)?.let { result.add(it) }
                }
            } catch (_: Exception) {
                // skip malformed entries
            }
        }
        return result.filter(::supportedNode).take(512)
    }

    private fun com.google.gson.JsonObject?.str(vararg names: String): String? =
        names.firstNotNullOfOrNull { key -> this?.get(key)?.takeIf { it.isJsonPrimitive }?.asString?.takeIf { it.isNotBlank() } }

    fun parseRemnawaveJson(jsonStr: String): List<Node> {
        val root = runCatching { JsonParser.parseString(jsonStr) }.getOrNull() ?: return emptyList()
        val list = mutableListOf<Node>()
        for (element in if (root.isJsonArray) root.asJsonArray else listOf(root)) {
            if (!element.isJsonObject) continue
            val item = element.asJsonObject
            val outbounds = listOf("outbounds","endpoints","proxies").flatMap { key ->
                item[key]?.takeIf{it.isJsonArray}?.asJsonArray?.toList().orEmpty()
            }.ifEmpty{listOf(element)}
            for (entry in outbounds) {
                if (!entry.isJsonObject) continue
                try {
                    val ob = entry.asJsonObject
                    val proto = ob.str("protocol", "type")?.lowercase() ?: continue
                    if (proto !in listOf("vless","trojan") || item.has("proxies")) {
                        if(proto=="vmess" && ob.has("settings")) {
                            for (endpoint in ob.getAsJsonObject("settings").getAsJsonArray("vnext")) {
                                val server=endpoint.asJsonObject
                                for (v in server.getAsJsonArray("users")) {
                                    val user=v.asJsonObject
                                    val merged=com.google.gson.JsonObject().apply {
                                        addProperty("type","vmess")
                                        addProperty("server",server.str("address"))
                                        addProperty("port",server.str("port"))
                                        addProperty("id",user.str("id"))
                                        addProperty("scy",user.str("security"))
                                        addProperty("aid",user.str("alterId"))
                                        add("streamSettings",ob["streamSettings"])
                                    }
                                    Protocols.profile(merged,ob.str("tag") ?: item.str("remarks"))?.let(list::add)
                                    if(list.size>=512)return list
                                }
                            }
                        } else Protocols.profile(ob,item.str("remarks","name"))?.let(list::add)
                        if(list.size>=512)return list
                        continue
                    }
                    val title = item.str("remarks", "name")
                    val tag = ob.str("remarks","tag")?.takeUnless { it.lowercase() in listOf("proxy","outbound") }
                    val name = if (outbounds.size > 1) tag ?: title else title ?: tag
                    val stream = ob.getAsJsonObject("streamSettings")
                    val tls = stream?.getAsJsonObject("tlsSettings") ?: ob.getAsJsonObject("tls")
                    val reality = stream?.getAsJsonObject("realitySettings") ?: tls?.getAsJsonObject("reality")
                    val sec = stream.str("security") ?: when {
                        tls.str("enabled") != "true" -> "none"
                        reality.str("enabled") == "true" -> "reality"
                        else -> "tls"
                    }
                    val pbk = reality.str("publicKey","public_key","password").takeIf { sec == "reality" }
                    val sni = reality.str("serverName") ?: tls.str("serverName","server_name")
                    val fp = reality.str("fingerprint") ?: tls.str("fingerprint") ?: tls?.getAsJsonObject("utls").str("fingerprint") ?: "chrome"
                    val tr = ob.getAsJsonObject("transport")
                    val net = (stream.str("network") ?: tr.str("type") ?: "tcp").lowercase()
                    if (net !in listOf("ws","grpc","tcp","raw")) continue
                    val ws = stream?.getAsJsonObject("wsSettings") ?: tr
                    val grpc = stream?.getAsJsonObject("grpcSettings") ?: tr
                    val path = if (net == "grpc") grpc.str("serviceName","service_name") else ws.str("path")
                    val host = ws.str("host") ?: ws?.getAsJsonObject("headers").str("Host","host")
                    val servers = ob.getAsJsonObject("settings")?.getAsJsonArray(if (proto=="vless") "vnext" else "servers")
                    for (endpoint in servers ?: listOf(entry)) {
                        if (!endpoint.isJsonObject) continue
                        val server = endpoint.asJsonObject
                        val address = server.str("address","server") ?: continue
                        val port = (server.str("server_port","port") ?: "443").toIntOrNull() ?: continue
                        for (value in server["users"]?.takeIf { it.isJsonArray }?.asJsonArray ?: listOf(endpoint)) {
                            if (!value.isJsonObject) continue
                            val user = value.asJsonObject
                            val node = if (proto=="vless") {
                                val id = user.str("id","uuid") ?: continue
                                Node(name=name ?: address, address=address, port=port, type=NodeType.VLESS,
                                    rawUri="vless://$id@$address:$port",
                                    vless=VlessConfig(uuid=id,flow=user.str("flow"),security=sec,sni=sni ?: address,fp=fp,
                                        pbk=pbk,sid=reality.str("shortId","short_id"),type=net,path=path,host=host))
                            } else {
                                if (sec!="tls") continue
                                val password = user.str("password") ?: continue
                                Node(name=name ?: address,address=address,port=port,type=NodeType.TROJAN,
                                    rawUri="trojan://$password@$address:$port",trojan=TrojanConfig(password=password,sni=sni ?: address),
                                    trojanTransport=when(net) {
                                        "ws" -> TrojanTransport(net,path,host)
                                        "grpc" -> TrojanTransport(net,path,null)
                                        else -> null
                                    })
                            }
                            if (supportedNode(node)) list.add(node)
                            if (list.size >= 512) return list
                        }
                    }
                } catch (_: Exception) {
                    // Ignore only this outbound. Later profiles may still be valid.
                }
            }
        }
        return list
    }

    private fun parseVless(uriString: String): Node? {
        val uri = URI(uriString.substringBefore('#').replace(" ","%20"))
        val (userInfo, host, explicitPort) = linkEndpoint(uri) ?: return null
        if (host == "0.0.0.0" || userInfo == "00000000-0000-0000-0000-000000000000") {
            return null
        }
        val port = if (explicitPort != -1) explicitPort else 443

        val queryParams = parseQuery(uri.rawQuery)
        val name = uriString.substringAfter('#',"").takeIf { it.isNotBlank() }?.let { URLDecoder.decode(it.replace("+","%2B"), StandardCharsets.UTF_8.name()) } ?: "$host:$port"

        val vless = VlessConfig(
            uuid = userInfo,
            flow = queryParams["flow"],
            security = queryParams["security"]?.lowercase() ?: "none",
            sni = queryParams["sni"] ?: queryParams["peer"],
            fp = queryParams["fp"] ?: "chrome",
            pbk = queryParams["pbk"] ?: queryParams["publicKey"] ?: queryParams["public_key"],
            sid = queryParams["sid"] ?: queryParams["shortId"],
            spx = queryParams["spx"],
            path = queryParams["serviceName"] ?: queryParams["path"],
            host = queryParams["host"],
            type = queryParams["type"] ?: "tcp"
        )

        return Node(
            name = name,
            address = host,
            port = port,
            type = NodeType.VLESS,
            rawUri = uriString,
            vless = vless
        )
    }

    private fun parseTrojan(uriString: String): Node? {
        val uri = URI(uriString.substringBefore('#').replace(" ","%20"))
        val (password, host, explicitPort) = linkEndpoint(uri) ?: return null
        if (host == "0.0.0.0") {
            return null
        }
        val port = if (explicitPort != -1) explicitPort else 443

        val queryParams = parseQuery(uri.rawQuery)
        val name = uriString.substringAfter('#',"").takeIf { it.isNotBlank() }?.let { URLDecoder.decode(it.replace("+","%2B"), StandardCharsets.UTF_8.name()) } ?: "$host:$port"

        val transport = when (queryParams["type"]?.lowercase() ?: "tcp") {
            "tcp", "raw" -> null
            "ws" -> {
                if (queryParams["host"]?.any(Char::isISOControl) == true) return null
                TrojanTransport("ws",queryParams["path"],queryParams["host"])
            }
            "grpc" -> TrojanTransport("grpc",queryParams["serviceName"] ?: queryParams["path"],null)
            else -> return null
        }
        val trojan = TrojanConfig(
            password = password,
            sni = queryParams["sni"] ?: queryParams["peer"],
            fp = queryParams["fp"] ?: "chrome"
        )

        return Node(
            name = name,
            address = host,
            port = port,
            type = NodeType.TROJAN,
            rawUri = uriString,
            trojan = trojan, trojanTransport = transport
        )
    }

    private fun parseWireguard(uriString: String): Node? {
        val uri = URI(uriString.substringBefore('#').replace(" ","%20"))
        val (privateKey, host, explicitPort) = linkEndpoint(uri) ?: return null
        val port = if (explicitPort != -1) explicitPort else 51820
        val queryParams = parseQuery(uri.rawQuery)
        val name = uriString.substringAfter('#',"").takeIf { it.isNotBlank() }?.let { URLDecoder.decode(it.replace("+","%2B"), StandardCharsets.UTF_8.name()) } ?: "WireGuard $host"

        val peerPublicKey = queryParams["publickey"] ?: queryParams["peer_public_key"] ?: queryParams["pubkey"] ?: ""
        val localAddress = queryParams["ip"]?.split(",") ?: listOf("10.0.0.2/32")

        val wg = WireguardConfig(
            privateKey = privateKey,
            peerPublicKey = peerPublicKey,
            localAddress = localAddress,
            mtu = queryParams["mtu"]?.toIntOrNull() ?: 1420
        )

        return Node(
            name = name,
            address = host,
            port = port,
            type = NodeType.WIREGUARD,
            rawUri = uriString,
            wireguard = wg
        )
    }

    private fun parseQuery(query: String?): Map<String, String> {
        if (query.isNullOrEmpty()) return emptyMap()
        val result = mutableMapOf<String, String>()
        for (param in query.split("&")) {
            val parts = param.split("=", limit = 2)
            if (parts.isNotEmpty()) {
                val key = parts[0]
                val value = if (parts.size > 1) URLDecoder.decode(parts[1].replace("+","%2B"), StandardCharsets.UTF_8.name()) else ""
                result[key] = value
            }
        }
        return result
    }

    sealed class FetchResult {
        data class Success(
            val nodes: List<Node>,
            val hwidUsed: String,
            val isDeviceLimitReached: Boolean,
            val isHwidNotSupported: Boolean,
            val announce: String? = null,
            val usage: Quota? = null
        ) : FetchResult()

        data class Error(val message: String) : FetchResult()
    }
}
