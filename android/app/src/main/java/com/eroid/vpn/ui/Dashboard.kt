package com.eroid.vpn.ui
import com.eroid.vpn.tr

import androidx.compose.foundation.*
import androidx.compose.animation.core.*
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.AltRoute
import androidx.compose.material.icons.automirrored.outlined.ReceiptLong
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.PathEffect
import com.eroid.vpn.service.EroidVpnService
import com.eroid.vpn.model.*
import com.eroid.vpn.ui.theme.LocalThemeColors

enum class Page { Home, Servers, Subscriptions, Settings, Protection, Traffic, Logs }

private fun Modifier.frost(glass:Boolean,radius:Int):Modifier {
    if(!glass)return this
    val shape=RoundedCornerShape(radius.dp)
    return this.background(Brush.linearGradient(listOf(Color(0x23FFFFFF), Color(0x040A1122), Color(0x155ED5FF))),shape)
        .border(1.dp,Brush.linearGradient(listOf(Color(0x85EEF7FF),Color(0x163DA9F3),Color(0x54C4C8FF))),shape)
}

@Composable
fun Shell(page: Page, navigate: (Page) -> Unit, scan: () -> Unit, content: @Composable () -> Unit) {
    val c = LocalThemeColors.current
    val focus=when(page){Page.Home->.18f;Page.Servers->.38f;Page.Protection,Page.Traffic->.64f;else->.86f}
    val glow=animateFloatAsState(focus,tween(550),label="glass")
    Column(Modifier.fillMaxSize().background(c.background).drawBehind {
        if(c.glass){
            val w=size.width; val h=size.height
            fun light(x:Float,y:Float,r:Float,color:Color){
                drawRect(Brush.radialGradient(listOf(color,Color.Transparent),Offset(x*w,y*h),r*maxOf(w,h*.55f)))
            }
            light(glow.value,.02f,.81f,Color(0x803CA1B5))
            light(1.02f,.5f,.77f,Color(0x9E6356C5))
            light(.02f,.84f,.67f,Color(0x66356CB2))
        }
    }.safeDrawingPadding().imePadding(),
        horizontalAlignment = Alignment.CenterHorizontally) {
        Row(Modifier.widthIn(max = 700.dp).fillMaxWidth().height(56.dp).padding(start = 18.dp,end = 6.dp),
            verticalAlignment = Alignment.CenterVertically) {
            if (page != Page.Home) IconButton({ navigate(Page.Home) }) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, tr("На главную"))
            }
            Row(Modifier.weight(1f).clickable { navigate(Page.Home) }) {
                Text("eroid",fontWeight = FontWeight.ExtraBold,fontSize = 26.sp,letterSpacing = (-1).sp)
                Text(".",color = c.primary,fontWeight = FontWeight.Black,fontSize = 26.sp)
            }
            IconButton(scan) { Icon(Icons.Outlined.QrCodeScanner,tr("Сканировать QR-код"),Modifier.size(21.dp)) }
            IconButton({navigate(Page.Subscriptions)}) { Icon(Icons.Outlined.Add,tr("Добавить подписку"),Modifier.size(25.dp)) }
        }
        Box(Modifier.widthIn(max = 700.dp).fillMaxWidth().weight(1f).padding(horizontal = 17.dp)) { content() }
        HorizontalDivider(color = c.border)
        Row(Modifier.widthIn(max = 700.dp).fillMaxWidth().height(58.dp)) {
            for ((dest, image, text) in listOf(Triple(Page.Home, Icons.Outlined.Home, tr("Главная")),
                Triple(Page.Servers, Icons.Outlined.Dns, tr("Серверы")),
                Triple(Page.Protection, Icons.AutoMirrored.Outlined.AltRoute, tr("Маршруты")),
                Triple(Page.Settings, Icons.Outlined.Settings, tr("Настройки")))) {
                val active = page == dest || (dest == Page.Settings && page==Page.Logs) || (dest==Page.Protection && page==Page.Traffic) ||
                    (dest == Page.Servers && page == Page.Subscriptions)
                val tint = if (active) c.primary else c.textMuted
                Column(Modifier.weight(1f).fillMaxHeight().clickable {navigate(dest)},
                    horizontalAlignment = Alignment.CenterHorizontally,verticalArrangement = Arrangement.Center) {
                    Box(Modifier.width(58.dp).height(28.dp).background(if(active)c.primary.copy(.11f) else Color.Transparent,RoundedCornerShape(14.dp)),contentAlignment=Alignment.Center){
                        Icon(image,null,tint=tint,modifier=Modifier.size(21.dp))
                    }
                    Text(text,fontSize = 10.sp,color = tint,lineHeight = 16.sp,maxLines = 1)
                }
            }
        }
    }
}

