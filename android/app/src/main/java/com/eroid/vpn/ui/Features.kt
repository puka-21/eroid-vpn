package com.eroid.vpn.ui

import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ArrowUpward
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.eroid.vpn.MainActivity
import com.eroid.vpn.core.*
import com.eroid.vpn.model.*
import com.eroid.vpn.service.EroidVpnService
import com.eroid.vpn.ui.theme.LocalThemeColors
import java.io.File
import kotlinx.coroutines.*

@Composable
fun LocationRow(status:VpnStatus, active:Node?) {
    val connected = status==VpnStatus.CONNECTED
    if (!connected && status!=VpnStatus.DISCONNECTED && status!=VpnStatus.ERROR) return
    key(status,active) {
        var label by remember { mutableStateOf("") }
        var loading by remember { mutableStateOf(false) }
        val scope = rememberCoroutineScope()
        Row(Modifier.fillMaxWidth().padding(vertical=4.dp),horizontalArrangement=Arrangement.spacedBy(10.dp),verticalAlignment=Alignment.CenterVertically) {
            Action(if(connected) "IP выхода" else "Внешний IP", !loading) {
                loading=true
                scope.launch {
                    label=withContext(Dispatchers.IO){ EroidVpnService.ip(connected) } ?: "IP недоступен"
                    loading=false
                }
            }
            Text(if(loading) "Проверка…" else label.ifEmpty { "ipinfo.io · примерный город" },
                color=LocalThemeColors.current.secondaryText, fontSize=13.sp)
        }
    }
}

private val actions = listOf("block","vpn","direct")
private val captions = listOf("Блокировать","Через VPN","Напрямую")

internal fun groupLines(core:CoreConfig, order:List<String>, groups:Map<String,String>, reordered:Boolean):String {
    val result=order.flatMap { action ->
        groups[action].orEmpty().lines().map(String::trim).filter(String::isNotEmpty).mapIndexed { i,input ->
            val s=input.lowercase()
            val target=when {
                listOf("geosite:","geoip:","domain:","ip:").any{s.startsWith(it)} -> s
                '/' in s && "://" !in s && s.substringBefore('/').matches(Regex("[0-9a-f:.]+")) -> "ip:$s"
                s.matches(Regex("[0-9]+(\\.[0-9]+){3}")) -> "ip:$s/32"
                ':' in s && s.matches(Regex("[0-9a-f:.]+")) -> "ip:$s/128"
                else -> "domain:" + requireNotNull(normalizeSite(input)) {captions[actions.indexOf(action)]+" · проверьте строку "+(i+1)}
            }
            "$action $target"
        }
    }.distinct()
    val old=core.rules.map{it.line()}
    return (if(reordered)result else result.sortedBy{ old.indexOf(it).takeIf{idx->idx>=0} ?: Int.MAX_VALUE }).joinToString("\n")
}

