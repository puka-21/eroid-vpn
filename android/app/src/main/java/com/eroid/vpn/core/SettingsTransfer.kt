package com.eroid.vpn.core

import com.eroid.vpn.model.*
import com.google.gson.GsonBuilder
import com.google.gson.JsonParser
import java.net.URI

private val transferGson = GsonBuilder().setPrettyPrinting().create()

fun validHwid(value: String): Boolean = value.length <= 128 && value.all {
    it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it in "-_.:"
}

// URI treats underscores as a registry authority and loses host, port and userInfo.
// Only local protocol links may use this narrow fallback. HTTPS stays strict.
internal data class LinkEndpoint(val user: String, val host: String, val port: Int)
internal fun linkEndpoint(uri: URI): LinkEndpoint? {
    if (uri.host != null) return LinkEndpoint(uri.userInfo ?: return null, uri.host, uri.port)
    val raw = uri.rawAuthority ?: return null
    if (raw.count { it == '@' } != 1) return null
    val endpoint = raw.substringAfter('@')
    val host = endpoint.substringBefore(':')
    if ('_' !in host || host.length > 253 || host.split('.').any {
        it.length !in 1..63 || it.startsWith('-') || it.endsWith('-') || !it.matches(Regex("[a-zA-Z0-9_-]+"))
    }) return null
    val port = if (':' in endpoint) endpoint.substringAfter(':').takeIf { it.matches(Regex("[0-9]{1,5}")) }
        ?.toInt()?.takeIf { it in 1..65535 } ?: return null else -1
    val user = java.net.URLDecoder.decode(raw.substringBefore('@').replace("+","%2B"), "UTF-8")
    if (user.isBlank() || user.any(Char::isISOControl)) return null
    return LinkEndpoint(user, host, port)
}

fun subscriptionLink(value: String): Boolean = runCatching {
    val target = if (value.startsWith("https:")) value else value.substringBefore('#')
    if(value.length>16384 || value.any(Char::isISOControl) || target.any(Char::isWhitespace))return false
    if (target.substringBefore("://") in Protocols.schemes) {
        return "://" in target && Protocols.link(value)?.let(::supportedNode) == true
    }
    val uri = URI(target)
    if (uri.scheme == "https") !uri.host.isNullOrBlank() && uri.rawUserInfo == null
    else uri.scheme in listOf("vless", "trojan", "wireguard","wg","awg") && linkEndpoint(uri) != null
}.getOrDefault(false)

// This allowlist is shared with the Windows client. Never export cached nodes,
// device identity, session data or arbitrary client configuration.
data class SettingsTransfer(
    val format: String, val platform: String, val theme: String,
    val routing: String, val sites: List<String>, val apps: List<String>,
    val geoSite: Boolean, val geoIp: Boolean, val adBlock: Boolean,
    val bypass: List<String>, val dns: String, val fingerprint: String,
    val links: List<String>, val android: AndroidOptions? = null, val exclude: Boolean = false
) {
    data class AndroidOptions(val mtu: Int, val stack: String, val blockQuic: Boolean, val dnsDirect: String)

    fun restore(current: AppSettings): AppSettings {
        val old = current.core
        val local = platform == "android"
        val mode = TrafficMode.valueOf(routing)
        val options = android.takeIf { local }
        val traffic = Traffic(
            mode = if (!local && mode == TrafficMode.APPS) old.traffic.mode else mode,
            apps = if (local) apps.distinct() else old.traffic.apps,
            sites = sites.distinct(), exclude = if(local) exclude else old.traffic.exclude,
            assigned = if(local) emptyMap() else old.traffic.assigned
        )
        val core = old.copy(
            traffic = traffic, localProxy=old.localProxy && traffic.mode==TrafficMode.ALL, enableAdBlock = adBlock,
            customBypassDomains = bypass, dnsRemote = dns, utlsFingerprint = fingerprint,
            mtu = options?.mtu ?: old.mtu, stack = options?.stack ?: old.stack,
            blockQuic = options?.blockQuic ?: old.blockQuic, dnsDirect = options?.dnsDirect ?: old.dnsDirect
        )
        val extra = links.distinct().filterNot { link -> current.subscriptions.any { it.url == link } }
        return current.copy(theme = AppTheme.valueOf(theme), core = core,
            subscriptions = current.subscriptions + extra.map { SubscriptionProfile(it) })
    }

    companion object {
        const val LIMIT = 1048576
        private const val FORMAT = "eroid-settings-v1"

        fun export(settings: AppSettings, includeLinks: Boolean): String {
            val c = settings.core
            val transfer = SettingsTransfer(FORMAT, "android", settings.theme.name,
                c.traffic.mode.name, c.traffic.sites, c.traffic.apps, false,
                false, c.enableAdBlock, c.customBypassDomains, c.dnsRemote, c.utlsFingerprint,
                if (includeLinks) settings.subscriptions.map { it.url }.filter(::subscriptionLink).distinct() else emptyList(),
                AndroidOptions(c.mtu, c.stack, c.blockQuic, c.dnsDirect), exclude = c.traffic.exclude)
            return transferGson.toJson(transfer).also { parse(it) }
        }

        private fun validDns(value: String) = validDnsAddress(value)

        fun parse(text: String): SettingsTransfer {
            require(text.toByteArray().size <= LIMIT)
            val root = JsonParser.parseString(text.removePrefix("\uFEFF")).asJsonObject
            for (key in listOf("geoSite", "geoIp", "adBlock")) require(root[key].asJsonPrimitive.isBoolean)
            for (key in listOf("apps", "sites", "links", "bypass")) {
                val values = root[key].asJsonArray
                require(values.size() <= 2048 && values.all { it.asJsonPrimitive.isString })
            }
            val data = transferGson.fromJson(root, SettingsTransfer::class.java)
            with(data) {
                require(format == FORMAT && platform in listOf("windows", "android"))
                AppTheme.valueOf(theme)
                TrafficMode.valueOf(routing)
                require(sites.all { normalizeSite(it) == it })
                require(bypass.all { normalizeSite(it) == it })
                require(validDns(dns) && fingerprint in listOf("chrome","firefox","safari","ios","random"))
                require(links.size <= 256 && links.all(::subscriptionLink))
                if (platform == "android") {
                    require(apps.all { id -> id.length in 1..255 && id.all { it.isLetterOrDigit() || it in "._" } })
                    val options = requireNotNull(android)
                    require(options.mtu in 1280..9000 && options.stack in listOf("mixed", "system", "gvisor"))
                    require(validDns(options.dnsDirect))
                }
            }
            return data
        }
    }
}
