package com.eroid.vpn.ui
import com.eroid.vpn.tr
import com.eroid.vpn.Languages

import android.net.Uri
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.AltRoute
import androidx.compose.material.icons.automirrored.outlined.ReceiptLong
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.eroid.vpn.model.*
import com.eroid.vpn.ui.theme.LocalThemeColors

private fun SubscriptionProfile.label(index: Int) =
    "${index+1} · ${Uri.parse(url).host ?: tr("Локальный профиль")}"

@Composable
internal fun Action(label: String, enabled: Boolean = true, color: Color = LocalThemeColors.current.primary, click: () -> Unit) {
    val c = LocalThemeColors.current
    OutlinedButton(click, enabled = enabled, shape = RoundedCornerShape(9.dp),
        border = BorderStroke(1.dp,c.border), contentPadding = PaddingValues(horizontal = 12.dp,vertical = 7.dp),
        colors = ButtonDefaults.outlinedButtonColors(contentColor = color,containerColor = c.surfaceElevated)) {
        Text(label, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
    }
}

@Composable
internal fun Choice(label: String, choices: List<String>, onSelect: (Int) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        OutlinedButton({ open = true },Modifier.fillMaxWidth(),shape = RoundedCornerShape(10.dp),
            border = BorderStroke(1.dp,LocalThemeColors.current.border)) {
            Text(label,Modifier.weight(1f),maxLines = 1,overflow = TextOverflow.Ellipsis)
            Icon(Icons.Outlined.ExpandMore,null)
        }
        DropdownMenu(expanded = open,onDismissRequest = {open = false}) {
            choices.forEachIndexed { i, text ->
                DropdownMenuItem(text = { Text(text) },onClick = { open = false; onSelect(i) })
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Subscriptions(profiles: List<SubscriptionProfile>, errors: Map<String,String>, loading: Boolean,
    busy: Boolean, servers: (String?) -> Unit, refresh: (List<String>) -> Unit, add: (List<String>) -> Unit,
    scan: Boolean, scanned: () -> Unit,
    remove: (SubscriptionProfile) -> Unit, setHwid: (SubscriptionProfile, String) -> Unit, copy: (String) -> Unit) {
    val c = LocalThemeColors.current
    var input by remember { mutableStateOf("") }
    var deleting by remember { mutableStateOf<SubscriptionProfile?>(null) }
    val links = remember(input) { input.lineSequence().map { it.trim() }.filter { it.isNotEmpty() }.distinct().toList() }
    val invalid = links.size > 256 || links.any { !com.eroid.vpn.core.subscriptionLink(it) }
    LazyColumn(Modifier.fillMaxSize(),contentPadding = PaddingValues(vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item {
            Heading(tr("Подписки"))
            if (profiles.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Action(if (loading) tr("Загрузка…") else tr("Обновить все"), !busy) { refresh(profiles.map { it.url }) }
                Action(tr("Серверы ({0})", profiles.sumOf { it.servers.size })) { servers(null) }
            }
        }
        item {
            Panel {
                Text(tr("Добавить подписки"), fontWeight = FontWeight.Bold)
                Text(tr("HTTPS-подписки и ссылки по одной на строку. Hysteria 2, VLESS, VMess, TUIC, Shadowsocks и другие протоколы."),color = c.secondaryText,fontSize = 14.sp)
                QrActions(scan, scanned) { link ->
                    input = (input.lines() + link).map { it.trim() }.filter { it.isNotEmpty() }.distinct().joinToString("\n")
                }
                OutlinedTextField(input, {input = it}, Modifier.fillMaxWidth(), minLines = 3, maxLines = 6,
                    placeholder = { Text("https://…\nhttps://…") }, isError = invalid, shape = RoundedCornerShape(10.dp))
                if (invalid) Text(tr("Проверьте ссылки. До 256 ссылок HTTPS или поддерживаемых профилей."),color = c.pingBad,fontSize = 13.sp)
                Action(tr("Добавить"), !busy && links.isNotEmpty() && !invalid) { add(links); input = "" }
            }
        }
        itemsIndexed(profiles) { i, source ->
            Panel {
                Text(source.label(i),fontWeight = FontWeight.Bold)
                if (source.url.startsWith("https://")) {
                    Text(tr("HWID нужен только для привязки у провайдера. Если заполнить поле, значение уйдёт в заголовке X-HWID при обновлении этой подписки. Пустое поле отключает отправку."),
                        color = c.secondaryText, fontSize = 13.sp)
                    OutlinedTextField(source.hwid.orEmpty(), { value ->
                        if (com.eroid.vpn.core.validHwid(value)) setHwid(source, value)
                    }, Modifier.fillMaxWidth(), enabled = !busy, singleLine = true,
                        label = { Text(tr("HWID для этой подписки")) },
                        visualTransformation = androidx.compose.ui.text.input.PasswordVisualTransformation())
                    if (!source.hwid.isNullOrEmpty()) Action(tr("Отключить отправку HWID"), !busy) { setHwid(source, "") }
                }
                source.usage?.let { Text(it.label(),fontSize=13.sp,color=c.primary) }
                errors[source.url]?.let { msg ->
                    Text(msg,color = c.pingBad,fontSize = 13.sp)
                    if (source.servers.isNotEmpty()) Text(tr("Сохранены прежние серверы"),fontSize = 13.sp,color = c.secondaryText)
                }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Action(tr("Серверы ({0})", source.servers.size),source.servers.isNotEmpty()) { servers(source.url) }
                    if (source.url.isNotBlank()) {
                        Action(tr("Обновить"),!busy) { refresh(listOf(source.url)) }
                        Action(tr("Копировать")) { copy(source.url) }
                    }
                    Action(tr("Удалить"),!busy,c.pingBad) { deleting = source }
                }
            }
        }
    }
    deleting?.let { profile ->
        AlertDialog(onDismissRequest = { deleting = null },title = {Text(tr("Удалить подписку?"))},
            text = {Text(tr("Её серверы исчезнут из списка на этом устройстве."))},
            confirmButton = {TextButton({ remove(profile); deleting = null }) {Text(tr("Удалить"),color = c.pingBad)}},
            dismissButton = {TextButton({deleting = null}) {Text(tr("Отмена"))}})
    }
}

@Composable
fun ServerList(profiles: List<SubscriptionProfile>, current: Int, filter: String?, busy: Boolean, pinging: Boolean,
               settings: AppSettings, save:(AppSettings)->Unit, onFilter: (String?) -> Unit, refresh: () -> Unit,
               ping: () -> Unit, add: () -> Unit, select: (Int) -> Unit) {
    val c = LocalThemeColors.current
    var search by rememberSaveable { mutableStateOf("") }
    val scores by com.eroid.vpn.service.EroidVpnService.results.collectAsState()
    val favorites=remember(settings.favorites){ settings.favorites.toSet() }
    var stars by rememberSaveable { mutableStateOf(false) }
    val visible = remember(profiles, filter, search, favorites, stars, settings.sorting, scores) {
        var index = 0
        val rows=buildList {
            profiles.forEachIndexed { source, profile ->
                profile.servers.forEach { node ->
                    if ((!stars || node.key() in favorites) && (filter == null || filter == profile.url) &&
                        listOf(node.name,node.protocol,node.address).any { it.contains(search.trim(),true) }) {
                        add(Triple(index,source,node))
                    }
                    index++
                }
            }
        }
        when(settings.sorting) {
            1 -> rows.sortedBy { it.third.name.lowercase() }
            2 -> rows.sortedBy { it.third.pingMs?.takeIf{ms->ms>0} ?: Long.MAX_VALUE }
            3 -> rows.sortedByDescending { it.third.key() in favorites }
            4 -> rows.sortedByDescending { scores[it.third.key()] ?: -1.0 }
            else -> rows
        }
    }
    LazyColumn(Modifier.fillMaxSize(),contentPadding=PaddingValues(vertical=14.dp),verticalArrangement=Arrangement.spacedBy(9.dp)) {
        item { Column(verticalArrangement=Arrangement.spacedBy(8.dp)) {
            Heading(tr("Серверы · {0}", visible.size))
            if (profiles.none { it.servers.isNotEmpty() }) {
                LinkRow(Icons.Outlined.Link,tr("Подписки"),tr("Добавить или обновить серверы"),add)
            } else {
                SpeedControls(current,profiles.sumOf { it.servers.size },busy)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Action(if (pinging) tr("Замер…") else tr("Пинг через VPN"),!busy,click = ping)
                    Action(tr("Обновить все"),!busy,click = refresh)
                }
                Toggle(tr("Лучший пинг при подключении"),settings.autoBest) { save(settings.copy(autoBest=it)) }
                if(settings.autoBest) Text(tr("Сначала пинг через VPN за 10 минут, затем проверка TCP или замер скорости UDP."),fontSize=13.sp,color=c.textMuted)
                Row(verticalAlignment=Alignment.CenterVertically,horizontalArrangement=Arrangement.spacedBy(8.dp)) {
                    val choices=listOf(tr("Порядок подписки"),tr("По имени"),tr("По пингу"),tr("Избранные сверху"),tr("По скорости"))
                    Box(Modifier.weight(1f)){ Choice(choices.getOrElse(settings.sorting){choices.first()},choices){save(settings.copy(sorting=it))} }
                    Action(if(stars)tr("Все") else tr("★ Избранное")) {stars=!stars}
                }
                if(profiles.size>1) {
                    val labels = listOf(tr("Все подписки")) + profiles.mapIndexed { i, p -> p.label(i) }
                    Choice(labels[profiles.indexOfFirst {it.url==filter}+1],labels) { onFilter(profiles.getOrNull(it-1)?.url) }
                }
                OutlinedTextField(search,{ search = it },Modifier.fillMaxWidth(),singleLine = true,
                    placeholder = { Text(tr("Поиск по названию или протоколу"),fontSize = 14.sp) },
                    leadingIcon = { Icon(Icons.Outlined.Search,null) }, shape = RoundedCornerShape(10.dp))
                if (visible.isEmpty()) Text(tr("Ничего не найдено"),color = c.textMuted)
            }
        } }
        items(visible,key = { it.first }) { (i, source, node) ->
            val chosen = current == i
            Surface(onClick = { select(i) },modifier = Modifier.fillMaxWidth(),shape = RoundedCornerShape(10.dp),
                color = if (chosen) c.primary.copy(.1f) else c.surfaceElevated.copy(.83f),
                border = BorderStroke(1.dp,if (chosen) c.primary.copy(.45f) else c.border)) {
                Row(Modifier.padding(10.dp),verticalAlignment = Alignment.CenterVertically,horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Column(Modifier.weight(1f)) {
                        val (code,label) = serverLabel(node.name)
                        Text((if (code.isEmpty()) "" else flag(code)+"  ")+label,fontSize = 15.sp,fontWeight = FontWeight.Bold,maxLines = 2,
                            overflow = TextOverflow.Ellipsis,color = if (chosen) c.primary else c.primaryText)
                        Text(node.protocol + if (profiles.size>1) tr("  ·  Подписка {0}", source+1) else "",color = c.secondaryText,fontSize = 13.sp)
                    }
                    val key=remember(node){node.key()}
                    val favorite=key in favorites
                    val ms = node.pingMs
                    Column(horizontalAlignment=Alignment.End) {
                        scores[key]?.let { Text(if (it<0) tr("Сбой") else tr("%.1f Мбит/с").format(it),fontSize=12.sp,color=if(it<0)c.pingBad else c.primary) }
                        Text(ms?.let { if(it<0)tr("Сбой") else tr("{0} мс", it) } ?: if(node.udpOnly)"UDP" else "—",color = when { ms == null -> c.textMuted; ms<0->c.pingBad; ms < 120 -> c.pingGood; else -> c.pingMedium })
                    }
                    IconButton({save(settings.copy(favorites=if(favorite)settings.favorites-key else settings.favorites+key))},Modifier.size(42.dp)) {
                        Icon(if(favorite) Icons.Outlined.Star else Icons.Outlined.StarBorder, tr("Избранное"),tint=if(favorite)c.primary else c.textMuted)
                    }
                }
            }
        }
    }
}

@Composable
private fun PageColumn(content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(vertical = 18.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),content = content)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SettingsPanel(settings: AppSettings, save: (AppSettings) -> Unit, navigate: (Page) -> Unit,
    busy: Boolean, restore: (com.eroid.vpn.core.SettingsTransfer) -> Unit) {
    val c = LocalThemeColors.current
    PageColumn {
        Heading(tr("Настройки"))
        var section by rememberSaveable { mutableIntStateOf(0) }
        Row(Modifier.fillMaxWidth(),horizontalArrangement=Arrangement.spacedBy(8.dp)){
            listOf(tr("Общие"),tr("Сеть"),tr("Данные")).forEachIndexed { index,label ->
                val selected = index==section
                Surface(onClick={section=index},modifier=Modifier.weight(1f),shape=RoundedCornerShape(10.dp),
                    border=BorderStroke(1.dp,if(selected)c.primary else c.border),
                    color=if(selected)c.primary.copy(.09f) else c.surface) {
                    Box(Modifier.height(42.dp),contentAlignment=Alignment.Center) {
                        Text(label,fontWeight=FontWeight.Bold,color=if(selected)c.primary else c.secondaryText,fontSize=14.sp)
                    }
                }
            }
        }
        if(section==0){
        LinkRow(Icons.Outlined.Link,tr("Подписки"),tr("Ссылки и список серверов")) { navigate(Page.Subscriptions) }
        Panel {
            val context=androidx.compose.ui.platform.LocalContext.current
            val languages=listOf(tr("Как в системе"),"Русский","English")
            Text(tr("Язык"),fontWeight=FontWeight.Bold)
            Choice(languages[Languages.choices.indexOf(Languages.choice)],languages){i->
                Languages.select(context,Languages.choices[i])
            }
            Text(tr("Тема оформления"),fontWeight = FontWeight.Bold)
            Choice(settings.theme.displayName,AppTheme.entries.map { it.displayName }) { save(settings.copy(theme = AppTheme.entries[it])) }
        }
        }
        SmartSettings(settings,save,busy,section)
        AdvancedSettings(settings,save,section)
        if(section==2){
        Convenience(settings, busy, restore)
        Panel {
            Text(tr("Конфиденциальность"),fontWeight = FontWeight.Bold)
            Text(tr("EROID не читает Android ID и модель телефона. HWID можно указать отдельно в карточке HTTPS-подписки. В экспорт он не входит."),fontSize = 14.sp,color = c.secondaryText)
        }
         }else if(section==1){
        LinkRow(Icons.AutoMirrored.Outlined.AltRoute,tr("Приложения и сайты"),settings.core.traffic.summary) { navigate(Page.Traffic) }
        LinkRow(Icons.Outlined.VerifiedUser,tr("Маршрутизация и защита"),tr("GeoSite, GeoIP, блокировка и DNS")) { navigate(Page.Protection) }
        }
        LinkRow(Icons.AutoMirrored.Outlined.ReceiptLong,tr("Журнал"),tr("События sing-box")) { navigate(Page.Logs) }
    }
}

@Composable
internal fun Toggle(label: String, checked: Boolean, change: (Boolean) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically,horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(label,Modifier.weight(1f),fontSize = 14.sp)
        Switch(checked,change)
    }
}

@Composable
fun Protection(core: CoreConfig, trafficPage:()->Unit, save: (CoreConfig) -> Unit) {
    PageColumn {
        Heading(tr("Маршрутизация"))
        LinkRow(Icons.AutoMirrored.Outlined.AltRoute,tr("Приложения и сайты"),core.traffic.summary,trafficPage)
        RulesPanel(core){save(core.copy(rules=it,customBypassDomains=emptyList()))}
        Panel {
            Text(tr("Защита соединения"),fontWeight=FontWeight.Bold)
            Toggle(tr("Блокировать рекламу и трекеры через DNS"),core.enableAdBlock) {save(core.copy(enableAdBlock=it))}
            if (core.traffic.mode != TrafficMode.SITES) Toggle(tr("Блокировка QUIC (HTTP/3)"),core.blockQuic) {save(core.copy(blockQuic = it))}
            Text(tr("Изменения применятся при следующем подключении."), fontSize = 13.sp,color = LocalThemeColors.current.secondaryText)
        }
        Panel {
            Text(tr("Параметры sing-box"),fontWeight = FontWeight.Bold)
            Text(tr("Стек TUN   ·   {0}", core.stack.uppercase()))
            Text(tr("Отпечаток uTLS   ·   {0}", core.utlsFingerprint))
            Text("MTU   ·   ${core.mtu}")
        }
    }
}

@Composable
fun LogPanel(logs: List<String>, clear: () -> Unit, copy: () -> Unit) {
    val c = LocalThemeColors.current
    Column(Modifier.fillMaxSize().padding(vertical = 16.dp),verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Heading(tr("Журнал sing-box"))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Action(tr("Копировать"),logs.isNotEmpty(),click = copy)
            Action(tr("Очистить"),logs.isNotEmpty(),click = clear)
        }
        if (logs.isEmpty()) Text(tr("Здесь появятся события подключения."),color = c.textMuted)
        LazyColumn(Modifier.fillMaxWidth().weight(1f),verticalArrangement = Arrangement.spacedBy(6.dp)) {
            items(logs) { Text(it,fontFamily = FontFamily.Monospace,fontSize = 12.sp,lineHeight = 16.sp,
                color = if (it.contains("error",true)) c.pingBad else c.secondaryText) }
        }
    }
}
