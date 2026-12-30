package com.eroid.vpn.ui
import com.eroid.vpn.tr

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.eroid.vpn.model.*
import com.eroid.vpn.ui.theme.LocalThemeColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal data class AppItem(val id: String, val label: String)

@Suppress("DEPRECATION")
internal fun launchableApps(context: Context): List<AppItem> {
    val pm = context.packageManager
    val intent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
    return pm.queryIntentActivities(intent, 0)
        .distinctBy { it.activityInfo.packageName }
        .filter { it.activityInfo.packageName != context.packageName }
        .map {
            val id = it.activityInfo.packageName
            AppItem(id, runCatching { it.loadLabel(pm).toString() }.getOrDefault(id))
        }.sortedBy { it.label.lowercase() }
}

@Composable
fun TrafficPanel(traffic: Traffic, active: Traffic?, nodes: List<Node>, back:()->Unit, save: (Traffic) -> Unit) {
    val c = LocalThemeColors.current
    val context = LocalContext.current.applicationContext
    val focus = LocalFocusManager.current
    var search by rememberSaveable { mutableStateOf("") }
    var domain by rememberSaveable { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var refresh by remember { mutableIntStateOf(0) }
    var loading by remember { mutableStateOf(false) }
    var installed by remember { mutableStateOf(emptyList<AppItem>()) }
    LaunchedEffect(traffic.mode, refresh) {
        if (traffic.mode == TrafficMode.APPS) {
            loading = true
            installed = withContext(Dispatchers.IO) {
                runCatching { launchableApps(context) }.getOrDefault(emptyList())
            }
            loading = false
        }
    }
    val apps = remember(installed, traffic.apps, search) {
        val present = installed.mapTo(hashSetOf()) { it.id }
        val missing = traffic.apps.filterNot { it in present }.map { AppItem(it, tr("Нет в списке устройства")) }
        (missing + installed).filter { it.label.contains(search, true) || it.id.contains(search, true) }
    }
    LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(10.dp),
        contentPadding = PaddingValues(vertical = 18.dp)) {
        item {
            Action(tr("‹  Маршрутизация"),click=back)
            Heading(tr("Приложения и сайты"))
            Spacer(Modifier.height(14.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                TrafficMode.entries.forEach { mode ->
                    val selected = mode == traffic.mode
                    Surface(onClick = {
                        focus.clearFocus()
                        if (!selected) save(traffic.copy(mode = mode))
                    }, modifier = Modifier.weight(if (mode == TrafficMode.APPS) 1.65f else 1f),
                        color = if (selected) c.primary.copy(.12f) else c.surfaceElevated,
                        border = BorderStroke(1.dp, if (selected) c.primary else c.border),
                        shape = RoundedCornerShape(10.dp)) {
                        Box(Modifier.heightIn(min = 46.dp), contentAlignment = Alignment.Center) {
                            Text(if (mode == TrafficMode.ALL) tr("Всё") else mode.title, fontSize = 14.sp,
                                color = if (selected) c.primary else c.primaryText, fontWeight = FontWeight.Bold)
                        }
                    }
                }
            }
        }

        item {
            Panel {
                if (traffic.mode == TrafficMode.APPS) {
                    Toggle(tr("Всё через VPN, кроме выбранных"),traffic.exclude) { save(traffic.copy(exclude = it)) }
                    if (!traffic.exclude && android.os.Build.VERSION.SDK_INT < 29)
                        Text(tr("Выбор сервера для приложения требует Android 10 или новее."), color = c.textMuted)
                }
                Text(traffic.summary, fontWeight = FontWeight.Bold, color = c.primary)
                Text(when (traffic.mode) {
                    TrafficMode.ALL -> tr("VPN работает для всего устройства с учётом ваших исключений.")
                    TrafficMode.APPS -> if (traffic.exclude) tr("Отмеченные приложения подключатся напрямую. Остальные — через VPN.") else tr("Отметьте приложения для VPN. Остальные подключатся напрямую.")
                    TrafficMode.SITES -> tr("VPN для выбранных доменов и их поддоменов. Остальной трафик идёт напрямую. Если браузер скрывает домен, выберите сам браузер в разделе «Приложения».")
                }, color = c.secondaryText, fontSize = 14.sp, lineHeight = 20.sp)
                if (traffic.empty) Text(tr("Чтобы подключиться, заполните список."), color = c.pingMedium, fontSize = 13.sp)
                if (active != null && active != traffic) {
                    Text(tr("Сейчас — {0}. Переподключите VPN, чтобы применить выбор.", active.summary),
                        color = c.pingMedium, fontSize = 13.sp)
                }
            }
        }
        when (traffic.mode) {
            TrafficMode.ALL -> Unit
            TrafficMode.APPS -> {
                item {
                    OutlinedTextField(search, { search = it }, Modifier.fillMaxWidth(), singleLine = true,
                        placeholder = { Text(tr("Поиск приложений"), fontSize = 14.sp) },
                        leadingIcon = { Icon(Icons.Outlined.Search, null) },
                        trailingIcon = {
                            IconButton({ refresh++ }) { Icon(Icons.Outlined.Refresh, tr("Обновить список")) }
                        }, shape = RoundedCornerShape(10.dp))
                }
                if (loading) item { LinearProgressIndicator(Modifier.fillMaxWidth()) }
                else if (apps.isEmpty()) item { Text(tr("Нет подходящих приложений"), color = c.secondaryText) }
                items(apps, key = { it.id }) { app ->
                    val selected = app.id in traffic.apps
                    Surface(onClick = {
                        save(traffic.copy(apps = if (selected) traffic.apps - app.id else traffic.apps + app.id,
                            assigned = if (selected) traffic.assigned - app.id else traffic.assigned))
                    }, modifier = Modifier.fillMaxWidth(), shape = RoundedCornerShape(10.dp),
                        color = if (selected) c.primary.copy(.09f) else c.surfaceElevated.copy(.85f),
                        border = BorderStroke(1.dp, if (selected) c.primary.copy(.5f) else c.border)) {
                        Row(Modifier.padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text(app.label, fontWeight = FontWeight.Bold, fontSize = 15.sp, maxLines = 2,
                                    overflow = TextOverflow.Ellipsis, color = if (selected) c.primary else c.primaryText)
                                Text(app.id, color = c.secondaryText, fontSize = 12.sp, lineHeight = 17.sp)
                            }
                            Checkbox(selected, onCheckedChange = null)
                        }
                    }
                    if (selected && !traffic.exclude && android.os.Build.VERSION.SDK_INT >= 29) {
                        ServerChoice(nodes,traffic.assigned[app.id],tr("Основной сервер")) { key ->
                            save(traffic.copy(assigned = if(key == null) traffic.assigned - app.id else traffic.assigned + (app.id to key)))
                        }
                    }
                }
            }
            TrafficMode.SITES -> {
                item {
                    OutlinedTextField(domain, { domain = it; error = null }, Modifier.fillMaxWidth(),
                        singleLine = true, label = { Text(tr("Домен или ссылка")) },
                        placeholder = { Text("example.com") }, isError = error != null,
                        shape = RoundedCornerShape(10.dp),
                        trailingIcon = { IconButton({
                            val host = normalizeSite(domain)
                            error = when {
                                host == null -> tr("Укажите домен, например example.com")
                                host in traffic.sites -> tr("Сайт уже в списке")
                                else -> {
                                    save(traffic.copy(sites = traffic.sites + host))
                                    domain = ""
                                    focus.clearFocus()
                                    null
                                }
                            }
                        }) { Icon(Icons.Outlined.AddCircle, tr("Добавить сайт"), tint = c.primary) } })
                    error?.let { Text(it, color = c.pingBad, fontSize = 13.sp) }
                }
                items(traffic.sites, key = { it }) { host ->
                    Surface(color = c.surfaceElevated, shape = RoundedCornerShape(10.dp)) {
                        Row(Modifier.fillMaxWidth().padding(start = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                            Icon(Icons.Outlined.Language, null, tint = c.primary)
                            Text(host, Modifier.weight(1f).padding(horizontal = 10.dp), fontSize = 15.sp)
                            IconButton({ save(traffic.copy(sites = traffic.sites - host)) }) {
                                Icon(Icons.Outlined.Close, tr("Удалить {0}", host), tint = c.secondaryText)
                            }
                        }
                    }
                }
            }
        }
    }
}
