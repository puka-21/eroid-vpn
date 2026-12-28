package com.eroid.vpn.service

import android.app.Notification
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.*
import android.os.Build
import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.core.app.NotificationCompat
import com.eroid.vpn.EroidApplication
import com.eroid.vpn.MainActivity
import com.eroid.vpn.R
import com.eroid.vpn.core.BoxRunner
import com.eroid.vpn.core.ConfigGenerator
import com.eroid.vpn.model.CoreConfig
import com.eroid.vpn.model.TrafficMode
import com.eroid.vpn.model.Traffic
import com.eroid.vpn.model.Node
import com.eroid.vpn.model.VpnStatus
import io.nekohasekai.libbox.*
import androidx.core.content.IntentCompat
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancel
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.*
import kotlinx.coroutines.launch
import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.NetworkInterface

class EroidVpnService : VpnService(), PlatformInterface {

    companion object {
        const val ACTION_START = "com.eroid.vpn.START"
        const val ACTION_STOP = "com.eroid.vpn.STOP"
        const val EXTRA_NODE = "extra_node"
        const val EXTRA_CORE = "extra_core"
        private const val NOTIFICATION_ID = 1001

        private val _status = MutableStateFlow(VpnStatus.DISCONNECTED)
        val status: StateFlow<VpnStatus> = _status.asStateFlow()

        private val _speed = MutableStateFlow<Pair<Long, Long>?>(null)
        val speed = _speed.asStateFlow()
        @Volatile var connectedAt = 0L
            private set

        private val _currentNode = MutableStateFlow<Node?>(null)
        val currentNode: StateFlow<Node?> = _currentNode.asStateFlow()

        private val _activeTraffic = MutableStateFlow<Traffic?>(null)
        val activeTraffic: StateFlow<Traffic?> = _activeTraffic.asStateFlow()

        private val _logs = MutableSharedFlow<String>(replay = 100, extraBufferCapacity = 200)
        val logs: SharedFlow<String> = _logs.asSharedFlow()

        fun log(msg: String) {
            _logs.tryEmit(msg)
        }
    }

