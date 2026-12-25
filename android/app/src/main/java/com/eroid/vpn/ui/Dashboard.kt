package com.eroid.vpn.ui

import androidx.compose.foundation.*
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
import com.eroid.vpn.R
import com.eroid.vpn.model.*
import com.eroid.vpn.ui.theme.LocalThemeColors

enum class Page { Home, Servers, Subscriptions, Settings, Protection, Traffic, Logs }

@Composable
fun Shell(page: Page, navigate: (Page) -> Unit, content: @Composable () -> Unit) {
    val c = LocalThemeColors.current
    Column(Modifier.fillMaxSize().background(c.background).safeDrawingPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 9.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (page != Page.Home) HeaderIcon(Icons.AutoMirrored.Filled.ArrowBack, "На главную") { navigate(Page.Home) }
            Image(painterResource(R.drawable.brand), null, Modifier.size(36.dp)
                .background(Color(0xFF06090D), CircleShape).padding(6.dp))
            Text("EROID VPN", fontWeight = FontWeight.Black, fontSize = 19.sp, color = c.primaryText,
                modifier = Modifier.weight(1f).clickable { navigate(Page.Home) }, maxLines = 1, overflow = TextOverflow.Ellipsis)
            HeaderIcon(Icons.Outlined.Link, "Подписки", page == Page.Subscriptions) { navigate(Page.Subscriptions) }
            HeaderIcon(Icons.Outlined.Tune, "Настройки", true) { navigate(Page.Settings) }
        }
        HorizontalDivider(color = c.border.copy(.65f))
        Box(Modifier.fillMaxSize().drawBehind {
            val step = 52.dp.toPx()
            drawRect(Brush.radialGradient(listOf(Color(0x157D66FF), Color.Transparent),
                Offset(0f, size.height * .32f), size.width * .85f))
            drawRect(Brush.radialGradient(listOf(c.primary.copy(.075f), Color.Transparent),
                Offset(size.width, size.height), size.width))
            val grid = Color.White.copy(.027f)
            var x = size.width / 2 % step
            while (x < size.width) { drawLine(grid, Offset(x,0f),Offset(x,size.height)); x += step }
            var y = step
            while (y < size.height) { drawLine(grid, Offset(0f,y),Offset(size.width,y)); y += step }
        }, contentAlignment = Alignment.TopCenter) {
            Box(Modifier.widthIn(max = 720.dp).fillMaxSize().padding(horizontal = 16.dp)) { content() }
        }
    }
}

@Composable
private fun HeaderIcon(image: ImageVector, label: String, active: Boolean = false, click: () -> Unit) {
    val c = LocalThemeColors.current
    IconButton(click, Modifier.size(44.dp).clip(RoundedCornerShape(10.dp)).background(c.surface)
        .border(1.dp, if (active) c.primary.copy(.3f) else c.border, RoundedCornerShape(10.dp))) {
        Icon(image, label, tint = if (active) c.primary else c.primaryText)
    }
}

