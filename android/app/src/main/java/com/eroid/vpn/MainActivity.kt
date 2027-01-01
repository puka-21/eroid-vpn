package com.eroid.vpn

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.net.VpnService
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.*
import android.app.KeyguardManager
import android.os.Build
import android.view.WindowManager
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import com.eroid.vpn.core.*
import com.eroid.vpn.model.*
import com.eroid.vpn.service.EroidVpnService
import com.eroid.vpn.ui.*
import com.eroid.vpn.ui.theme.EroidVpnTheme
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    val updateClient by lazy { UpdateClient(this) }
    private val gate by lazy { getSharedPreferences("access",MODE_PRIVATE) }
    var lockEnabled by mutableStateOf(false)
        private set
    private var locked by mutableStateOf(false)
    private var requested:Boolean? = null
    private var authPending=false
    private var checked=false
    private val unlock = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        authResult(it.resultCode==Activity.RESULT_OK)
    }
    private fun authResult(success:Boolean) {
        authPending=false
        val change=requested
        requested=null
        if(!success)return
        if(change!=null) {
            lockEnabled=change
            gate.edit().putBoolean("lock",change).apply()
            Languages.revisions.value++
            secureWindow()
        }
        locked=false
    }
    private fun secureWindow(){
        if(lockEnabled) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        else window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }
    @Suppress("DEPRECATION")
    fun changeLock(value:Boolean?){
        if(authPending)return
        val km=getSystemService(KeyguardManager::class.java)
        if (!km.isDeviceSecure){
            toast(tr("Сначала установите блокировку экрана в настройках Android"))
            return
        }
        authPending=true
        requested=value
        try{
            if(Build.VERSION.SDK_INT>=30){
                val prompt=android.hardware.biometrics.BiometricPrompt.Builder(this)
                    .setTitle(tr("Открыть EROID VPN"))
                    .setAllowedAuthenticators(android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG or
                        android.hardware.biometrics.BiometricManager.Authenticators.DEVICE_CREDENTIAL).build()
                prompt.authenticate(android.os.CancellationSignal(),mainExecutor,object:android.hardware.biometrics.BiometricPrompt.AuthenticationCallback(){
                    override fun onAuthenticationSucceeded(result:android.hardware.biometrics.BiometricPrompt.AuthenticationResult){authResult(true)}
                    override fun onAuthenticationError(code:Int,message:CharSequence){authResult(false)}
                })
            } else unlock.launch(requireNotNull(km.createConfirmDeviceCredentialIntent("EROID VPN",tr("Подтвердите доступ"))))
        }catch(_:Exception){authResult(false);toast(tr("Проверка доступа недоступна"))}
    }
    override fun onStop(){
        if(lockEnabled) locked=true
        super.onStop()
    }
    private val fetcher by lazy { SubscriptionFetcher() }
    private val prefs by lazy { PreferencesManager(this) }
    private val clipboard by lazy { getSystemService(ClipboardManager::class.java) }
    private var pending: Pair<Node, CoreConfig>? = null

    private val prepare = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        if (it.resultCode == Activity.RESULT_OK) startTunnel()
        else {
            pending = null
            toast(tr("Разрешение на VPN отклонено"))
        }
    }

    private fun toast(text: String) = Toast.makeText(this, text, Toast.LENGTH_SHORT).show()

    private var watchNext=false
    fun watchApps(settings:AppSettings) {
        if (EroidVpnService.waiting.value) { disconnect();return }
        if(!usageGranted(this)) {toast(tr("Разрешите доступ к статистике использования для EROID VPN"));return}
        val selected = settings.subscriptions.flatMap{it.servers}.getOrNull(settings.selectedNodeIndex)
        if(selected==null || settings.core.traffic.empty){toast(tr("Сначала выберите сервер и настройте трафик"));return}
        connect(selected,settings.core,true)
    }
    private fun startTunnel() {
        val (node, core) = pending ?: return
        pending = null
        val intent = Intent(this, EroidVpnService::class.java).apply {
            action = if(watchNext) EroidVpnService.ACTION_WATCH else EroidVpnService.ACTION_START
            putExtra(EroidVpnService.EXTRA_NODE, node)
            putExtra(EroidVpnService.EXTRA_CORE, core)
        }
        runCatching { ContextCompat.startForegroundService(this, intent) }
            .onFailure { toast(tr("Не удалось запустить службу VPN")) }
    }

    private fun connect(node: Node, core: CoreConfig,watch:Boolean=false) {
        watchNext=watch
        pending = node to core
        runCatching {
            val intent = if(core.localProxy)null else VpnService.prepare(this)
            if (intent == null) startTunnel() else prepare.launch(intent)
        }.onFailure {
            pending = null
            toast(tr("Не удалось получить разрешение на VPN"))
        }
    }

    private fun disconnect() {
        val stop = Intent(this, EroidVpnService::class.java).setAction(EroidVpnService.ACTION_STOP)
        runCatching { startService(stop) }.onFailure { stopService(stop) }
    }

    private fun copy(label: String, text: String) {
        runCatching {
            val clip = ClipData.newPlainText(label, text)
            if (android.os.Build.VERSION.SDK_INT >= 33) {
                clip.description.extras = android.os.PersistableBundle().apply {
                    putBoolean(android.content.ClipDescription.EXTRA_IS_SENSITIVE, true)
                }
            }
            clipboard.setPrimaryClip(clip)
        }
            .onSuccess { toast(tr("Скопировано")) }
            .onFailure { toast(tr("Буфер обмена недоступен")) }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        lockEnabled=gate.getBoolean("lock",false)
        locked=lockEnabled
        secureWindow()
        setContent {
            if(locked) EroidVpnTheme {
                Surface(Modifier.fillMaxSize()) {
                    Column(verticalArrangement=Arrangement.Center,horizontalAlignment=Alignment.CenterHorizontally){
                        Text("eroid.",fontSize=30.sp,color=MaterialTheme.colorScheme.primary)
                        Spacer(Modifier.height(24.dp))
                        Button({changeLock(null)}) { Text(tr("Разблокировать")) }
                    }
                }
            } else Client()
        }
    }

    @Composable
    private fun Client() {
        val initial by produceState<AppSettings?>(null) {
            value = kotlinx.coroutines.withContext(PreferencesManager.io) { prefs.loadSettings() }
        }
        val loaded = initial ?: return
        if (!prefs.readable) {
            EroidVpnTheme {
                Surface(Modifier.fillMaxSize()) {
                    Column(Modifier.padding(24.dp), verticalArrangement = Arrangement.Center) {
                        Text(tr("Не удалось прочитать защищённые настройки. Запись заблокирована. Разблокируйте устройство и откройте приложение снова."))
                        Button({ finish() }) { Text(tr("Закрыть")) }
                    }
                }
            }
            return
        }
        var settings by remember { mutableStateOf(loaded) }
        LaunchedEffect(settings.reminders,settings.subscriptions) {
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                ExpiryJob.schedule(applicationContext,settings.reminders)
                ExpiryJob.checkDates(applicationContext,settings)
            }
        }
        val status by EroidVpnService.status.collectAsState()
        val activeTraffic by EroidVpnService.activeTraffic.collectAsState()
        val active by EroidVpnService.currentNode.collectAsState()
        val scope = rememberCoroutineScope()
        val logs = remember { mutableStateListOf<String>() }
        val errors = remember { mutableStateMapOf<String, String>() }
        var page by remember { mutableStateOf(Page.Home) }
        var scan by remember { mutableStateOf(false) }
        var filter by remember { mutableStateOf<String?>(null) }
        var loading by remember { mutableStateOf(false) }
        var pinging by remember { mutableStateOf(false) }
        val samples by EroidVpnService.latencies.collectAsState()
        val profiles=remember(settings.subscriptions,samples){settings.subscriptions.map { profile ->
            profile.copy(servers=profile.servers.map { node ->node.copy(pingMs=samples[node.key()]?.first) })
        }}
        val nodes = remember(profiles) { profiles.flatMap { it.servers } }
        val selected = nodes.getOrNull(settings.selectedNodeIndex)
        val currentIndex=remember(status,active,profiles,settings.selectedNodeIndex){
            val key=active?.key()
            if(status==VpnStatus.CONNECTED && key!=null)nodes.indexOfFirst{it.key()==key}
            else settings.selectedNodeIndex
        }
        val measuring by EroidVpnService.measuring.collectAsState()
        val busy = loading || pinging || measuring != null

        fun save(updated: AppSettings) {
            settings = updated
            val app = applicationContext
            prefs.enqueue(updated) {
                Toast.makeText(app, tr("Не удалось сохранить настройки в защищённом хранилище"), Toast.LENGTH_SHORT).show()
            }
        }

        fun refresh(urls: List<String>) {
            val links = urls.filter { it.isNotBlank() }.distinct()
            if (busy || links.isEmpty()) return
            loading = true
            val ids = settings.subscriptions.associate { it.url to it.hwid }
            scope.launch {
                try {
                    val results = links.chunked(3).flatMap { batch ->
                        batch.map { url -> async { url to fetcher.fetch(url, ids[url]) } }.awaitAll()
                    }.toMap()
                    val updated = settings.subscriptions.map { source ->
                        when (val res = results[source.url]) {
                            is SubscriptionFetcher.FetchResult.Success -> {
                                if (res.isDeviceLimitReached) errors[source.url] = tr("Достигнут лимит устройств.")
                                else errors.remove(source.url)
                                source.copy(servers = res.nodes, usage = res.usage)
                            }
                            is SubscriptionFetcher.FetchResult.Error -> {
                                errors[source.url] = res.message
                                source
                            }
                            null -> source
                        }
                    }
                    save(settings.withProfiles(updated))
                    if (links.any { it in errors } && page != Page.Subscriptions) {
                        toast(tr("Не все подписки обновились. Подробности в разделе «Подписки»."))
                    }
                } finally { loading = false }
            }
        }

        var askPing by remember{mutableStateOf(false)}
        fun ping() {
            if(busy || nodes.isEmpty())return
            if (status==VpnStatus.CONNECTED) {
                pinging=true
                scope.launch{
                    try {
                        val ms=kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO){EroidVpnService.pingActive()}
                        toast(ms?.let{tr("Пинг через VPN · {0} мс", it)}?:tr("Нет ответа через VPN"))
                    }finally{pinging=false}
                }
            }else if(status==VpnStatus.DISCONNECTED||status==VpnStatus.ERROR)askPing=true
            else toast(tr("Дождитесь подключения или отключите VPN"))
        }
        fun startPing(index:Int){
            askPing=false
            val intent=Intent(this,EroidVpnService::class.java).setAction(EroidVpnService.ACTION_TEST)
                .putExtra("index",index).putExtra("latency",true)
            runCatching { ContextCompat.startForegroundService(this,intent) }.onFailure { toast(tr("Не удалось начать проверку")) }
        }
        fun servers(url: String? = null) {
            filter = url
            page = Page.Servers
        }

        LaunchedEffect(Unit) {
            if (!checked && settings.checkUpdates) {checked=true;updateClient.check()}
            refresh(profiles.filter { it.servers.isEmpty() }.map { it.url })
        }
        LaunchedEffect(Unit) {
            EroidVpnService.logs.collect {
                if (logs.size >= 300) logs.removeAt(0)
                logs.add(it)
            }
        }
        BackHandler(page != Page.Home) { page = if(page==Page.Traffic) Page.Protection else Page.Home }
        EroidVpnTheme(settings.theme, settings.accent) {
            if(askPing) AlertDialog(onDismissRequest={askPing=false},title={Text(tr("Пинг через VPN"))},
                text={Text(tr("Проверим HTTPS через каждый выбранный сервер, включая Hysteria и TUIC. Используем Cloudflare, при сбое — GitHub. Результаты появятся в списке серверов."))},
                confirmButton={Column {
                    TextButton({startPing(settings.selectedNodeIndex)}){Text(tr("Выбранный сервер"))}
                    if(nodes.size>1)TextButton({startPing(-1)}){Text(tr("Все серверы · {0}", nodes.size))}
                }},dismissButton={TextButton({askPing=false}){Text(tr("Отмена"))}})
            Shell(page, { if (it == Page.Servers) servers() else page = it },
                scan = { scan = true; page = Page.Subscriptions }) {
                key(page) {
                    val entrance = remember { Animatable(0f) }
                    LaunchedEffect(Unit) { entrance.animateTo(1f, tween(if(settings.theme==AppTheme.GLASS)340 else 180)) }
                    Box(Modifier.fillMaxSize().graphicsLayer {
                        alpha = .35f + .65f * entrance.value
                        translationY = 7.dp.toPx() * (1f - entrance.value)
                    }) {
                when (page) {
                    Page.Home -> Dashboard(
                        status, active, if(settings.autoBest && active!=null) active else selected, profiles, currentIndex, pinging, busy,
                        settings.core.traffic, activeTraffic,settings.core.fallback,settings.core.localProxy,
                        switchMode={ value ->
                            if(value && settings.core.traffic.mode!=TrafficMode.ALL){
                                toast(tr("Для прокси выберите «Весь трафик»"))
                                page=Page.Traffic
                            }else save(settings.copy(core=settings.core.copy(localProxy=value)))
                        },
                        copySecret={copy(tr("Пароль локального прокси"),it)},
                        navigate = { if (it == Page.Servers) servers() else page = it },
                        ping = ::ping,
                        refresh = { refresh(profiles.map { it.url }) },
                        select = { i -> save(settings.copy(selectedNodeIndex = i,autoBest=false)) },
                        toggle = {
                            when {
                                measuring != null -> toast(tr("Сначала завершите проверку серверов"))
                                status == VpnStatus.CONNECTED || status == VpnStatus.CONNECTING || status == VpnStatus.BLOCKED -> disconnect()
                                status == VpnStatus.DISCONNECTING -> Unit
                                settings.core.traffic.empty -> {
                                    toast(tr("Сначала выберите приложения или добавьте сайты"))
                                    page = Page.Traffic
                                }
                                selected != null -> connect(selected, settings.core)
                                else -> page = Page.Subscriptions
                            }
                        }
                    )
                    Page.Servers -> ServerList(
                        profiles, currentIndex, filter, busy, pinging, settings, ::save,
                        onFilter = { filter = it },
                        refresh = { refresh(profiles.map { it.url }) }, ping = ::ping,
                        add = { page = Page.Subscriptions },
                        select = {
                            save(settings.copy(selectedNodeIndex = it,autoBest=false))
                            page = Page.Home
                            if (status == VpnStatus.CONNECTED) toast(tr("Сервер сменится при следующем подключении"))
                        }
                    )
                    Page.Subscriptions -> Subscriptions(
                        profiles, errors, loading, busy, ::servers, ::refresh,
                        scan = scan, scanned = {scan = false},
                        add = { links ->
                            val new = links.distinct().filter { url -> profiles.none { it.url == url } }
                            if (new.isEmpty()) toast(tr("Эти подписки уже добавлены"))
                            else {
                                save(settings.withProfiles(profiles + new.map { SubscriptionProfile(it) }))
                                refresh(new)
                            }
                        },
                        remove = { source ->
                            errors.remove(source.url)
                            save(settings.withProfiles(profiles - source))
                        },
                        setHwid = { profile, id ->
                            save(settings.copy(subscriptions = settings.subscriptions.map {
                                if (it.url == profile.url) it.copy(hwid = id.ifBlank { null }) else it
                            }))
                        },
                        copy = { copy(tr("Подписка"), it) }
                    )
                    Page.Settings -> SettingsPanel(
                        settings, ::save, { page = it },
                        busy = busy,
                        restore = { backup ->
                            val restored = backup.restore(settings)
                            val added = restored.subscriptions.drop(settings.subscriptions.size).map { it.url }
                            save(restored)
                            refresh(added)
                            toast(tr("Настройки применены. Новых подписок — {0}", added.size))
                        },
                    )
                    Page.Traffic -> TrafficPanel(settings.core.traffic, activeTraffic, nodes,{page=Page.Protection}) {
                        save(settings.copy(core = settings.core.copy(traffic = it,localProxy=settings.core.localProxy && it.mode==TrafficMode.ALL)))
                    }
                    Page.Protection -> Protection(settings.core,{page=Page.Traffic}) { save(settings.copy(core = it)) }
                    Page.Logs -> LogPanel(logs, { logs.clear() }, { copy(tr("Журнал"), logs.joinToString("\n")) })
                    }
                }
                }
            }
        }
    }
}
