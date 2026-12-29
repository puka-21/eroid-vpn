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
            Action(if(connected) "IP выхода VPN" else "Внешний IP", !loading) {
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

@Composable
fun RulesPanel(core: CoreConfig, save: (List<GeoRule>)->Unit) {
    val context = LocalContext.current.applicationContext
    val directory = File(context.filesDir,"rules")
    val scope = rememberCoroutineScope()
    val c = LocalThemeColors.current
    var site by rememberSaveable { mutableStateOf("") }
    var answer by remember(core,site) { mutableStateOf("") }
    var editor by rememberSaveable { mutableStateOf(false) }
    var draft by rememberSaveable(core.rules) { mutableStateOf(core.rules.joinToString("\n"){it.line()}) }
    var message by remember { mutableStateOf("") }
    var saving by remember { mutableStateOf(false) }
    var checking by remember { mutableStateOf(false) }
    val applyRules by rememberUpdatedState(save)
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
        Action("Редактор пользовательских правил (${core.rules.size})") { editor=!editor }
        if(editor) {
            Text("В режиме «Всё» срабатывает первое совпадение сверху. Наборы GeoSite и GeoIP загружаются с GitHub при сохранении.",fontSize=13.sp)
            Text("vpn geosite:youtube\ndirect geoip:in\nblock domain:example.org\nvpn ip:203.0.113.0/24",fontSize=13.sp,color=c.secondaryText)
            OutlinedTextField(draft,{ draft=it;message="" },Modifier.fillMaxWidth(),enabled=!saving,minLines=4,maxLines=12,
                placeholder={Text("По одному правилу на строку")})
            Action(if(saving)"Загрузка…" else "Сохранить и обновить наборы",!saving && !checking) {
                saving=true
                scope.launch {
                    try {
                        val rules=withContext(Dispatchers.IO){ GeoRules.prepare(draft,directory) }
                        applyRules(rules)
                        message="Сохранено. Для активного туннеля потребуется переподключение."
                    } catch (e:CancellationException) {throw e}
                    catch(e:IllegalArgumentException){ message=e.message ?: "Проверьте правила" }
                    catch(_:Exception){message="Наборы недоступны. Проверьте сеть и имя набора."}
                    finally {saving=false}
                }
            }
            if(message.isNotEmpty()) Text(message,fontSize=14.sp)
        }
    }
}

@Composable
fun SmartSettings(settings:AppSettings,save:(AppSettings)->Unit,busy:Boolean) {
    val context=LocalContext.current
    val c=LocalThemeColors.current
    val waiting by EroidVpnService.waiting.collectAsState()
    val status by EroidVpnService.status.collectAsState()
    var picker by remember{mutableStateOf(false)}
    var note by remember{mutableStateOf("")}
    val notify=rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()){granted->
        if(granted) save(settings.copy(reminders=true)) else note="Уведомления отключены в Android"
    }
    Panel {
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
    Panel {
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