@Composable
fun Panel(content: @Composable ColumnScope.() -> Unit) {
    val c = LocalThemeColors.current
    Surface(Modifier.fillMaxWidth().frost(c.glass,16), shape = RoundedCornerShape(16.dp),
        color = if(c.glass)c.surface else c.surface.copy(.85f), border = if(c.glass)null else BorderStroke(1.dp, c.border)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp), content = content)
    }
}

@Composable
fun Heading(label: String) {
    Text(label, color = LocalThemeColors.current.primaryText, fontWeight = FontWeight.Bold, fontSize = 20.sp)
}

@Composable
fun LinkRow(image: ImageVector, label: String, detail: String, click: () -> Unit) {
    val c = LocalThemeColors.current
    Surface(onClick = click, modifier = Modifier.fillMaxWidth(), shape = RoundedCornerShape(12.dp),
        color = c.surfaceElevated.copy(.78f), border = BorderStroke(1.dp,c.border)) {
        Row(Modifier.padding(12.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(image, null, Modifier.size(38.dp).background(c.primary.copy(.08f), CircleShape)
                .border(1.dp,c.primary.copy(.4f),CircleShape).padding(8.dp), tint = c.primary)
            Column(Modifier.weight(1f)) {
                Text(label, fontWeight = FontWeight.Bold, color = c.primaryText, fontSize = 15.sp,
                    maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(detail, color = c.secondaryText, fontSize = 13.sp, lineHeight = 18.sp)
            }
            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = c.secondaryText, modifier = Modifier.size(20.dp))
        }
    }
}

val Node.protocol: String get() = when (type) {
    NodeType.VLESS -> if (vless?.security.equals("reality", true)) "VLESS Reality" else "VLESS"
    NodeType.WIREGUARD -> "WireGuard"
    NodeType.SHADOWSOCKS -> "Shadowsocks"
    NodeType.TROJAN -> "Trojan"
    NodeType.HYSTERIA -> "Hysteria"
    NodeType.HYSTERIA2 -> "Hysteria 2"
    NodeType.TUIC -> "TUIC v5"
    NodeType.VMESS -> "VMess"
    NodeType.ANYTLS -> "AnyTLS"
    NodeType.SNELL -> "Snell"
    NodeType.NAIVE -> "NaiveProxy"
    NodeType.HTTPS_PROXY -> "HTTPS Proxy"
    NodeType.SSH -> "SSH"
    NodeType.OPENCONNECT -> "OpenConnect"
    NodeType.OPENVPN -> "OpenVPN"
    NodeType.UNKNOWN -> "—"
}

private fun rate(value: Long?): String = when {
    value == null -> "—"
    value < 1024 -> tr("{0} Б/с", value)
    value < 1048576 -> tr("%.1f КБ/с").format(value / 1024.0)
    else -> tr("%.1f МБ/с").format(value / 1048576.0)
}

@Composable
private fun Rate(label: String, bytes: Long?, right: Boolean) {
    Column(horizontalAlignment = if (right) Alignment.End else Alignment.Start) {
        Text(label, color = LocalThemeColors.current.secondaryText, fontSize = 12.sp, lineHeight = 18.sp)
        Text(rate(bytes), fontWeight = FontWeight.Bold, fontSize = 16.sp, lineHeight = 23.sp)
    }
}

@Composable
private fun Connection(status: VpnStatus, selected: Node?, active: Node?, traffic: Traffic,
                       activeTraffic: Traffic?, backupId: String?, toggle: () -> Unit) {
    val c = LocalThemeColors.current
    val connected = status == VpnStatus.CONNECTED
    val blocked = status == VpnStatus.BLOCKED
    val pending = status == VpnStatus.CONNECTING || status == VpnStatus.DISCONNECTING
    val tint = when { blocked || status == VpnStatus.ERROR -> c.pingBad
        pending -> c.pingMedium
        connected -> c.primary
        else -> c.secondaryText }
    val waiting by EroidVpnService.waiting.collectAsState()
    val proxy by EroidVpnService.localProxy.collectAsState()
    val label = when(status) {
        VpnStatus.CONNECTED -> if(proxy!=null)tr("ПРОКСИ ВКЛЮЧЁН") else tr("ПОДКЛЮЧЕНО")
        VpnStatus.CONNECTING -> if(waiting)tr("ОЖИДАНИЕ · VPN ВЫКЛЮЧЕН") else tr("ПОДКЛЮЧЕНИЕ")
        VpnStatus.DISCONNECTING -> tr("ОТКЛЮЧЕНИЕ")
        VpnStatus.DISCONNECTED -> tr("ОТКЛЮЧЕНО")
        VpnStatus.BLOCKED -> tr("ТРАФИК ЗАБЛОКИРОВАН")
        VpnStatus.ERROR -> tr("ОШИБКА ПОДКЛЮЧЕНИЯ")
    }
    val speed by EroidVpnService.speed.collectAsState()
    var seconds by remember(status) { mutableLongStateOf(0) }
    LaunchedEffect(status) {
        while (connected) {
            val start = EroidVpnService.connectedAt
            seconds = if (start > 0) (android.os.SystemClock.elapsedRealtime() - start) / 1000 else 0
            kotlinx.coroutines.delay(1000)
        }
    }
    Column(Modifier.fillMaxWidth().background(c.surface,RoundedCornerShape(22.dp)).frost(c.glass,22).padding(horizontal = 18.dp,vertical = 16.dp),
        horizontalAlignment = Alignment.CenterHorizontally) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(6.dp).background(tint,CircleShape))
            Spacer(Modifier.width(6.dp))
            Text(label,fontSize = 11.sp,lineHeight = 16.sp,letterSpacing = .8.sp,fontWeight = FontWeight.Bold,color = tint)
        }
        val button = if (blocked) c.pingBad else c.primary
        val target = when { pending -> 0.9f; connected -> 1.05f; else -> 1f }
        val scale by animateFloatAsState(target, spring(dampingRatio = .65f), label="power")
        val progress = remember { Animatable(0f) }
        LaunchedEffect(pending,connected) {
            if (pending) while(true) { progress.animateTo(360f, tween(2400,easing=LinearEasing)); progress.snapTo(0f) }
            else progress.animateTo(if(connected) 45f else 0f, tween(450))
        }
        Box(Modifier.size(157.dp).graphicsLayer { scaleX = scale;scaleY = scale }.drawBehind {
            val rotation = progress.value
            drawContext.canvas.save()
            drawContext.canvas.translate(center.x,center.y)
            drawContext.canvas.rotate(rotation)
            drawContext.canvas.translate(-center.x,-center.y)
            drawCircle(button.copy(if (connected) .38f else .2f),radius = 60.dp.toPx(),style = Stroke(1.dp.toPx()))
            drawCircle(button.copy(.28f),radius = 71.dp.toPx(),style = Stroke(1.dp.toPx(),
                pathEffect = PathEffect.dashPathEffect(floatArrayOf(2.dp.toPx(),5.dp.toPx()))))
            drawContext.canvas.restore()
        },contentAlignment = Alignment.Center) {
            Box(Modifier.size(101.dp).clip(CircleShape).then(if(c.glass) Modifier.background(Brush.linearGradient(listOf(Color.White,button,Color(0xFFA2BAFF)))) else Modifier.background(button)).clickable(
                enabled = status != VpnStatus.DISCONNECTING, onClick = toggle),contentAlignment = Alignment.Center) {
                Icon(Icons.Outlined.PowerSettingsNew, when { blocked -> tr("Снять блокировку"); connected -> tr("Отключить VPN")
                    pending -> tr("Отменить"); else -> tr("Подключить VPN") }, Modifier.size(62.dp), tint = Color(0xFF10150D))
            }
            if (pending) CircularProgressIndicator(Modifier.size(112.dp),strokeWidth = 2.dp)
        }
        Text("%02d:%02d:%02d".format(seconds / 3600, seconds / 60 % 60, seconds % 60),
            fontWeight = FontWeight.Bold,fontSize = 22.sp,letterSpacing = 1.sp)
        Spacer(Modifier.height(4.dp))
        Text(when {
            blocked -> tr("Ядро остановлено. Отключите VPN, чтобы снять блокировку.")
            connected && active != null && active.key() == backupId -> tr("Резерв · {0}", active.name.take(28))
            connected && activeTraffic != traffic -> tr("Настройки изменились. Переподключитесь")
            connected && active!=null && active.key()!=selected?.key() -> tr("Сейчас · {0}", active.name.take(32))
            connected && proxy!=null -> tr("Только для настроенных приложений")
                        connected -> active?.name?.take(36) ?: tr("Туннель активен")
            pending -> tr("Подождите…")
            status == VpnStatus.ERROR -> tr("Проверьте профиль и журнал")
            selected == null -> tr("Добавьте подписку для подключения")
            else -> tr("Нажмите, чтобы подключиться")
        },fontSize = 13.sp, color = c.secondaryText, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        if (connected) RateChart(speed)
        else HorizontalDivider(Modifier.padding(vertical = 13.dp),color = c.border)
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Rate(tr("↓ Входящий"), if (connected) speed?.first else 0L,false)
            Rate(tr("↑ Исходящий"), if (connected) speed?.second else 0L,true)
        }
    }
}