    @Volatile private var vpnInterface: ParcelFileDescriptor? = null
    private var netCallback: ConnectivityManager.NetworkCallback? = null
    private val scope = CoroutineScope(Dispatchers.Main.immediate + SupervisorJob())
    private val runner by lazy { BoxRunner(applicationContext) }
    private var startJob: Job? = null
    @Volatile private var stopping = false
    private var destroyed = false
    private var lastStartId = 0

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        lastStartId = startId
        if (stopping) return START_NOT_STICKY
        if (intent?.action != ACTION_START) {
            stopVpn()
            return START_NOT_STICKY
        }
        if (startJob != null) return START_NOT_STICKY
        val node = IntentCompat.getSerializableExtra(intent, EXTRA_NODE, Node::class.java)
        val core = IntentCompat.getSerializableExtra(intent, EXTRA_CORE, CoreConfig::class.java)
        if (node == null) stopVpn(failed = true) else startVpn(node, core ?: CoreConfig())
        return START_NOT_STICKY
    }

    private fun startVpn(node: Node, core: CoreConfig) {
        _status.value = VpnStatus.CONNECTING
        _currentNode.value = node
        _activeTraffic.value = core.traffic
        try {
            (application as EroidApplication).createNotificationChannel()
            val notification = createNotification("Подключение…")
            if (Build.VERSION.SDK_INT >= 34) {
                startForeground(NOTIFICATION_ID, notification,
                    android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
            } else {
                startForeground(NOTIFICATION_ID, notification)
            }
        } catch (e: Exception) {
            log("Не удалось запустить службу VPN")
            stopVpn(failed = true)
            return
        }

        startJob = scope.launch {
            try {
                val started = withContext(Dispatchers.IO) {
                    val resolved = node
                    ensureActive()
                    (application as EroidApplication).extractRuleSets()
                    val config = ConfigGenerator().generateJson(resolved, core, java.io.File(filesDir, "rules"))
                    ensureActive()
                    runner.start(config, this@EroidVpnService, { rates ->
                        if (!stopping) _speed.value = rates
                    }) {
                        scope.launch { engineStopped() }
                    }
                }
                if (!started) {
                    stopVpn(failed = true)
                } else if (!stopping && _status.value != VpnStatus.BLOCKED) {
                    connectedAt = android.os.SystemClock.elapsedRealtime()
                    _status.value = VpnStatus.CONNECTED
                    getSystemService(android.app.NotificationManager::class.java)
                        .notify(NOTIFICATION_ID, createNotification("VPN включён"))
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: LinkageError) {
                log("Ошибка загрузки ядра. Проверьте архитектуру APK.")
                stopVpn(failed = true)
            } catch (e: Exception) {
                log("Ошибка подключения. Проверьте DNS, профиль и правила VPN.")
                stopVpn(failed = true)
            }
        }
    }

    // libbox duplicates our descriptor. Keep the original TUN open after an
    // unexpected engine stop so captured traffic cannot use a direct route.
    private fun engineStopped() {
        if (stopping) return
        if (vpnInterface == null) { stopVpn(failed = true); return }
        _status.value = VpnStatus.BLOCKED
        log("Ядро остановлено. Трафик в VPN заблокирован до отключения.")
        runCatching {
            getSystemService(android.app.NotificationManager::class.java).notify(
                NOTIFICATION_ID, createNotification("Ядро остановлено. Трафик заблокирован"))
        }
    }

    // All shutdown paths run on Main. A late DNS result or native callback
    // must not re-establish a tunnel after a stop request.
    private fun stopVpn(failed: Boolean = false) {
        if (stopping) return
        stopping = true
        connectedAt = 0L
        _speed.value = null
        _status.value = VpnStatus.DISCONNECTING
        val starting = startJob
        starting?.cancel()
        scope.launch {
            try {
                starting?.join()
                withContext(Dispatchers.IO) { runner.stop() }
            } finally {
                closeDefaultInterfaceMonitor(null)
                closeTun()
                runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }
                _currentNode.value = null
                _activeTraffic.value = null
                if (!destroyed) stopSelfResult(lastStartId)
                _status.value = if (failed) VpnStatus.ERROR else VpnStatus.DISCONNECTED
                scope.cancel()
            }
        }
    }

    @Synchronized
    private fun closeTun() {
        val fd = vpnInterface
        vpnInterface = null
        runCatching { fd?.close() }.onFailure { Log.w("EroidVPN", "closeTun", it) }
    }

    override fun onRevoke() {
        scope.launch { stopVpn() }
    }

    override fun onDestroy() {
        destroyed = true
        stopVpn()
        super.onDestroy()
    }

    // ==========================================
    // PlatformInterface Implementation for libbox
    // ==========================================

    @Synchronized
    override fun openTun(options: TunOptions): Int {
        check(!stopping) { "VPN остановлен" }
        val builder = Builder().setSession("EROID VPN")
        val mtu = if (options.mtu in 1280..9000) options.mtu else 1500
        builder.setMtu(mtu)

        var hasIpv4 = false
        val inet4 = options.inet4Address
        if (inet4 != null) {
            while (inet4.hasNext()) {
                val prefix = inet4.next()
                builder.addAddress(prefix.address(), prefix.prefix())
                hasIpv4 = true
            }
        }
        if (!hasIpv4) {
            builder.addAddress("172.19.0.1", 30)
        }

        var hasDefaultRoute = false
        val routes = options.inet4RouteAddress
        if (routes != null) {
            while (routes.hasNext()) {
                val r = routes.next()
                try {
                    builder.addRoute(r.address(), r.prefix())
                    if (r.address() == "0.0.0.0" && r.prefix() == 0) {
                        hasDefaultRoute = true
                    }
                } catch (_: Exception) {}
            }
        }
        if (!hasDefaultRoute) {
            builder.addRoute("0.0.0.0", 0)
        }

        // Intentionally NO IPv6 routes or addresses added here.
        // Remnawave/VLESS proxy nodes are IPv4-only. Adding IPv6 routes creates
        // 15-second hangs and ERR_CONNECTION_ABORTED across all dual-stack websites.

        val dns = options.dnsServerAddress
        var hasDns = false
        if (dns != null) {
            while (dns.hasNext()) {
                try {
                    builder.addDnsServer(dns.next())
                    hasDns = true
                } catch (_: Exception) {}
            }
        }
        if (!hasDns) {
            builder.addDnsServer("172.19.0.2")
        }

        try {
            val physical = findPhysicalNetwork()
            if (physical != null) {
                builder.setUnderlyingNetworks(arrayOf(physical))
            }
        } catch (_: Exception) {}

        val traffic = checkNotNull(_activeTraffic.value) { "VPN остановлен" }
        if (traffic.mode == TrafficMode.APPS) {
            // An empty Android allowlist captures every app. Never establish it.
            var added = 0
            for (id in traffic.apps.distinct()) {
                if (id == packageName) continue
                try {
                    builder.addAllowedApplication(id)
                    added++
                } catch (_: android.content.pm.PackageManager.NameNotFoundException) {
                    log("Выбранное приложение больше не установлено")
                }
            }
            check(added > 0) { "Выберите установленное приложение для VPN" }
            log("[EROID] Приложений в VPN — $added")
        } else {
            builder.addDisallowedApplication(packageName)
        }

        val pfd = builder.establish() ?: throw IllegalStateException("Не удалось создать VPN интерфейс")
        closeTun()
        vpnInterface = pfd
        log("[EROID] VPN-интерфейс создан")
        // libbox duplicates the borrowed descriptor. Android must close the original.
        return pfd.fd
    }

    private fun findPhysicalNetwork(): Network? {
        val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        val active = cm.activeNetwork
        if (active != null) {
            val caps = cm.getNetworkCapabilities(active)
            if (caps != null && !caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN) &&
                caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) {
                return active
            }
        }
        return try {
            cm.allNetworks.firstOrNull { net ->
                val caps = cm.getNetworkCapabilities(net) ?: return@firstOrNull false
                !caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN) &&
                caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            }
        } catch (_: Exception) { null }
    }

    override fun autoDetectInterfaceControl(fd: Int) {
        val ok = protect(fd)
        check(ok) { "Не удалось защитить сокет ядра" }
    }

    override fun usePlatformAutoDetectInterfaceControl(): Boolean = true

    override fun startDefaultInterfaceMonitor(listener: InterfaceUpdateListener) {
        if (stopping) return
        val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager

        // Filter out TUN/VPN interfaces — only report physical ones (wlan0, rmnet, eth0)
        fun isPhysicalInterface(name: String): Boolean {
            return !name.startsWith("tun") && !name.startsWith("vpn") && !name.startsWith("ppp")
        }

        fun sendUpdate(network: Network?) {
            if (stopping) return
            val net = network ?: findPhysicalNetwork() ?: return
            val caps = cm.getNetworkCapabilities(net) ?: return
            // Skip VPN networks — Sing-Box must route outbound through the physical NIC
            if (caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) return

            val linkProps = cm.getLinkProperties(net) ?: return
            val ifaceName = linkProps.interfaceName ?: return
            if (!isPhysicalInterface(ifaceName)) return

            val isIPv4 = linkProps.linkAddresses.any { it.address is Inet4Address }
            val isIPv6 = linkProps.linkAddresses.any { it.address is Inet6Address }
            val ifaceIndex = try {
                NetworkInterface.getByName(ifaceName)?.index ?: 0
            } catch (_: Exception) { 0 }
            try {
                listener.updateDefaultInterface(ifaceName, ifaceIndex, isIPv4, isIPv6)
            } catch (e: Exception) {
                Log.w("EroidVPN", "updateDefaultInterface failed", e)
            }
        }

        // Send initial state immediately using the physical underlying network
        try {
            sendUpdate(findPhysicalNetwork())
        } catch (_: Exception) {}

        val callback = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) { sendUpdate(network) }
            override fun onCapabilitiesChanged(network: Network, networkCapabilities: NetworkCapabilities) { sendUpdate(network) }
            override fun onLinkPropertiesChanged(network: Network, linkProperties: LinkProperties) { sendUpdate(network) }
        }
        closeDefaultInterfaceMonitor(null)
        netCallback = callback

        val request = NetworkRequest.Builder()
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
            .build()
        try {
            cm.registerNetworkCallback(request, callback)
        } catch (e: Exception) {
            try { cm.registerDefaultNetworkCallback(callback) } catch (_: Exception) {}
        }
    }

    override fun closeDefaultInterfaceMonitor(listener: InterfaceUpdateListener?) {
        netCallback?.let {
            try {
                val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
                cm.unregisterNetworkCallback(it)
            } catch (_: Exception) {}
            netCallback = null
        }
    }

    override fun cancelNotification(tag: String?, id: Int) {}
    override fun checkPlatformShell() {}
    override fun clearDNSCache() {}
    override fun closeNeighborMonitor(listener: NeighborUpdateListener?) {}
    override fun createBridge(options: BridgeOptions?): BridgeSession = throw Exception("Bridge not supported")
    override fun findConnectionOwner(
        ipProtocol: Int,
        sourceAddress: String?,
        sourcePort: Int,
        destinationAddress: String?,
        destinationPort: Int
    ): ConnectionOwner {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && sourceAddress != null && destinationAddress != null) {
            try {
                val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
                val src = InetSocketAddress(InetAddress.getByName(sourceAddress), sourcePort)
                val dst = InetSocketAddress(InetAddress.getByName(destinationAddress), destinationPort)
                val uid = cm.getConnectionOwnerUid(ipProtocol, src, dst)
                if (uid != android.os.Process.INVALID_UID) {
                    val owner = ConnectionOwner()
                    owner.userId = uid
                    val pkgs = packageManager.getPackagesForUid(uid)
                    if (!pkgs.isNullOrEmpty()) {
                        owner.processPath = pkgs[0]
                    }
                    return owner
                }
            } catch (_: Exception) {}
        }
        throw Exception("Connection owner not found")
    }

    override fun getInterfaces(): NetworkInterfaceIterator {
        val list = mutableListOf<io.nekohasekai.libbox.NetworkInterface>()
        try {
            val nics = NetworkInterface.getNetworkInterfaces()
            while (nics != null && nics.hasMoreElements()) {
                val nic = nics.nextElement()
                if (nic.isUp && !nic.isLoopback && !nic.name.startsWith("tun") && !nic.name.startsWith("vpn") && !nic.name.startsWith("ppp")) {
                    val iface = io.nekohasekai.libbox.NetworkInterface()
                    iface.name = nic.name
                    iface.index = nic.index
                    iface.mtu = try { nic.mtu } catch (_: Exception) { 1500 }

                    val addrs = mutableListOf<String>()
                    val ifAddrs = try { nic.interfaceAddresses } catch (_: Exception) { null }
                    if (!ifAddrs.isNullOrEmpty()) {
                        for (ifAddr in ifAddrs) {
                            val addr = ifAddr.address ?: continue
                            val host = addr.hostAddress?.substringBefore("%") ?: continue
                            val prefix = ifAddr.networkPrefixLength.toInt()
                            val validPrefix = when {
                                prefix in 1..128 -> prefix
                                addr is Inet4Address -> 32
                                else -> 128
                            }
                            addrs.add("$host/$validPrefix")
                        }
                    } else {
                        val inetAddrs = nic.inetAddresses
                        while (inetAddrs != null && inetAddrs.hasMoreElements()) {
                            val addr = inetAddrs.nextElement()
                            val host = addr.hostAddress?.substringBefore("%") ?: continue
                            val validPrefix = if (addr is Inet4Address) 32 else 128
                            addrs.add("$host/$validPrefix")
                        }
                    }

                    iface.addresses = object : StringIterator {
                        val it = addrs.iterator()
                        override fun hasNext(): Boolean = it.hasNext()
                        override fun next(): String = it.next()
                        override fun len(): Int = addrs.size
                    }
                    iface.dnsServer = object : StringIterator {
                        override fun hasNext(): Boolean = false
                        override fun next(): String = ""
                        override fun len(): Int = 0
                    }
                    iface.gateway = object : StringIterator {
                        override fun hasNext(): Boolean = false
                        override fun next(): String = ""
                        override fun len(): Int = 0
                    }
                    list.add(iface)
                }
            }
        } catch (e: Exception) {
            Log.w("EroidVPN", "getInterfaces error: ${e.message}")
        }
        val it = list.iterator()
        return object : NetworkInterfaceIterator {
            override fun hasNext(): Boolean = it.hasNext()
            override fun next(): io.nekohasekai.libbox.NetworkInterface = it.next()
        }
    }

    override fun includeAllNetworks(): Boolean = false
    override fun localDNSTransport(): LocalDNSTransport? = null
    override fun lookupSFTPServer(): String = throw Exception("SFTP not supported")
    override fun lookupUser(name: String?): PlatformUser = throw Exception("User lookup not supported")
    override fun openShellSession(user: PlatformUser?, command: String?, args: StringIterator?, workingDirectory: String?, cols: Int, rows: Int): ShellSession = throw Exception("Shell not supported")
    override fun readSystemSSHHostKey(): String = throw Exception("SSH host key not supported")
    override fun readWIFIState(): WIFIState? = null
    override fun registerMyInterface(name: String?) {}
    override fun sendNotification(notification: io.nekohasekai.libbox.Notification?) {}
    override fun startNeighborMonitor(listener: NeighborUpdateListener?) {}
    override fun tailscaleHostname(): String = ""
    override fun underNetworkExtension(): Boolean = false
    override fun usePlatformBridge(): Boolean = false
    override fun usePlatformShell(): Boolean = false

    private fun createNotification(text: String): Notification {
        val launchIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP
        }
        val pLaunch = PendingIntent.getActivity(
            this, 0, launchIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        val stopIntent = Intent(this, EroidVpnService::class.java).apply {
            action = ACTION_STOP
        }
        val pStop = PendingIntent.getService(
            this, 1, stopIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        return NotificationCompat.Builder(this, EroidApplication.CHANNEL_ID)
            .setContentTitle("EROID VPN")
            .setContentText(text)
            .setSmallIcon(R.drawable.ic_vpn)
            .setContentIntent(pLaunch)
            .addAction(0, getString(R.string.disconnect), pStop)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()
    }

}
