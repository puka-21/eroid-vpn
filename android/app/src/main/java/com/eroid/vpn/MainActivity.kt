package com.eroid.vpn

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri
import android.net.VpnService
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.*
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
    private val fetcher by lazy { SubscriptionFetcher(this) }
    private val prefs by lazy { PreferencesManager(this) }
    private val clipboard by lazy { getSystemService(ClipboardManager::class.java) }
    private var pending: Pair<Node, CoreConfig>? = null

    private val prepare = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        if (it.resultCode == Activity.RESULT_OK) startTunnel()
        else {
            pending = null
            toast("Разрешение на VPN отклонено")
        }
    }

    private fun toast(text: String) = Toast.makeText(this, text, Toast.LENGTH_SHORT).show()

    private fun startTunnel() {
        val (node, core) = pending ?: return
        pending = null
        val intent = Intent(this, EroidVpnService::class.java).apply {
            action = EroidVpnService.ACTION_START
            putExtra(EroidVpnService.EXTRA_NODE, node)
            putExtra(EroidVpnService.EXTRA_CORE, core)
        }
        runCatching { ContextCompat.startForegroundService(this, intent) }
            .onFailure { toast("Не удалось запустить службу VPN") }
    }

    private fun connect(node: Node, core: CoreConfig) {
        pending = node to core
        runCatching {
            val intent = VpnService.prepare(this)
            if (intent == null) startTunnel() else prepare.launch(intent)
        }.onFailure {
            pending = null
            toast("Не удалось получить разрешение на VPN")
        }
    }

    private fun disconnect() {
        val stop = Intent(this, EroidVpnService::class.java).setAction(EroidVpnService.ACTION_STOP)
        runCatching { startService(stop) }.onFailure { stopService(stop) }
    }

    private fun copy(label: String, text: String) {
        runCatching { clipboard.setPrimaryClip(ClipData.newPlainText(label, text)) }
            .onSuccess { toast("Скопировано") }
            .onFailure { toast("Буфер обмена недоступен") }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent { Client() }
    }

    @Composable
    private fun Client() {
        var settings by remember { mutableStateOf(prefs.loadSettings()) }
        val status by EroidVpnService.status.collectAsState()
        val webPort by EroidVpnService.webPort.collectAsState()
        var openHost by remember { mutableStateOf<String?>(null) }
        val activeTraffic by EroidVpnService.activeTraffic.collectAsState()
        val active by EroidVpnService.currentNode.collectAsState()
        val scope = rememberCoroutineScope()
        val logs = remember { mutableStateListOf<String>() }
        val errors = remember { mutableStateMapOf<String, String>() }
        var page by remember { mutableStateOf(Page.Home) }
        var filter by remember { mutableStateOf<String?>(null) }
        var loading by remember { mutableStateOf(false) }
        var pinging by remember { mutableStateOf(false) }
        val profiles = settings.subscriptions
        val nodes = remember(profiles) { profiles.flatMap { it.servers } }
        val selected = nodes.getOrNull(settings.selectedNodeIndex)
        val busy = loading || pinging

        fun save(updated: AppSettings) {
            settings = updated
            prefs.saveSettings(updated)
        }

        fun refresh(urls: List<String>) {
            val links = urls.filter { it.isNotBlank() }.distinct()
            if (busy || links.isEmpty()) return
            loading = true
            val hwid = settings.customHwid
            scope.launch {
                try {
                    val results = links.chunked(3).flatMap { batch ->
                        batch.map { url -> async { url to fetcher.fetch(url, hwid) } }.awaitAll()
                    }.toMap()
                    val updated = settings.subscriptions.map { source ->
                        when (val res = results[source.url]) {
                            is SubscriptionFetcher.FetchResult.Success -> {
                                if (res.isDeviceLimitReached) errors[source.url] = "Достигнут лимит устройств."
                                else errors.remove(source.url)
                                source.copy(servers = res.nodes)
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
                        toast("Не все подписки обновились. Подробности в разделе «Подписки».")
                    }
                } finally { loading = false }
            }
        }

        fun ping() {
            if (busy || nodes.isEmpty()) return
            pinging = true
            scope.launch {
                try {
                    val tester = PingTester()
                    val updated = profiles.map { profile ->
                        val measured = profile.servers.chunked(12).flatMap { group ->
                            group.map { server -> async { server.copy().also { tester.testPing(it) } } }.awaitAll()
                        }
                        profile.copy(servers = measured)
                    }
                    save(settings.copy(subscriptions = updated))
                } finally { pinging = false }
            }
        }

        fun servers(url: String? = null) {
            filter = url
            page = Page.Servers
        }

        LaunchedEffect(Unit) {
            refresh(profiles.filter { it.servers.isEmpty() }.map { it.url })
        }
        LaunchedEffect(Unit) {
            EroidVpnService.logs.collect {
                if (logs.size >= 300) logs.removeAt(0)
                logs.add(it)
            }
        }
        LaunchedEffect(status, openHost) {
            if (status == VpnStatus.ERROR || status == VpnStatus.DISCONNECTING) openHost = null
        }
        BackHandler(page != Page.Home) { page = Page.Home }
        EroidVpnTheme(settings.theme) {
            val browser = openHost
            val port = webPort
            if (browser != null && port != null && status == VpnStatus.CONNECTED) {
                SiteWindow(browser, port) { openHost = null }
                return@EroidVpnTheme
            }
            Shell(page, { openHost = null; page = it }) {
                when (page) {
                    Page.Home -> Dashboard(
                        status, active, selected, nodes.size, pinging,
                        settings.core.traffic, activeTraffic,
                        navigate = { if (it == Page.Servers) servers() else page = it },
                        ping = ::ping,
                        toggle = {
                            when {
                                status == VpnStatus.CONNECTED || status == VpnStatus.CONNECTING -> disconnect()
                                status == VpnStatus.DISCONNECTING -> Unit
                                settings.core.traffic.empty -> {
                                    toast("Сначала выберите приложения или добавьте сайты")
                                    page = Page.Traffic
                                }
                                selected != null -> connect(selected, settings.core)
                                else -> page = Page.Subscriptions
                            }
                        }
                    )
                    Page.Servers -> ServerList(
                        profiles, settings.selectedNodeIndex, filter, busy, pinging,
                        onFilter = { filter = it },
                        refresh = { refresh(profiles.map { it.url }) }, ping = ::ping,
                        add = { page = Page.Subscriptions },
                        select = {
                            save(settings.copy(selectedNodeIndex = it))
                            page = Page.Home
                            if (status == VpnStatus.CONNECTED) toast("Сервер сменится при следующем подключении")
                        }
                    )
                    Page.Subscriptions -> Subscriptions(
                        profiles, errors, loading, busy, ::servers, ::refresh,
                        add = { links ->
                            val new = links.distinct().filter { url -> profiles.none { it.url == url } }
                            if (new.isEmpty()) toast("Эти подписки уже добавлены")
                            else {
                                save(settings.withProfiles(profiles + new.map { SubscriptionProfile(it) }))
                                refresh(new)
                            }
                        },
                        remove = { source ->
                            errors.remove(source.url)
                            save(settings.withProfiles(profiles - source))
                        },
                        copy = { copy("Подписка", it) }
                    )
                    Page.Settings -> SettingsPanel(
                        settings, fetcher.getHardwareId(settings.customHwid), ::save, { page = it },
                        copy = { copy("HWID", it) },
                        paste = {
                            val text = runCatching { clipboard.primaryClip?.getItemAt(0)?.text?.toString()?.trim() }.getOrNull()
                            if (text.isNullOrEmpty()) toast("Буфер обмена пуст")
                            else save(settings.copy(customHwid = text))
                        },
                        bot = {
                            runCatching { startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://t.me/ruvpn"))) }
                                .onFailure { toast("Не удалось открыть браузер") }
                        }
                    )
                    Page.Traffic -> TrafficPanel(settings.core.traffic, activeTraffic, openSite = { host ->
                        when {
                            status == VpnStatus.CONNECTED && webPort != null -> openHost = host
                            status == VpnStatus.CONNECTED -> toast("Переподключите VPN в режиме «Сайты»")
                            status == VpnStatus.CONNECTING || status == VpnStatus.DISCONNECTING -> toast("Подождите завершения переключения VPN")
                            selected == null -> page = Page.Subscriptions
                            else -> {
                                openHost = host
                                connect(selected, settings.core)
                            }
                        }
                    }) {
                        save(settings.copy(core = settings.core.copy(traffic = it)))
                    }
                    Page.Protection -> Protection(settings.core) { save(settings.copy(core = it)) }
                    Page.Logs -> LogPanel(logs, { logs.clear() }, { copy("Журнал", logs.joinToString("\n")) })
                }
            }
        }
    }
}