internal fun serverLabel(name: String): Pair<String,String> {
    val cleaned = name.trim()
    if (cleaned.length >= 4 && cleaned.codePointAt(0) in 0x1F1E6..0x1F1FF && cleaned.codePointAt(2) in 0x1F1E6..0x1F1FF) {
        val flag = listOf(0,2).map { ('A'.code + cleaned.codePointAt(it) - 0x1F1E6).toChar() }.joinToString("")
        return flag to cleaned.drop(4).trim().ifEmpty { flag }
    }
    val code = Regex("^([A-Z]{2})[ |·-]+(.+)").matchEntire(cleaned)
    return if (code == null) country(cleaned) to cleaned else code.groupValues[1] to code.groupValues[2]
}

@Composable
private fun ServerEntry(node: Node, chosen: Boolean, select: () -> Unit) {
    val c = LocalThemeColors.current
    val (code, name) = serverLabel(node.name)
    val shape = RoundedCornerShape(13.dp)
    Row(Modifier.fillMaxWidth().padding(bottom = 7.dp).clip(shape)
        .background(if (chosen) c.primary.copy(.095f) else c.surface)
        .border(1.dp, if (chosen) c.primary else c.border,shape)
        .clickable(onClick = select).padding(horizontal = 14.dp,vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp)) {
        if (code.isEmpty()) Icon(Icons.Outlined.Language,null,Modifier.size(20.dp), tint = c.secondaryText)
        else Text(flag(code),fontSize = 21.sp,fontWeight = FontWeight.Bold)
        Column(Modifier.weight(1f)) {
            Text(name, fontWeight = FontWeight.SemiBold, fontSize = 15.sp,maxLines = 1,overflow = TextOverflow.Ellipsis)
            Text(when {
                node.vless?.security == "reality" -> "VLESS · REALITY"
                node.vless != null -> "VLESS · TLS"
                else -> node.protocol
            },fontSize = 11.sp, lineHeight = 17.sp,color = c.secondaryText)
        }
        val ms = node.pingMs
        Text(ms?.let { if(it<0)tr("Сбой") else tr("{0} мс", it) } ?: "—",fontSize = 12.sp,fontWeight = FontWeight.Medium,
            color = when { ms == null -> c.textMuted; ms<0->c.pingBad; ms > 180 -> c.pingMedium; else -> c.pingGood })
        if (chosen) Icon(Icons.Outlined.CheckCircle,tr("Выбрано"),Modifier.size(16.dp),tint = c.primary)
        else Box(Modifier.size(14.dp).background(c.textMuted.copy(.4f),CircleShape))
    }
}

