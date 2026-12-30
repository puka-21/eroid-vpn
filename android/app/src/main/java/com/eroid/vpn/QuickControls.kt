package com.eroid.vpn

import android.app.Activity
import android.app.PendingIntent
import android.app.StatusBarManager
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import android.widget.RemoteViews
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import com.eroid.vpn.core.PreferencesManager
import com.eroid.vpn.model.VpnStatus
import com.eroid.vpn.service.EroidVpnService
import kotlinx.coroutines.*

private fun VpnStatus.label() = when (this) {
    VpnStatus.CONNECTED -> if(EroidVpnService.localProxy.value!=null)tr("Прокси") else tr("Подключено")
    VpnStatus.DISCONNECTED -> tr("Подключить")
    VpnStatus.CONNECTING -> tr("Подключение…")
    VpnStatus.DISCONNECTING -> tr("Отключение…")
    VpnStatus.BLOCKED -> tr("Снять блокировку")
    VpnStatus.ERROR -> tr("Повторить")
}

private fun Context.quickIntent() = Intent(this, QuickToggleActivity::class.java)
    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS)

private fun Context.quickAction() = PendingIntent.getActivity(
    this, 203, quickIntent(), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
)

// Only our widget and the system tile can launch this non-exported activity.
// Starting here also lets Android show the VPN consent dialog on first use.
class QuickToggleActivity : ComponentActivity() {
    private val permission = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        if (it.resultCode == Activity.RESULT_OK) startSaved() else finish()
    }
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (savedInstanceState != null) return
        if (getSharedPreferences("access",MODE_PRIVATE).getBoolean("lock",false)) {
            startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP))
            finish()
            return
        }
        when (EroidVpnService.status.value) {
            VpnStatus.CONNECTED, VpnStatus.CONNECTING, VpnStatus.BLOCKED -> {
                val stop = Intent(this, EroidVpnService::class.java).setAction(EroidVpnService.ACTION_STOP)
                runCatching { startService(stop) }.onFailure { stopService(stop) }
                finish()
            }
            VpnStatus.DISCONNECTING -> finish()
            else -> startSaved()
        }
    }
    private fun openApp(reason: String) {
        Toast.makeText(this, reason, Toast.LENGTH_LONG).show()
        startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP))
        finish()
    }
    private fun startSaved() {
        val settings = PreferencesManager(this).loadSettings()
        val node = settings.subscriptions.flatMap { it.servers }.getOrNull(settings.selectedNodeIndex)
            ?: return openApp(tr("Сначала выберите сервер в EROID VPN"))
        if (settings.core.traffic.empty) return openApp(tr("Заполните список приложений или сайтов для VPN"))
        runCatching {
            val consent = if(settings.core.localProxy)null else VpnService.prepare(this)
            if (consent != null) permission.launch(consent) else {
                val start = Intent(this, EroidVpnService::class.java)
                    .setAction(EroidVpnService.ACTION_START)
                    .putExtra(EroidVpnService.EXTRA_NODE, node)
                    .putExtra(EroidVpnService.EXTRA_CORE, settings.core)
                ContextCompat.startForegroundService(this, start)
                finish()
            }
        }.onFailure { openApp(tr("Откройте EROID для подключения")) }
    }
}

class VpnWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        update(context, EroidVpnService.status.value)
    }
    companion object {
        fun update(context: Context, status: VpnStatus) {
            val manager = AppWidgetManager.getInstance(context)
            val ids = manager.getAppWidgetIds(ComponentName(context, VpnWidget::class.java))
            if (ids.isEmpty()) return
            val views = RemoteViews(context.packageName, R.layout.vpn_widget)
            views.setTextViewText(R.id.widget_status, status.label())
            views.setTextColor(R.id.widget_status, if (status == VpnStatus.CONNECTED) 0xff55dfac.toInt() else 0xff59dce7.toInt())
            views.setOnClickPendingIntent(R.id.widget_toggle, context.quickAction())
            manager.updateAppWidget(ids, views)
        }
    }
}

class VpnTile : TileService() {
    private var listening: Job? = null
    override fun onStartListening() {
        super.onStartListening()
        listening?.cancel()
        listening = CoroutineScope(Dispatchers.Main).launch {
            kotlinx.coroutines.flow.combine(EroidVpnService.status,Languages.revisions){ value,_->value }.collect { status ->
                val tile = qsTile ?: return@collect
                tile.state = when (status) {
                    VpnStatus.CONNECTED, VpnStatus.CONNECTING, VpnStatus.BLOCKED -> Tile.STATE_ACTIVE
                    VpnStatus.DISCONNECTING -> Tile.STATE_UNAVAILABLE
                    else -> Tile.STATE_INACTIVE
                }
                tile.label = getString(R.string.app_name)
                if (Build.VERSION.SDK_INT >= 29) tile.subtitle = status.label()
                tile.updateTile()
            }
        }
    }
    override fun onStopListening() { listening?.cancel(); super.onStopListening() }
    override fun onDestroy() { listening?.cancel(); super.onDestroy() }
    // Android 7–13 only expose the Intent overload. API 34+ always uses PendingIntent below.
    @android.annotation.SuppressLint("StartActivityAndCollapseDeprecated")
    @Suppress("DEPRECATION")
    override fun onClick() {
        super.onClick()
        unlockAndRun {
            if (Build.VERSION.SDK_INT >= 34) startActivityAndCollapse(quickAction())
            else startActivityAndCollapse(quickIntent())
        }
    }
}

fun Activity.addQuickControl(tile: Boolean) {
    fun message(text: String) = Toast.makeText(this, text, Toast.LENGTH_LONG).show()
    val manual = if (tile) tr("Откройте шторку → Изменить → EROID VPN")
        else tr("Удерживайте палец на рабочем столе → Виджеты → EROID VPN")
    runCatching {
        if (tile && Build.VERSION.SDK_INT >= 33) {
            getSystemService(StatusBarManager::class.java).requestAddTileService(
                ComponentName(this, VpnTile::class.java), getString(R.string.app_name),
                Icon.createWithResource(this, R.drawable.ic_vpn), mainExecutor
            ) { result ->
                when (result) {
                    StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ADDED -> message(tr("Кнопка добавлена"))
                    StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ALREADY_ADDED -> message(tr("Кнопка уже есть в шторке"))
                    else -> message(manual)
                }
            }
        } else if (!tile && Build.VERSION.SDK_INT >= 26) {
            val manager = AppWidgetManager.getInstance(this)
            if (!manager.isRequestPinAppWidgetSupported ||
                !manager.requestPinAppWidget(ComponentName(this, VpnWidget::class.java), null, null)) message(manual)
        } else message(manual)
    }.onFailure { message(manual) }
}