@Composable
fun RulesPanel(core: CoreConfig, save: (List<GeoRule>)->Unit) {
    val context = LocalContext.current.applicationContext
    val directory = File(context.filesDir,"rules")
    val scope = rememberCoroutineScope()
    val c = LocalThemeColors.current
    var site by rememberSaveable { mutableStateOf("") }
    var answer by remember(core,site) { mutableStateOf("") }
    var message by remember { mutableStateOf("") }
    var saving by remember { mutableStateOf(false) }
    var checking by remember { mutableStateOf(false) }
    val applyRules by rememberUpdatedState(save)
    val initial=remember(core.rules,core.customBypassDomains) {
        actions.associateWith { action ->
            val list=core.rules.filter{it.action==action}.map{if(it.kind=="domain")it.key else it.kind+":"+it.key}
            (list+if(action=="direct")core.customBypassDomains else emptyList()).joinToString("\n")
        }
    }
    val original=remember(core.rules){(core.rules.map{it.action}+actions).distinct()}
    var groups by remember(initial){mutableStateOf(initial)}
    var order by remember(original){mutableStateOf(original)}
    var reordered by remember(original,initial){mutableStateOf(core.rules.isEmpty())}
    var expanded by rememberSaveable{mutableStateOf("")}
    if(core.traffic.mode==TrafficMode.ALL) {
        Row(verticalAlignment=Alignment.CenterVertically) {
            Text("Правила",fontWeight=FontWeight.Bold,fontSize=17.sp,modifier=Modifier.weight(1f))
            Text("Первое совпадение",fontSize=12.sp,color=c.textMuted)
        }
        order.forEachIndexed { index,action ->
            key(action) {
                val n=actions.indexOf(action)
                val color=listOf(c.pingBad,c.primary,androidx.compose.ui.graphics.Color(0xff63baff))[n]
                val open=expanded==action
                val value=groups.getValue(action)
                val count=value.lines().count{it.isNotBlank()}
                val example=listOf("ads.example.org","geosite:youtube","geoip:in")[n]
                Surface(Modifier.fillMaxWidth(),color=c.surface,shape=androidx.compose.foundation.shape.RoundedCornerShape(15.dp),
                    border=androidx.compose.foundation.BorderStroke(1.dp,if(open)color else c.border)){
                    Column(Modifier.padding(12.dp),verticalArrangement=Arrangement.spacedBy(6.dp)) {
                        Row(verticalAlignment=Alignment.CenterVertically,horizontalArrangement=Arrangement.spacedBy(6.dp)){
                            Surface(onClick={expanded=if(open)"" else action},color=color.copy(.09f),
                                modifier=Modifier.weight(1f),shape=androidx.compose.foundation.shape.RoundedCornerShape(10.dp)) {
                                Row(Modifier.padding(horizontal=12.dp,vertical=11.dp),verticalAlignment=Alignment.CenterVertically) {
                                    Text(if(open)"−" else "+",fontWeight=FontWeight.Bold,fontSize=19.sp,color=color)
                                    Text(captions[n],color=color,fontWeight=FontWeight.SemiBold,modifier=Modifier.weight(1f).padding(start=10.dp))
                                    Text(count.toString(),color=color,fontWeight=FontWeight.Bold)
                                }
                            }
                            IconButton(enabled=index>0&&!saving,onClick={
                                order=order.toMutableList().apply{add(index-1,removeAt(index))}
                                reordered=true
                                message=""
                            }){Icon(Icons.Outlined.ArrowUpward,"Повысить приоритет группы")}
                        }
                        if(open){
                            OutlinedTextField(value,{groups=groups+(action to it);message=""},Modifier.fillMaxWidth(),enabled=!saving,
                                minLines=2,maxLines=8,placeholder={Text(example)})
                            Text("Домен, IP, подсеть, geosite:имя или geoip:код. По одному на строку.",fontSize=13.sp,color=c.secondaryText)
                        }else if(count>0) Text(value.lines().filter{it.isNotBlank()}.take(3).joinToString("   ·   "),
                            color=c.secondaryText,fontSize=13.sp,maxLines=1,overflow=androidx.compose.ui.text.style.TextOverflow.Ellipsis)
                    }
                }
            }
        }
        if(!reordered) Text("Сохранён прежний порядок. Новые записи идут в конец. Стрелка задаёт порядок по группам.",fontSize=13.sp,color=c.secondaryText)
        Text("При сохранении наборы обновляются с GitHub. Остальные адреса идут через VPN.",fontSize=13.sp,color=c.secondaryText)
        Row(horizontalArrangement=Arrangement.spacedBy(8.dp)){
            Action(if(saving)"Загрузка…" else "Сохранить правила",!saving && !checking) {
                saving=true
                scope.launch {
                    try {
                        val rules=withContext(Dispatchers.IO){GeoRules.prepare(groupLines(core,order,groups,reordered),directory)}
                        applyRules(rules)
                        message="Сохранено. Для активного туннеля потребуется переподключение."
                        expanded=""
                    } catch (e:CancellationException) {throw e}
                    catch(e:IllegalArgumentException){ message=e.message ?: "Проверьте правила" }
                    catch(_:Exception){message="Наборы недоступны. Проверьте сеть и имя набора."}
                    finally {saving=false}
                }
            }
            Action("Отменить",!saving){groups=initial;order=original;reordered=core.rules.isEmpty();message="";expanded=""}
        }
        if(message.isNotEmpty()) Text(message,fontSize=14.sp)
    }else Text("Для правил доменов и IP выберите «Весь трафик».",color=c.secondaryText)
    Panel {
        Text("Проверка маршрута",fontWeight=FontWeight.Bold)
        OutlinedTextField(site,{site=it},Modifier.fillMaxWidth(),enabled=!checking,singleLine=true,placeholder={Text("example.org")})
        Text("Оценка по сохранённым правилам. Для IP используется системный DNS.",fontSize=13.sp,color=c.secondaryText)
        Action(if(checking)"Проверка…" else "Проверить", !checking && !saving) {
            checking=true
            scope.launch {
                val name=normalizeSite(site)
                answer=if(name==null) "Введите адрес сайта" else withContext(Dispatchers.IO) {
                    runCatching { GeoRules.preview(core,name,directory) }.getOrElse { "Не удалось получить IP или прочитать правила" }
                }
                checking=false
            }
        }
        if(answer.isNotEmpty()) Text(answer,color=c.primary,fontSize=14.sp)
    }
}