@Composable
fun Dashboard(status: VpnStatus, active: Node?, selected: Node?, profiles: List<SubscriptionProfile>, index: Int,
    pinging: Boolean, busy: Boolean, traffic: Traffic, activeTraffic: Traffic?, backupId: String?, localProxy:Boolean, switchMode:(Boolean)->Unit,copySecret:(String)->Unit,navigate: (Page) -> Unit,
    ping: () -> Unit, refresh: () -> Unit, select: (Int) -> Unit, toggle: () -> Unit) {
    val c = LocalThemeColors.current
    val collapsed = remember { mutableStateMapOf<Int,Boolean>() }
    var menu by remember { mutableStateOf(false) }
    LazyColumn(Modifier.fillMaxSize(),contentPadding = PaddingValues(bottom = 16.dp)) {
        item { Connection(status,selected,active,traffic,activeTraffic,backupId,toggle) }
        item {
            val session by EroidVpnService.localProxy.collectAsState()
            val idle=status==VpnStatus.DISCONNECTED||status==VpnStatus.ERROR
            Column(Modifier.fillMaxWidth().padding(top=10.dp),verticalArrangement=Arrangement.spacedBy(7.dp)){
                Row(horizontalArrangement=Arrangement.spacedBy(8.dp)){
                    listOf("VPN (TUN)",tr("Прокси")).forEachIndexed { index, label ->
                        val chosen=localProxy==(index==1)
                        val tint=if(chosen)c.primary else c.secondaryText
                        Surface(onClick={ if(!chosen && idle && !busy)switchMode(index==1) },enabled=idle && !busy,
                            modifier=Modifier.weight(1f),shape=RoundedCornerShape(12.dp),
                            border=BorderStroke(1.dp,if(chosen)c.primary.copy(.55f) else c.border),
                            color=if(chosen)c.primary.copy(.09f) else c.surface){
                            Row(Modifier.fillMaxWidth().height(45.dp),verticalAlignment=Alignment.CenterVertically,
                                horizontalArrangement=Arrangement.spacedBy(8.dp,Alignment.CenterHorizontally)){
                                Icon(if(index==0)Icons.Outlined.Shield else Icons.Outlined.Language,null,Modifier.size(18.dp),tint=tint)
                                Text(label,fontWeight=FontWeight.Bold,color=tint,fontSize=14.sp)
                            }
                        }
                    }
                }
                if(localProxy){
                    val current=session
                    Text(tr("HTTP и SOCKS5 только на этом устройстве. Укажите прокси в нужном приложении. Общий VPN выключен."),fontSize=13.sp,lineHeight=18.sp,color=c.secondaryText)
                    if(current!=null && status==VpnStatus.CONNECTED){
                        Text("127.0.0.1:${current.port}   ·   eroid",fontWeight=FontWeight.Bold)
                        Column(verticalArrangement=Arrangement.spacedBy(4.dp)){
                            Action(tr("Копировать адрес")) {copySecret("127.0.0.1:${current.port}")}
                            Action(tr("Скопировать пароль сеанса")){copySecret(current.password)}
                        }
                    }
                }
                Row(Modifier.fillMaxWidth().clickable {navigate(Page.Protection)}.padding(vertical=4.dp),
                    verticalAlignment=Alignment.CenterVertically){
                    Icon(Icons.AutoMirrored.Outlined.AltRoute,null,Modifier.size(18.dp),tint=c.primary)
                    Text(traffic.summary,Modifier.weight(1f).padding(start=8.dp),fontSize=14.sp,color=c.primary)
                    Text(tr("Маршруты"),fontSize=13.sp,color=c.secondaryText)
                    Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight,null,Modifier.size(18.dp),tint=c.secondaryText)
                }
            }
        }
        item { LocationRow(status,active) }
        item {
            Row(Modifier.padding(top = 7.dp),verticalAlignment = Alignment.CenterVertically) {
                Text(tr("Профили"),fontWeight = FontWeight.Bold,fontSize = 17.sp,modifier = Modifier.weight(1f))
                if (pinging) CircularProgressIndicator(Modifier.size(18.dp),strokeWidth = 2.dp)
                IconButton(refresh,enabled = !busy && profiles.isNotEmpty()) {
                    Icon(Icons.Outlined.Refresh,tr("Обновить подписки"),Modifier.size(20.dp))
                }
                Box {
                    IconButton({menu=true}) { Icon(Icons.Outlined.MoreHoriz,tr("Ещё")) }
                    DropdownMenu(menu,{menu=false}) {
                        DropdownMenuItem({Text(tr("Пинг через VPN"))},{menu=false;ping()}, enabled = selected != null && !busy)
                        DropdownMenuItem({Text(tr("Управление подписками"))},{menu=false;navigate(Page.Subscriptions)})
                        DropdownMenuItem({Text(tr("Маршрутизация"))},{menu=false;navigate(Page.Protection)})
                        DropdownMenuItem({Text(tr("Журнал"))},{menu=false;navigate(Page.Logs)})
                    }
                }
            }
        }
        if (profiles.isEmpty()) item {
            LinkRow(Icons.Outlined.Add,tr("Добавить подписку"),tr("Ссылка, QR-код или изображение")) { navigate(Page.Subscriptions) }
        }
        var offset = 0
        profiles.forEachIndexed { i,profile ->
            val first = offset
            offset += profile.servers.size
            val hidden = collapsed[i] == true
            item {
                Row(Modifier.fillMaxWidth().clickable { collapsed[i] = !hidden }.padding(vertical = 9.dp),
                    verticalAlignment = Alignment.CenterVertically,horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Icon(Icons.Outlined.Layers,null,Modifier.size(19.dp),tint = c.primary)
                    Column(Modifier.weight(1f)) {
                        val source = if (profile.url.startsWith("https://")) android.net.Uri.parse(profile.url).host else null
                        Text(source ?: tr("Личный профиль {0}", i+1),fontWeight = FontWeight.SemiBold,fontSize = 15.sp,maxLines = 1,overflow = TextOverflow.Ellipsis)
                        Text(profile.usage?.label() ?: tr("Серверов — {0}", profile.servers.size),fontSize = 12.sp,lineHeight = 18.sp,color = c.secondaryText)
                    }
                    Icon(if (hidden) Icons.Outlined.ExpandMore else Icons.Outlined.ExpandLess,tr("Свернуть или развернуть"),Modifier.size(19.dp))
                }
            }
            if (!hidden) {
                if (profile.servers.isEmpty()) item {
                    TextButton({navigate(Page.Subscriptions)}) { Text(tr("Проверить подписку")) }
                }
                items(profile.servers.size) { j ->
                    ServerEntry(profile.servers[j],index == first+j) {select(first+j)}
                }
            }
        }
    }
}
