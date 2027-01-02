package com.eroid.vpn.service
import com.eroid.vpn.tr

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
import android.app.usage.UsageEvents
import android.app.usage.UsageStatsManager
import com.eroid.vpn.core.PingTester
import com.eroid.vpn.core.usageGranted
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import com.eroid.vpn.core.PreferencesManager
import com.eroid.vpn.core.Probe
import com.eroid.vpn.core.ProxySession
import com.eroid.vpn.model.key
import com.eroid.vpn.model.udpOnly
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
        internal fun cycle(index:Int,step:Int,count:Int):Int{
            require(count>0)
            return if(index !in 0 until count)0 else (index+step+count)%count
        }
        private const val PREVIOUS="com.eroid.vpn.PREVIOUS"
        private const val NEXT="com.eroid.vpn.NEXT"
        private val _latencies=MutableStateFlow<Map<String,Pair<Long,Long>>>(emptyMap())
        val latencies=_latencies.asStateFlow()
        private fun record(node:Node,ms:Long?){
            _latencies.value=_latencies.value+(node.key() to ((ms ?: -1L) to android.os.SystemClock.elapsedRealtime()))
        }
        fun diagnostics():String{
            val p=locationProbe?.takeIf{_status.value==VpnStatus.CONNECTED}
                ?: return tr("Для проверки TCP, UDP, DNS и TLS подключитесь к серверу.")
            val result=com.eroid.vpn.core.NetworkCheck.diagnose(p)
            return if(p===locationProbe && _status.value==VpnStatus.CONNECTED)result else tr("Подключение изменилось. Повторите проверку.")
        }
        fun pingActive():Long?{
            val p=locationProbe?.takeIf{_status.value==VpnStatus.CONNECTED}?:return null
            val node=_currentNode.value?:return null
            val ms=p.latency()
            if(p!==locationProbe || _status.value!=VpnStatus.CONNECTED || _currentNode.value!=node)return null
            record(node,ms)
            return ms
        }
        const val ACTION_TEST = "com.eroid.vpn.TEST"
        private val _measuring = MutableStateFlow<String?>(null)
        val measuring = _measuring.asStateFlow()
        private val _results = MutableStateFlow<Map<String,Double>>(emptyMap())
        val results = _results.asStateFlow()
        const val ACTION_WATCH = "com.eroid.vpn.WATCH"
        private val _waiting = MutableStateFlow(false)
        val waiting = _waiting.asStateFlow()
        private val _localProxy = MutableStateFlow<ProxySession?>(null)
        val localProxy = _localProxy.asStateFlow()
        @Volatile private var locationProbe: Probe? = null
        fun ip(connected: Boolean): String? {
            if (connected) {
                val p = locationProbe ?: return null
                return if (_status.value==VpnStatus.CONNECTED) Probe.location(p) else null
            }
            return if (_status.value in listOf(VpnStatus.DISCONNECTED,VpnStatus.ERROR) && !_waiting.value) Probe.location(null) else null
        }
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
    private val interfaceUpdates = Dispatchers.IO.limitedParallelism(1)
    @Volatile private var lastPhysical: Network? = null
    @Volatile private var netCallback: ConnectivityManager.NetworkCallback? = null
    private val scope = CoroutineScope(Dispatchers.Main.immediate + SupervisorJob())
    private val runner by lazy { BoxRunner(applicationContext) }
    private var startJob: Job? = null
    @Volatile private var stopping = false
    private var destroyed = false
    private var lastStartId = 0
    private var sessionConfig:CoreConfig?=null
    private var sessionNodes:List<Node> = emptyList()
    private fun locked()=getSharedPreferences("access",MODE_PRIVATE).getBoolean("lock",false)

    private fun switchServer(step:Int){
        val config=sessionConfig ?: return
        val prev=startJob ?: return
        if(locked() || _status.value!=VpnStatus.CONNECTED || sessionNodes.size<2)return
        val currentKey=_currentNode.value?.key()
        val index=sessionNodes.indexOfFirst { it.key()==currentKey }
        val target=sessionNodes[cycle(index,step,sessionNodes.size)]
        _status.value=VpnStatus.CONNECTING
        ++generation
        activeProbe?.cancel()
        locationProbe=null
        _speed.value=null
        prev.cancel()
        startJob=scope.launch {
            try {
                getSystemService(android.app.NotificationManager::class.java).notify(NOTIFICATION_ID,createNotification(tr("Смена сервера…")))
                prev.join()
                withContext(Dispatchers.IO){ runner.stop() }
                ensureActive()
                maintain(target,config)
            }catch(e:CancellationException){throw e}
            catch(_:Exception){engineStopped()}
        }
    }

    private var onBackup=false

    override fun onCreate() {
        super.onCreate()
        scope.launch {
            com.eroid.vpn.Languages.revisions.drop(1).collect {
                if(stopping)return@collect
                val label=when{
                    _waiting.value ->tr("Ожидание запуска приложения · VPN выключен")
                    _status.value==VpnStatus.BLOCKED ->tr("Ядро остановлено. Трафик заблокирован")
                    _status.value!=VpnStatus.CONNECTED ->return@collect
                    _localProxy.value!=null ->tr("Прокси на 127.0.0.1 · VPN устройства выключен")
                    onBackup ->tr("VPN · резервный сервер")
                    else ->tr("VPN включён")
                }
                runCatching {
                    (application as EroidApplication).createNotificationChannel()
                    getSystemService(android.app.NotificationManager::class.java).notify(NOTIFICATION_ID,createNotification(label))
                }
            }
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        lastStartId = startId
        if (stopping) return START_NOT_STICKY
        if (intent?.action==NEXT || intent?.action==PREVIOUS) {
            if(startJob==null)stopVpn() else switchServer(if(intent.action==NEXT)1 else -1)
            return START_NOT_STICKY
        }
        if (intent?.action == ACTION_TEST) {
            if (startJob == null) benchmark(intent.getIntExtra("index",-2),intent.getBooleanExtra("latency",false))
            return START_NOT_STICKY
        }
        if (intent == null || intent.action !in listOf(ACTION_START,ACTION_WATCH)) {
            stopVpn()
            return START_NOT_STICKY
        }
        if (startJob != null) return START_NOT_STICKY
        val node = IntentCompat.getSerializableExtra(intent, EXTRA_NODE, Node::class.java)
        val core = IntentCompat.getSerializableExtra(intent, EXTRA_CORE, CoreConfig::class.java)
        if (node == null) stopVpn(failed = true) else startVpn(node, core ?: CoreConfig(), intent.action == ACTION_WATCH)
        return START_NOT_STICKY
    }

    private suspend fun waitForLaunch() {
        val manager = getSystemService(UsageStatsManager::class.java)
        var since = System.currentTimeMillis()
        while (!stopping) {
            delay(if(sessionConfig?.batterySaver==true) 3500L else 1100L)
            check(usageGranted(this))
            val until = System.currentTimeMillis()
            val found = withContext(Dispatchers.IO) {
                val events = manager.queryEvents(since,until) ?: return@withContext false
                val item = UsageEvents.Event()
                while (events.hasNextEvent()) {
                    events.getNextEvent(item)
                    @Suppress("DEPRECATION")
                    if (item.eventType == UsageEvents.Event.MOVE_TO_FOREGROUND && item.packageName in monitored) return@withContext true
                }
                false
            }
            if (found) return
            since = until
        }
    }

    private var monitored = emptySet<String>()
    private fun startVpn(node: Node, core: CoreConfig, watch: Boolean) {
        sessionConfig=core
        _waiting.value = watch
        _status.value = VpnStatus.CONNECTING
        _currentNode.value = node
        _activeTraffic.value = core.traffic
        try {
            (application as EroidApplication).createNotificationChannel()
            val notification = createNotification(if (watch) tr("Ожидание запуска приложения · VPN выключен") else tr("Подключение…"))
            if (Build.VERSION.SDK_INT >= 34) {
                startForeground(NOTIFICATION_ID, notification,
                    android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
            } else {
                startForeground(NOTIFICATION_ID, notification)
            }
        } catch (e: Exception) {
            log(tr("Не удалось запустить службу VPN"))
            stopVpn(failed = true)
            return
        }

        startJob = scope.launch {
            try {
                val prefs = PreferencesManager(applicationContext)
                if (watch) {
                    monitored = withContext(Dispatchers.IO) { prefs.loadSettings().triggers.toSet() }
                    check(monitored.isNotEmpty())
                    waitForLaunch()
                    monitored = emptySet()
                    _waiting.value=false
                    getSystemService(android.app.NotificationManager::class.java).notify(NOTIFICATION_ID,createNotification(tr("Подключение…")))
                }
                val settings = withContext(Dispatchers.IO) { prefs.loadSettings() }
                val nodes = settings.subscriptions.flatMap { it.servers }
                val selected = if (watch) requireNotNull(nodes.getOrNull(settings.selectedNodeIndex)) else node
                val now=android.os.SystemClock.elapsedRealtime()
                val measured=if (settings.autoBest)nodes.mapNotNull { n ->
                    _latencies.value[n.key()]?.takeIf{it.first>0 && now-it.second in 0L..600000L}?.let{it.first to n}
                }.minByOrNull{it.first}?.second else null
                val chosen = measured ?: if (settings.autoBest) {
                    log(tr("Выбор по задержке TCP…"))
                    val tester = PingTester()
                    val candidates = nodes.filterNot { it.udpOnly }
                    val results = candidates.chunked(12).flatMap { batch ->
                        batch.map { server -> async { tester.testPing(server.copy())?.let { it to server } } }.awaitAll().filterNotNull()
                    }
                    results.minByOrNull { it.first }?.second ?: nodes.filter{it.udpOnly && (_results.value[it.key()] ?: -1.0)>0}
                        .maxByOrNull{_results.value[it.key()] ?: -1.0} ?: run {
                        log(tr("Нет ответа по TCP. Замерьте пинг через VPN или выберите сервер вручную."))
                        stopVpn(failed=true)
                        return@launch
                    }
                } else selected
                val config = if (watch) settings.core else core
                check(!config.traffic.empty)
                _activeTraffic.value = config.traffic
                maintain(chosen,config)
            } catch (e: CancellationException) {
                throw e
            } catch (e: LinkageError) {
                log(tr("Ошибка загрузки ядра. Проверьте архитектуру APK."))
                stopVpn(failed = true)
            } catch (e: Exception) {
                log(tr("Ошибка подключения. Проверьте DNS, профиль и правила VPN."))
                stopVpn(failed = true)
            }
        }
    }


    @Volatile private var generation = 0
    @Volatile private var activeProbe: Probe? = null

    private suspend fun maintain(node: Node, core: CoreConfig) {
        val profiles = withContext(Dispatchers.IO) {
            // Only user-selected datasets are loaded by ConfigGenerator.
            PreferencesManager(applicationContext).loadSettings().subscriptions.flatMap { it.servers }
        }
        sessionConfig=core
        sessionNodes=(profiles+node).distinctBy{it.key()}
        val fallback = core.fallback?.let { id -> profiles.firstOrNull { it.key() == id && id != node.key() } }
        if (core.fallback != null && fallback == null) log(tr("Резервный сервер недоступен или совпадает с основным"))
        val monitor = core.reconnect || fallback != null
        var proxySession=if (core.localProxy) _localProxy.value ?: withContext(Dispatchers.IO) {ProxySession.create()} else null
        suspend fun probeBusy(port:Int)=withContext(Dispatchers.IO) {
            runCatching { java.net.ServerSocket().use{it.bind(InetSocketAddress("127.0.0.1",port))} }.isFailure
        }
        var retries=0
        var probe=withContext(Dispatchers.IO){Probe(proxySession?.port)}
        var current = node
        var failures = 0
        while (!stopping) {
            if(probeBusy(probe.port) || (core.localProxy && proxySession!=null && probeBusy(proxySession.port))){
                if(core.localProxy)proxySession=withContext(Dispatchers.IO){ProxySession.create()}
                probe=withContext(Dispatchers.IO){Probe(proxySession?.port)}
            }
            activeProbe=probe
            _localProxy.value=proxySession
            val token = ++generation
            val started = withContext(Dispatchers.IO) {
                val json = ConfigGenerator().generateJson(current, core, java.io.File(filesDir,"rules"), profiles,proxySession)
                ensureActive()
                runner.start(probe.attach(json,false),this@EroidVpnService,saver=core.batterySaver, rates = { rates ->
                    if (!stopping && token == generation) _speed.value = rates
                }) {
                    scope.launch { if (token == generation) engineStopped() }
                }
            }
            if (!started && retries++<2 && (probeBusy(probe.port) || proxySession?.let{probeBusy(it.port)}==true)){
                ++generation
                withContext(Dispatchers.IO){runner.stop()}
                probe=withContext(Dispatchers.IO){Probe(proxySession?.port)}
                continue
            }
            if (!started && (!monitor || vpnInterface == null)) {
                if(vpnInterface!=null)engineStopped() else stopVpn(failed=true)
                return
            }
            if (stopping) return
            if (started && _status.value != VpnStatus.BLOCKED) {
                retries=0
                locationProbe=probe
                onBackup=current!=node
                _currentNode.value = current
                connectedAt = android.os.SystemClock.elapsedRealtime()
                _status.value = VpnStatus.CONNECTED
                val label = if (core.localProxy) tr("Прокси на 127.0.0.1 · VPN устройства выключен") else if (current == node) tr("VPN включён") else tr("VPN · резервный сервер")
                getSystemService(android.app.NotificationManager::class.java).notify(NOTIFICATION_ID,createNotification(label))
            } else engineStopped()
            if (!monitor) return
            var physical = findPhysicalNetwork()
            var next = 0L
            var misses = 0
            while (!stopping && _status.value == VpnStatus.CONNECTED) {
                delay(if(core.batterySaver) 7500L else 2500L)
                val network = findPhysicalNetwork()
                if (network != physical) {
                    physical = network
                    runCatching { setUnderlyingNetworks(network?.let { arrayOf(it) }) }
                    runner.resetNetwork()
                    log(if(network == null) tr("Сеть потеряна. Ждём подключения") else tr("Сеть изменилась. Восстановление соединений"))
                    next = 0L
                    misses = 0
                }
                if (physical == null || android.os.SystemClock.elapsedRealtime() < next) continue
                val ok = withContext(Dispatchers.IO) { probe.measure(false) != null }
                if (ok) { failures = 0; misses = 0 } else {
                    misses++
                    log(tr("Туннель не отвечает на проверку ({0}/2)", misses))
                    if (misses >= 2) break
                    runner.resetNetwork()
                }
                next = android.os.SystemClock.elapsedRealtime() + if (ok && core.batterySaver) 120000 else if (ok) 30000 else 4000
            }
            if (stopping) return
            while (findPhysicalNetwork() == null) delay(3000)
            if (fallback != null) current = if (current == node) fallback else node
            val seconds = 1L shl failures.coerceAtMost(5)
            failures++
            log(if (current == node) tr("Повторное подключение через {0} с", seconds) else tr("Переход на резерв через {0} с", seconds))
            delay(seconds*1000)
            _status.value = VpnStatus.CONNECTING
            ++generation
            _speed.value = null
            withContext(Dispatchers.IO) { runner.stop() }
        }
    }

    private fun benchmark(index: Int, latency:Boolean) {
        if (_status.value !in listOf(VpnStatus.DISCONNECTED, VpnStatus.ERROR)) return
        _measuring.value = tr("Подготовка…")
        (application as EroidApplication).createNotificationChannel()
        try {
            startForeground(NOTIFICATION_ID,createNotification(if(latency)tr("Пинг через VPN") else tr("Проверка скорости")))
        } catch (_:Exception) { stopVpn(failed=true);return }
        startJob = scope.launch {
            try {
                withContext(Dispatchers.IO) {
                    val saved = PreferencesManager(applicationContext).loadSettings()
                    val nodes = saved.subscriptions.flatMap { it.servers }
                    val targets = if (index == -1) nodes else listOfNotNull(nodes.getOrNull(index))
                    for ((i, n) in targets.withIndex()) {
                        ensureActive()
                        _measuring.value = (if (latency) tr("Пинг") else tr("Скорость"))+" ${i+1} / ${targets.size}"
                        val value = try {
                            val test = Probe()
                            activeProbe=test
                            ensureActive()
                            val cfg = ConfigGenerator().generateJson(n, CoreConfig(dnsRemote=saved.core.dnsRemote))
                            if (runner.start(test.attach(cfg,true),this@EroidVpnService,false,false,{},{})) {
                            if (latency) test.measure(false) else test.measure(true)
                        } else null
                        } catch (e:CancellationException) { throw e }
                        catch (_:Exception) { null } finally { runner.stop() }
                        ensureActive()
                    if(latency)record(n,value?.toLong()) else _results.value = _results.value + (n.key() to (value ?: -1.0))
                    }
                }
            } finally { if (!stopping) stopVpn() }
        }
    }

    // libbox duplicates our descriptor. Keep the original TUN open after an
    // unexpected engine stop so captured traffic cannot use a direct route.
    private fun engineStopped() {
        if (stopping) return
        if (vpnInterface == null) { stopVpn(failed = true); return }
        _status.value = VpnStatus.BLOCKED
        log(tr("Ядро остановлено. Трафик в VPN заблокирован до отключения."))
        runCatching {
            getSystemService(android.app.NotificationManager::class.java).notify(
                NOTIFICATION_ID, createNotification(tr("Ядро остановлено. Трафик заблокирован")))
        }
    }

    // All shutdown paths run on Main. A late DNS result or native callback
    // must not re-establish a tunnel after a stop request.
    private fun stopVpn(failed: Boolean = false) {
        if (stopping) return
        stopping = true
        locationProbe=null
        _localProxy.value=null
        _waiting.value=false
        activeProbe?.cancel()
        activeProbe=null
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
                _measuring.value = null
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
        check(!stopping) { tr("VPN остановлен") }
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

        val traffic = checkNotNull(_activeTraffic.value) { tr("VPN остановлен") }
        if (traffic.mode == TrafficMode.APPS && !traffic.exclude) {
            // An empty Android allowlist captures every app. Never establish it.
            var added = 0
            for (id in traffic.apps.distinct()) {
                if (id == packageName) continue
                try {
                    builder.addAllowedApplication(id)
                    added++
                } catch (_: android.content.pm.PackageManager.NameNotFoundException) {
                    log(tr("Выбранное приложение больше не установлено"))
                }
            }
            check(added > 0) { tr("Выберите установленное приложение для VPN") }
            log(tr("[EROID] Приложений в VPN — {0}", added))
        } else {
            builder.addDisallowedApplication(packageName)
            if (traffic.mode == TrafficMode.APPS && traffic.exclude) {
                for (id in traffic.apps.distinct()) {
                    if (id == packageName) continue
                    try { builder.addDisallowedApplication(id) }
                    catch (_: android.content.pm.PackageManager.NameNotFoundException) {
                        log(tr("Исключённое приложение больше не установлено"))
                    }
                }
            }
        }

        val pfd = builder.establish() ?: throw IllegalStateException(tr("Не удалось создать VPN интерфейс"))
        closeTun()
        vpnInterface = pfd
        log(tr("[EROID] VPN-интерфейс создан"))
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
                lastPhysical = active
                return active
            }
        }
        return try {
            val candidates = cm.allNetworks.mapNotNull { net ->
                val caps = cm.getNetworkCapabilities(net) ?: return@mapNotNull null
                if (caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN) ||
                    !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) return@mapNotNull null
                net to caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
            }
            selectPhysical(lastPhysical, candidates).also { lastPhysical = it }
        } catch (_: Exception) { null }
    }

    override fun autoDetectInterfaceControl(fd: Int) {
        if (_measuring.value != null || _localProxy.value!=null) return
        val ok = protect(fd)
        check(ok) { tr("Не удалось защитить сокет ядра") }
    }

    override fun usePlatformAutoDetectInterfaceControl(): Boolean = true

    override fun startDefaultInterfaceMonitor(listener: InterfaceUpdateListener) {
        if (stopping) return
        val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager

        // Filter out TUN/VPN interfaces — only report physical ones (wlan0, rmnet, eth0)
        fun isPhysicalInterface(name: String): Boolean {
            return !name.startsWith("tun") && !name.startsWith("vpn") && !name.startsWith("ppp")
        }

        fun sendUpdate(owner: ConnectivityManager.NetworkCallback? = null) {
            if (stopping) return
            val net = findPhysicalNetwork() ?: return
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
                if (stopping || (owner != null && netCallback !== owner)) return
                listener.updateDefaultInterface(ifaceName, ifaceIndex, isIPv4, isIPv6)
            } catch (e: Exception) {
                Log.w("EroidVPN", "updateDefaultInterface failed", e)
            }
        }

        // Send initial state immediately using the physical underlying network
        try {
            sendUpdate()
        } catch (_: Exception) {}

        val callback = object : ConnectivityManager.NetworkCallback() {
            // A callback reports changes on any physical network. Re-evaluate the
            // selected network outside the callback, including on loss.
            private fun refresh() {
                val owner = this
                scope.launch(interfaceUpdates) {
                    if (netCallback === owner && !stopping) sendUpdate(owner)
                }
            }
            override fun onAvailable(network: Network) = refresh()
            override fun onLost(network: Network) = refresh()
            override fun onCapabilitiesChanged(network: Network, networkCapabilities: NetworkCapabilities) = refresh()
            override fun onLinkPropertiesChanged(network: Network, linkProperties: LinkProperties) = refresh()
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
                    owner.setAndroidPackageNames(object : StringIterator {
                        private val entries = pkgs.iterator()
                        override fun hasNext() = entries.hasNext()
                        override fun next() = entries.next()
                        override fun len() = pkgs.size
                    })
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

        val canSwitch=_status.value==VpnStatus.CONNECTED && sessionNodes.size>1 && !locked()
        val current=_currentNode.value
        val currentKey=current?.key()
        val ordinal=if(canSwitch)sessionNodes.indexOfFirst{it.key()==currentKey}+1 else 0
        val title=if(canSwitch && current!=null) "EROID · $ordinal/${sessionNodes.size} · ${current.name.filterNot(Char::isISOControl).take(48)}" else "EROID VPN"
        fun action(code:Int,id:String)=PendingIntent.getService(this,code,
            Intent(this,EroidVpnService::class.java).setAction(id),PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        return NotificationCompat.Builder(this, EroidApplication.CHANNEL_ID)
            .setContentTitle(title)
            .setOnlyAlertOnce(true)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .apply {
                if(canSwitch){
                    addAction(0,tr("Назад"),action(2,PREVIOUS))
                    addAction(0,tr("Вперёд"),action(3,NEXT))
                }
            }
            .setContentText(text)
            .setSmallIcon(R.drawable.ic_vpn)
            .setContentIntent(pLaunch)
            .addAction(0, tr("Отключить"), pStop)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()
    }

}

// With a VPN as the active network, retain the previous physical link while
// it is valid. An availability event on a secondary link is not a handover.
internal fun <T> selectPhysical(previous: T?, candidates: List<Pair<T, Boolean>>): T? {
    val eligible = candidates.filter { it.second }.ifEmpty { candidates }
    return eligible.firstOrNull { it.first == previous }?.first ?: eligible.firstOrNull()?.first
}