@Composable
fun SmartSettings(settings:AppSettings,save:(AppSettings)->Unit,busy:Boolean,section:Int) {
    val context=LocalContext.current
    val c=LocalThemeColors.current
    val waiting by EroidVpnService.waiting.collectAsState()
    val status by EroidVpnService.status.collectAsState()
    var picker by remember{mutableStateOf(false)}
    var note by remember{mutableStateOf("")}
    val notify=rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()){granted->
        if(granted) save(settings.copy(reminders=true)) else note="Уведомления отключены в Android"
    }
    if(section==1) Panel {
        Text("Автоподключение",fontWeight=FontWeight.Bold)
        Text("В режиме ожидания VPN включится при открытии выбранного приложения. Первые запросы могут пройти до подключения. После отключения запустите ожидание заново.",fontSize=13.sp,color=c.secondaryText)
        Action("Выбрать приложения (${settings.triggers.size})",!waiting) { picker=true }
        if(settings.triggers.isNotEmpty()) {
            Text("Нужен доступ к статистике использования. События запуска проверяются только во время ожидания и не сохраняются.",fontSize=13.sp)
            Action("Доступ к статистике Android",!waiting) {
                runCatching { context.startActivity(Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS)) }
                    .onFailure {note="Откройте особые разрешения в настройках Android"}
            }
            Action(if(waiting)"Остановить ожидание" else "Ждать запуска",
                waiting || !busy && status in listOf(VpnStatus.DISCONNECTED,VpnStatus.ERROR)) {
                (context as? MainActivity)?.watchApps(settings)
            }
        }
        Toggle("Напоминать о сроке подписки",settings.reminders) {
            if(it && Build.VERSION.SDK_INT>=33) notify.launch(android.Manifest.permission.POST_NOTIFICATIONS)
            else save(settings.copy(reminders=it))
        }
        Text("За 7, 3 и 1 день и по истечении срока, если провайдер сообщил дату.",fontSize=13.sp,color=c.secondaryText)
        if(note.isNotEmpty())Text(note)
    }
    if(picker) {
        var query by remember{mutableStateOf("")}
        var apps by remember{mutableStateOf(emptyList<AppItem>())}
        LaunchedEffect(Unit){ apps=withContext(Dispatchers.IO){launchableApps(context)} }
        AlertDialog(onDismissRequest={picker=false},confirmButton={TextButton({picker=false}){Text("Готово")}},
            title={Text("Приложения")},text={
                Column {
                    OutlinedTextField(query,{query=it},singleLine=true,placeholder={Text("Поиск")})
                    val missing=settings.triggers.filter { id -> apps.none{it.id==id} }.map{AppItem(it,it)}
                    LazyColumn(Modifier.heightIn(max=360.dp)) {
                        items((missing+apps).filter{it.label.contains(query,true)||it.id.contains(query,true)},key={it.id}) { app ->
                            Toggle(app.label,app.id in settings.triggers) { checked ->
                                save(settings.copy(triggers=if(checked) settings.triggers+app.id else settings.triggers-app.id))
                            }
                        }
                    }
                }
            })
    }
    if(section==2) Panel {
        Text("Трафик ядра",fontWeight=FontWeight.Bold)
        Text("Дни по UTC, без тестов скорости",fontSize=13.sp,color=c.secondaryText)
        var totals by remember{mutableStateOf(TrafficHistory.totals(context))}
        LaunchedEffect(Unit){while(isActive){delay(3000);totals=TrafficHistory.totals(context)}}
        totals.forEachIndexed { index,(down,up) ->
            Text(listOf("Сегодня","7 дней","30 дней")[index]+"   ↓ %.2f   ↑ %.2f МиБ".format(down/1048576.0,up/1048576.0),fontSize=14.sp)
        }
        Action("Сбросить статистику"){ TrafficHistory.reset(context);totals=TrafficHistory.totals(context) }
    }
}
