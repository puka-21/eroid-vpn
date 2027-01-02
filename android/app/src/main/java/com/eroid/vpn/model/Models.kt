package com.eroid.vpn.model
import com.eroid.vpn.tr

import com.google.gson.annotations.SerializedName
import java.io.Serializable

enum class NodeType {
    VLESS,
    WIREGUARD,
    TROJAN,
    SHADOWSOCKS, HYSTERIA, HYSTERIA2, TUIC, VMESS, ANYTLS, SNELL, NAIVE, HTTPS_PROXY, SSH, OPENCONNECT, OPENVPN,
    UNKNOWN
}

data class VlessConfig(
    val uuid: String,
    val flow: String? = null,
    val security: String = "none",
    val sni: String? = null,
    val fp: String = "chrome",
    val pbk: String? = null,
    val sid: String? = null,
    val spx: String? = null,
    val path: String? = null,
    val host: String? = null,
    val type: String = "tcp"
) : Serializable

data class WireguardConfig(
    val privateKey: String,
    val peerPublicKey: String,
    val localAddress: List<String> = listOf("10.0.0.2/32"),
    val preSharedKey: String? = null,
    val mtu: Int = 1420,
    val reserved: List<Int>? = null
) : Serializable

data class TrojanConfig(
    val password: String,
    val sni: String? = null,
    val fp: String = "chrome",
    val alpn: List<String>? = null
) : Serializable

data class TrojanTransport(val type: String, val path: String?, val host: String?) : Serializable

data class Node(
    val name: String,
    val address: String,
    val port: Int,
    val type: NodeType,
    val rawUri: String,
    var pingMs: Long? = null,
    val vless: VlessConfig? = null,
    val wireguard: WireguardConfig? = null,
    val trojan: TrojanConfig? = null,
    val extra: String? = null,
    val trojanTransport: TrojanTransport? = null
) : Serializable

val Node.udpOnly: Boolean get() = when (type) {
    NodeType.HYSTERIA,NodeType.HYSTERIA2,NodeType.TUIC,NodeType.WIREGUARD -> true
    NodeType.NAIVE -> extra?.contains("\"quic\":true")==true
    NodeType.OPENVPN -> extra?.contains("\"network\":\"udp\"")==true
    else -> false
}

enum class AppTheme(val displayName: String) {
    NORDIC("EROID Lime"),
    GLASS("Aurora Glass"),
    OLED("Void OLED"),
    CYBERPUNK("Cyberpunk Neon"),
    EMERALD("Emerald Mint"),
    TOKYO("Tokyo Night")
}

enum class TrafficMode {
    ALL, APPS, SITES;
    val title:String get()=when(this){
        ALL->tr("Весь трафик")
        APPS->tr("Приложения")
        SITES->tr("Сайты")
    }
}

data class Traffic(
    val mode: TrafficMode = TrafficMode.ALL,
    val apps: List<String> = emptyList(),
    val sites: List<String> = emptyList(),
    val exclude: Boolean = false,
    val assigned: Map<String,String> = emptyMap()
) : Serializable {
    val summary: String get() = when (mode) {
        TrafficMode.ALL -> mode.title
        TrafficMode.APPS -> if (exclude) tr("Кроме приложений · {0}", apps.size) else tr("Только приложения · {0}", apps.size)
        TrafficMode.SITES -> tr("Только сайты · {0}", sites.size)
    }

    val empty: Boolean get() = when (mode) {
        TrafficMode.ALL -> false
        TrafficMode.APPS -> !exclude && apps.isEmpty()
        TrafficMode.SITES -> sites.isEmpty()
    }
}

data class CoreConfig(
    val traffic: Traffic = Traffic(),
    var stack: String = "gvisor",
    var utlsFingerprint: String = "chrome",
    var mtu: Int = 1420,
    val localProxy:Boolean = false,
    val batterySaver:Boolean = false,
    val rules: List<com.eroid.vpn.core.GeoRule> = emptyList(),
    var reconnect: Boolean = false,
    var fallback: String? = null,
    var enableAdBlock: Boolean = false,
    var blockQuic: Boolean = true,
    var dnsRemote: String = "8.8.8.8",
    var dnsDirect: String = "1.1.1.1",
    var customBypassDomains: List<String> = emptyList()
) : Serializable

data class SubscriptionProfile(
    val url: String,
    val servers: List<Node> = emptyList(),
    val hwid: String? = null,
    val usage: Quota? = null
) : Serializable

data class AppSettings(
    val accent: Long = 0,
    val checkUpdates: Boolean = false,
    val autoBest: Boolean = false,
    val favorites: List<String> = emptyList(),
    val sorting: Int = 0,
    val triggers: List<String> = emptyList(),
    val reminders: Boolean = false,
    var subscriptionUrl: String = "",
    var selectedNodeIndex: Int = 0,
    var theme: AppTheme = AppTheme.NORDIC,
    var core: CoreConfig = CoreConfig(),
    var nodes: MutableList<Node> = mutableListOf(), // cache used before 1.1
    val subscriptions: List<SubscriptionProfile> = emptyList()
) : Serializable {
    fun withProfiles(profiles: List<SubscriptionProfile>): AppSettings {
        // Hold the selection in its original subscription even when another one changes size.
        var offset = selectedNodeIndex
        val source = subscriptions.firstOrNull { profile ->
            if (offset in profile.servers.indices) true else {
                offset -= profile.servers.size
                false
            }
        }
        val previous = source?.servers?.getOrNull(offset)
        val index = profiles.indexOfFirst { it.url == source?.url }
        val selected = if (index < 0 || previous == null || profiles[index].servers.isEmpty()) 0 else {
            val servers = profiles[index].servers
            val identity = previous.key()
        val exact = servers.indexOfFirst { it.key() == identity }
            val pos = if (exact >= 0) exact else servers.indexOfFirst {
                it.name == previous.name && it.address == previous.address && it.port == previous.port && it.type == previous.type
            }
            profiles.take(index).sumOf { it.servers.size } + pos.coerceAtLeast(0)
        }
        return copy(subscriptions = profiles, selectedNodeIndex = selected)
    }
}

enum class VpnStatus {
    DISCONNECTED,
    CONNECTING,
    CONNECTED,
    BLOCKED,
    DISCONNECTING,
    ERROR
}
