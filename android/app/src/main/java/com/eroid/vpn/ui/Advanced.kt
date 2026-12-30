package com.eroid.vpn.ui
import com.eroid.vpn.tr

import android.content.Intent
import android.net.ConnectivityManager
import android.net.VpnService
import kotlinx.coroutines.launch
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import com.eroid.vpn.MainActivity
import com.eroid.vpn.core.*
import com.eroid.vpn.model.*
import com.eroid.vpn.service.EroidVpnService
import com.eroid.vpn.ui.theme.LocalThemeColors

private val countries = mapOf(
    "IN" to "india|индия|mumbai|delhi|bangalore|мумбаи|дели",
    "DE" to "germany|германия|berlin|frankfurt",
    "NL" to "netherlands|нидерланды|амстердам|amsterdam|holland",
    "FI" to "finland|финляндия|helsinki",
    "RU" to "russia|россия|москва|moscow",
    "US" to "united states|сша|usa|new york",
    "GB" to "united kingdom|великобритания|london|england|uk",
    "JP" to "japan|япония|tokyo",
    "FR" to "france|франция|paris",
    "IT" to "italy|италия",
    "PL" to "poland|польша|warsaw",
    "SE" to "sweden|швеция|stockholm",
    "CH" to "switzerland|швейцария|zurich",
    "TR" to "turkey|türkiye|турция|istanbul",
    "AT" to "austria|австрия|vienna",
    "ES" to "spain|испания|madrid",
    "BE" to "belgium|бельгия",
    "DK" to "denmark|дания",
    "UA" to "ukraine|украина",
    "NO" to "norway|норвегия",
    "EE" to "estonia|эстония",
    "LV" to "latvia|латвия",
    "LT" to "lithuania|литва",
    "IE" to "ireland|ирландия",
    "RO" to "romania|румыния",
    "BG" to "bulgaria|болгария",
    "HU" to "hungary|венгрия",
    "AM" to "armenia|армения",
    "LU" to "luxembourg|люксембург",
    "ID" to "indonesia|индонезия"
)
internal fun country(name:String):String {
    val lower=name.lowercase()
    return countries.entries.firstOrNull { (_,names) -> names.split('|').any {
        lower.startsWith(it) && lower.getOrNull(it.length)?.isLetter() != true
    } }?.key.orEmpty()
}
internal fun flag(code:String):String {
    if(code.length!=2 || !code.all { it in 'A'..'Z' }) return ""
    return (if(code=="UK") "GB" else code).map { String(Character.toChars(0x1f1e6+it.code-65)) }.joinToString("")
}
@Composable
internal fun RateChart(speed:Pair<Long,Long>?) {
    val c = LocalThemeColors.current
    val current by rememberUpdatedState(speed)
    val points=remember { mutableStateListOf<Pair<Long,Long>>() }
    LaunchedEffect(Unit){
        while(true){
            current?.let { points.add(it) }
            if(points.size>60) points.removeAt(0)
            kotlinx.coroutines.delay(1000)
        }
    }
    Canvas(Modifier.fillMaxWidth().padding(vertical=10.dp).height(42.dp)){
        val max=points.maxOfOrNull { maxOf(it.first,it.second) }?.coerceAtLeast(1L) ?: 1L
        drawLine(c.border,Offset(0f,size.height),Offset(size.width,size.height),1.dp.toPx())
        for(down in listOf(true,false)){
            fun pos(i:Int):Offset {
                val value=if(down)points[i].first else points[i].second
                return Offset(size.width*(1-(points.lastIndex-i)/59f),size.height*(1f-value.toFloat()/max))
            }
            for(i in 1 until points.size) drawLine(if(down)c.primary else Color(0xFF71A9FF),pos(i-1),pos(i),1.8.dp.toPx())
        }
    }
}
@Composable
internal fun ServerChoice(nodes:List<Node>,id:String?,default:String,save:(String?)->Unit){
    val keys=remember(nodes){nodes.map { it.key() }}
    val names=remember(nodes,default){listOf(default)+nodes.mapIndexed { i,n -> "${i+1} · ${n.name}" }}
    val label=if(id==null)default else names.getOrNull(keys.indexOf(id).takeIf{it>=0}?.plus(1) ?: -1) ?: tr("Сервер удалён — выберите другой")
    Choice(label,names) { save(keys.getOrNull(it-1)) }
}
@Composable
internal fun SpeedControls(current:Int,count:Int,busy:Boolean){
    val context=LocalContext.current
    val progress by EroidVpnService.measuring.collectAsState()
    val status by EroidVpnService.status.collectAsState()
    val idle=status==VpnStatus.DISCONNECTED||status==VpnStatus.ERROR
    var confirm by remember { mutableStateOf(false) }
    fun test(i:Int){
        confirm=false
        val intent=Intent(context,EroidVpnService::class.java).setAction(EroidVpnService.ACTION_TEST).putExtra("index",i)
        runCatching { ContextCompat.startForegroundService(context,intent) }.onFailure {
            android.widget.Toast.makeText(context,tr("Не удалось начать проверку"),android.widget.Toast.LENGTH_SHORT).show()
        }
    }
    if (progress!=null) {
        Row(verticalAlignment=Alignment.CenterVertically){
            Text(progress.orEmpty(),Modifier.weight(1f))
            Action(tr("Остановить")) { context.startService(Intent(context,EroidVpnService::class.java).setAction(EroidVpnService.ACTION_STOP)) }
        }
    } else Action(tr("Скорость через VPN"),!busy) { confirm=true }
    if(confirm) AlertDialog(onDismissRequest={confirm=false},title={Text(tr("Проверка скорости"))},
        text={Text(if(idle) tr("Через каждый сервер загрузится 4 МиБ с Cloudflare или GitHub. Для всех серверов — {0} МиБ. Используется трафик устройства и сервера.", count*4)
        else tr("Чтобы проверить серверы по очереди, сначала отключите VPN."))},
        confirmButton={ if(idle) Column { TextButton({test(current)}){Text(tr("Выбранный сервер"))}; if(count>1)TextButton({test(-1)}){Text(tr("Все серверы"))} } },
        dismissButton={TextButton({confirm=false}){Text(tr("Закрыть"))}})
}
@Composable
internal fun AdvancedSettings(s:AppSettings,save:(AppSettings)->Unit,section:Int){
    val c=LocalThemeColors.current
    val host=LocalContext.current as MainActivity
    val nodes=remember(s.subscriptions){s.subscriptions.flatMap{ it.servers }}
    if(section==0) Panel {
        Text(tr("Цвет акцента"),fontWeight=FontWeight.Bold)
        Row(verticalAlignment=Alignment.CenterVertically,horizontalArrangement=Arrangement.spacedBy(8.dp)){
            for(value in listOf(0xFFB2FF66L,0xFF45DFFCL,0xFFFFAC63L,0xFFC799FFL,0xFFFF7299L,0xFFFFFFFFL)){
                Box(Modifier.size(32.dp).clip(CircleShape).background(Color(value)).clickable { save(s.copy(accent=value)) },
                    contentAlignment=Alignment.Center){ if(s.accent==value) Text("✓",color=Color.Black) }
            }
        }
        TextButton({save(s.copy(accent=0L))}) {Text(tr("Использовать цвет темы"))}
    }
    if(section==1) Panel{
        Text(tr("Соединение"),fontWeight=FontWeight.Bold)
        Toggle(tr("Экономия батареи"),s.core.batterySaver){save(s.copy(core=s.core.copy(batterySaver=it)))}
        Text(tr("Счётчики обновляются раз в 5 с, проверка запуска приложений — раз в 3,5 с. Восстановление связи может занять больше времени."),fontSize=13.sp,color=c.secondaryText)
        val notifications=remember { mutableStateOf(androidx.core.app.NotificationManagerCompat.from(host).areNotificationsEnabled()) }
        val ask=androidx.activity.compose.rememberLauncherForActivityResult(androidx.activity.result.contract.ActivityResultContracts.RequestPermission()){notifications.value=it}
        Text(if(host.lockEnabled)tr("Смена сервера из уведомления недоступна при блокировке приложения.") else tr("Кнопки «Назад» и «Вперёд» меняют сервер текущего сеанса. Разверните уведомление, если серверов несколько."),fontSize=13.sp,color=c.secondaryText)
        if(!notifications.value && !host.lockEnabled)Action(tr("Разрешить уведомления")){
            if(android.os.Build.VERSION.SDK_INT>=33)ask.launch(android.Manifest.permission.POST_NOTIFICATIONS)
            else host.startActivity(Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS,android.net.Uri.parse("package:${host.packageName}")))
        }
        Toggle(tr("Автопереподключение"),s.core.reconnect){save(s.copy(core=s.core.copy(reconnect=it)))}
        Text(tr("Резервный сервер"),fontSize=14.sp)
        ServerChoice(nodes,s.core.fallback,tr("Не использовать")){save(s.copy(core=s.core.copy(fallback=it)))}
        Text(tr("Обе функции используют проверку через Cloudflare (при сбое — GitHub) каждые {0} с. Две ошибки подряд запускают восстановление. Изменения применятся при следующем подключении.", if(s.core.batterySaver)120 else 30),fontSize=13.sp,color=c.secondaryText)
        var report by remember { mutableStateOf("") }
        val scope=rememberCoroutineScope()
        var checking by remember{mutableStateOf(false)}
        Text(tr("При подключении проверяем TCP и UDP по ответу DNS 1.1.1.1 на example.com, TLS — по HTTPS через VPN."),fontSize=13.sp,color=c.secondaryText)
        Action(if(checking)tr("Проверка…") else tr("Диагностика подключения"),!checking){
            val node=nodes.getOrNull(s.selectedNodeIndex)
            val cm=host.getSystemService(ConnectivityManager::class.java)
            val profilesOk=node!=null && runCatching{ ConfigGenerator().generateJson(node,s.core,java.io.File(host.filesDir,"rules"),nodes,if(s.core.localProxy)ProxySession(2080) else null) }.isSuccess
            report=listOf(
                if(cm.activeNetwork==null)tr("Нет активной сети") else tr("Сеть доступна"),
                if(s.core.localProxy)tr("Прокси на этом устройстве") else if(runCatching { VpnService.prepare(host)==null }.getOrDefault(false)) tr("VPN разрешён") else tr("Подтвердите системный запрос VPN"),
                if(profilesOk)tr("Профиль и правила проверены") else tr("Проверьте сервер, DNS и назначения приложений"),
                if(EroidVpnService.status.value==VpnStatus.CONNECTED)tr("Служба активна") else tr("Туннель не активен")
            ).joinToString("\n")
            checking=true
            scope.launch {
                try{
                    val data=kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO){ EroidVpnService.diagnostics() }
                    report+="\n"+data
                }finally{checking=false}
            }
        }
        if(report.isNotEmpty()) Text(report,fontSize=14.sp)
    }
    if(section==2) Panel {
        Text(tr("Доступ к приложению"),fontWeight=FontWeight.Bold)
        Toggle(tr("Системный PIN или биометрия"),host.lockEnabled){host.changeLock(it)}
        Text(tr("Повторная проверка при запуске и возврате из фона. VPN продолжает работать."),fontSize=13.sp,color=c.secondaryText)
    }
    if(section==0) Panel {
        Text(tr("Обновления · ")+com.eroid.vpn.BuildConfig.VERSION_NAME,fontWeight=FontWeight.Bold)
        Toggle(tr("Загружать из GitHub при запуске"),s.checkUpdates){save(s.copy(checkUpdates=it)); if(it)host.updateClient.check()}
        Text(host.updateClient.message,fontSize=13.sp,color=c.secondaryText)
        if(host.updateClient.ready) Action(tr("Установить обновление")){host.updateClient.install()}
        else Action(tr("Проверить обновления"),!host.updateClient.busy){host.updateClient.check()}
    }
}