@Composable
fun Panel(content: @Composable ColumnScope.() -> Unit) {
    val c = LocalThemeColors.current
    Surface(Modifier.fillMaxWidth(), shape = RoundedCornerShape(16.dp),
        color = c.surface.copy(.85f), border = BorderStroke(1.dp, c.border)) {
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

@Composable
private fun RowScope.Metric(image: ImageVector, accent: Color, label: String, value: String, click: (() -> Unit)? = null) {
    val c = LocalThemeColors.current
    val shape = RoundedCornerShape(10.dp)
    Row(Modifier.weight(1f).fillMaxHeight().heightIn(min = 68.dp).clip(shape).background(c.surface.copy(.82f))
        .border(1.dp,c.border,shape).then(if (click != null) Modifier.clickable(onClick = click) else Modifier)
        .padding(horizontal = 9.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        val smallShape = RoundedCornerShape(8.dp)
        Icon(image, null, Modifier.size(32.dp).background(accent.copy(.1f),smallShape)
            .border(1.dp,accent.copy(.32f),smallShape).padding(7.dp), tint = accent)
        Column(Modifier.weight(1f)) {
            Text(label, fontSize = 10.sp, color = c.textMuted, lineHeight = 15.sp)
            Text(value, color = c.primaryText, fontSize = 13.sp, lineHeight = 19.sp, fontWeight = FontWeight.Bold,
                maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
}

val Node.protocol: String get() = when (type) {
    NodeType.VLESS -> if (vless?.security.equals("reality", true)) "VLESS Reality" else "VLESS"
    NodeType.WIREGUARD -> "WireGuard"
    NodeType.SHADOWSOCKS -> "Shadowsocks"
    NodeType.TROJAN -> "Trojan"
    NodeType.UNKNOWN -> "—"
}

@Composable
fun Dashboard(status: VpnStatus, active: Node?, selected: Node?, count: Int, pinging: Boolean,
    traffic: Traffic, activeTraffic: Traffic?,
    navigate: (Page) -> Unit, ping: () -> Unit, toggle: () -> Unit) {
    val c = LocalThemeColors.current
    val online = status == VpnStatus.CONNECTED
    val connecting = status == VpnStatus.CONNECTING
    val stopping = status == VpnStatus.DISCONNECTING
    val label = when (status) {
        VpnStatus.CONNECTED -> "Подключено"
        VpnStatus.CONNECTING -> "Подключение"
        VpnStatus.DISCONNECTING -> "Отключение"
        VpnStatus.DISCONNECTED -> "Отключено"
        VpnStatus.ERROR -> "Ошибка"
    }
    val tint = when {
        online -> c.pingGood
        stopping || connecting -> c.pingMedium
        status == VpnStatus.ERROR -> c.pingBad
        else -> c.textMuted
    }
    val server = active ?: selected
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(vertical = 20.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(9.dp), modifier = Modifier.height(IntrinsicSize.Min)) {
            Metric(Icons.Outlined.Dns, Color(0xFF4CAEFF), "СЕРВЕРЫ", count.toString()) { navigate(Page.Servers) }
            Metric(if (online) Icons.Outlined.Check else Icons.Outlined.PowerSettingsNew, tint, "СТАТУС", label)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(9.dp), modifier = Modifier.height(IntrinsicSize.Min)) {
            Metric(Icons.Outlined.Lock, c.pingMedium, "ПРОТОКОЛ", server?.protocol ?: "—")
            Metric(Icons.Outlined.MonitorHeart, c.primary, "ЗАДЕРЖКА",
                if (pinging) "Замер…" else (if (server?.address == selected?.address) selected else server)?.pingMs?.let { "$it мс" } ?: "—",
                if (count > 0) ping else null)
        }
        Spacer(Modifier.height(1.dp))
        Panel {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("Подключение", Modifier.weight(1f), fontSize = 19.sp, fontWeight = FontWeight.Bold)
                Icon(Icons.Outlined.Android, null, tint = c.textMuted, modifier = Modifier.size(18.dp))
                Text("Android", color = c.secondaryText, fontSize = 13.sp)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Surface(Modifier.weight(1f), shape = RoundedCornerShape(9.dp), color = c.primary.copy(.08f),
                    border = BorderStroke(1.dp,c.primary.copy(.36f))) {
                    Row(Modifier.height(49.dp), verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.width(3.dp).height(40.dp).background(c.primary))
                        Text("VPN (TUN)", Modifier.weight(1f).padding(start = 10.dp), fontSize = 14.sp,
                            color = c.primary, fontWeight = FontWeight.Bold)
                        Icon(Icons.Outlined.Shield,null,Modifier.size(32.dp).padding(end = 5.dp),tint = c.primary.copy(.36f))
                    }
                }
                Surface({ navigate(Page.Logs) },Modifier.weight(1f), shape = RoundedCornerShape(9.dp),
                    color = c.surfaceElevated,border = BorderStroke(1.dp,c.border)) {
                    Row(Modifier.height(49.dp).padding(horizontal = 10.dp),verticalAlignment = Alignment.CenterVertically) {
                        Text("Журнал",Modifier.weight(1f),fontSize = 14.sp,fontWeight = FontWeight.Bold,color = c.secondaryText)
                        Icon(Icons.AutoMirrored.Outlined.ReceiptLong,null,Modifier.size(26.dp),tint = c.textMuted.copy(.6f))
                    }
                }
            }
            if (server != null) {
                LinkRow(Icons.Outlined.Language, server.name, "Выбрать сервер") { navigate(Page.Servers) }
            } else {
                LinkRow(Icons.Outlined.Link, "Добавить подписку", "Загрузить серверы по ссылке") { navigate(Page.Subscriptions) }
            }
            if (server != null || stopping || connecting || online) {
                val action = if (online || connecting) c.pingBad else c.primary
                Surface(onClick = toggle, enabled = !stopping, modifier = Modifier.fillMaxWidth(), shape = RoundedCornerShape(10.dp),
                    color = action.copy(.12f), border = BorderStroke(1.dp,action.copy(.58f))) {
                    Row(Modifier.heightIn(min = 52.dp),verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(9.dp,Alignment.CenterHorizontally)) {
                        if (connecting || stopping) CircularProgressIndicator(Modifier.size(20.dp),color = action,strokeWidth = 2.dp)
                        else Icon(Icons.Outlined.PowerSettingsNew,null,tint = action)
                        Text(when { stopping -> "Отключение…"; connecting -> "Отменить"; online -> "Отключить"; else -> "Подключить" },
                            color = action,fontSize = 16.sp,fontWeight = FontWeight.Bold)
                    }
                }
            }
            if (status == VpnStatus.ERROR) {
                Text("Не удалось подключиться. Подробности в журнале.",color = c.pingBad,fontSize = 13.sp)
            }
        }
        Spacer(Modifier.height(1.dp))
        val detail = when {
            activeTraffic != null && activeTraffic != traffic -> "Сейчас — ${activeTraffic.summary}. Для смены переподключитесь."
            traffic.empty -> "Список пуст · Нажмите для выбора"
            else -> traffic.summary
        }
        LinkRow(Icons.AutoMirrored.Outlined.AltRoute, "Что идёт через VPN", detail) { navigate(Page.Traffic) }
        LinkRow(Icons.Outlined.VerifiedUser, "Маршрутизация и защита", "Исключения и параметры ядра") { navigate(Page.Protection) }
    }
}
