package com.eroid.vpn.core
import com.eroid.vpn.tr

import com.eroid.vpn.model.*
import com.google.gson.*
import java.io.File
import java.net.InetAddress
import java.net.Inet4Address
import okhttp3.*
import java.util.concurrent.TimeUnit

data class GeoRule(val action:String,val kind:String,val key:String,val hash:String=""):java.io.Serializable {
    fun line()="$action $kind:$key"
}
object GeoRules {
    private const val limit = 8L * 1024 * 1024
    private val label = Regex("[a-z0-9_@.!-]{1,80}")
    private val domain = Regex("[a-z0-9_-]{1,63}(\\.[a-z0-9_-]{1,63})*")
    private val address = Regex("[0-9a-fA-F.:]+")
    private val http by lazy { OkHttpClient.Builder().callTimeout(30,TimeUnit.SECONDS).followRedirects(false).build() }
    private data class Entries(val suffix:List<String>,val exact:List<String>,val cidr:List<String>)
    private fun network(s:String):Pair<ByteArray,Int> {
        val ip=s.substringBefore('/')
        require(address.matches(ip) && (':' in ip || ip.count { it=='.' }==3)) {tr("Неверный IP")}
        val bytes=InetAddress.getByName(ip).address
        val bits=s.substringAfter('/',"").toIntOrNull()
        require(bits!=null && bits in 0..bytes.size*8) {tr("Неверный префикс CIDR")}
        return bytes to bits
    }
    private fun match(s:String,ip:ByteArray):Boolean {
        val (net,bits)=network(s)
        if(net.size!=ip.size) return false
        for(i in 0 until (bits+7)/8) {
            val mask=255 shl (8-(bits-i*8).coerceAtMost(8))
            if (((net[i].toInt() xor ip[i].toInt()) and mask)!=0)return false
        }
        return true
    }
    private fun parse(kind:String,text:String):Entries {
        val suffix=mutableListOf<String>()
        val exact=mutableListOf<String>()
        val networks=mutableListOf<String>()
        for (raw in text.lineSequence()){
            val s=raw.trim().lowercase()
            if(s.isEmpty()||s.startsWith("#"))continue
            if(kind.endsWith("ip")){
                network(s)
                networks.add(s)
            }else{
                val name=s.removePrefix("+.")
                require(name.length<=253 && domain.matches(name)){tr("Неподдерживаемое доменное правило")}
                if(s.startsWith("+.")||kind=="domain")suffix.add(name)else exact.add(name)
            }
        }
        require(networks.isNotEmpty()||suffix.isNotEmpty()||exact.isNotEmpty()){tr("Пустой набор")}
        return Entries(suffix,exact,networks)
    }
    fun prepare(input:String,dir:File):List<GeoRule>{
        val rules=mutableListOf<GeoRule>()
        var size=0L
        input.lines().forEachIndexed { index,original ->
            val s=original.trim().lowercase()
            if(s.isBlank()||s.startsWith("#"))return@forEachIndexed
            val action=s.substringBefore(' ')
            val body=s.substringAfter(' ',"").trim()
            val kind=body.substringBefore(':')
            val key=body.substringAfter(':',"")
            require(rules.size<32 && action in listOf("vpn","direct","block") && kind in listOf("geoip","geosite","domain","ip") && key.isNotEmpty()){tr("Проверьте строку ")+(index+1)}
            var hash=""
            if(kind.startsWith("geo")){
                require(label.matches(key)&&".." !in key){tr("Неверное имя набора")}
                val url="https://api.github.com/repos/MetaCubeX/meta-rules-dat/contents/geo/$kind/$key.list?ref=meta"
                val req=Request.Builder().url(url).header("Accept","application/vnd.github.raw+json").build()
                val bytes=http.newCall(req).execute().use{resp->
                    require(resp.code==200){tr("Не удалось загрузить {0}:{1}", kind, key)}
                    val source=requireNotNull(resp.body).source()
                    require(!source.request(limit-size+1)){tr("Суммарный лимит наборов 8 МиБ")}
                    source.readByteArray()
                }
                size+=bytes.size
                parse(kind,bytes.toString(Charsets.UTF_8))
                hash=ReleaseSignature.sha(bytes.inputStream())
                dir.mkdirs()
                val tmp=File.createTempFile("list-",".tmp",dir)
                try { tmp.writeBytes(bytes); require(tmp.renameTo(File(dir,hash))) } finally {tmp.delete()}
            }else parse(kind,key)
            rules.add(GeoRule(action,kind,key,hash))
        }
        return rules
    }
    private fun load(rule:GeoRule,dir:File?):Entries{
        if(!rule.kind.startsWith("geo"))return parse(rule.kind,rule.key)
        require(dir!=null && rule.hash.matches(Regex("[a-f0-9]{64}")))
        val file=File(dir,rule.hash)
        require(file.length() in 1..limit && file.inputStream().use(ReleaseSignature::sha)==rule.hash){tr("Пересохраните правила")}
        return parse(rule.kind,file.readText())
    }
    fun attach(root:JsonObject,core:CoreConfig,dir:File?){
        if(core.traffic.mode!=TrafficMode.ALL||core.rules.isEmpty())return
        val gson=Gson()
        val sets=JsonArray()
        val dns=root.getAsJsonObject("dns")
        val dnsRules=JsonArray()
        val oldDns=dns.getAsJsonArray("rules")
        val route=root.getAsJsonObject("route")
        val routes=JsonArray()
        var resolved=false
        if(core.enableAdBlock) dnsRules.add(oldDns[0])
        for ((i,r) in core.rules.withIndex()){
            val rows=load(r,dir)
            val tag="user-$i"
            val head=JsonArray()
            fun list(key:String,value:List<String>){if(value.isNotEmpty())head.add(JsonObject().apply{add(key,gson.toJsonTree(value))})}
            list("domain_suffix",rows.suffix);list("domain",rows.exact);list("ip_cidr",rows.cidr)
            sets.add(JsonObject().apply{addProperty("tag",tag);addProperty("type","inline");add("rules",head)})
            if(rows.cidr.isNotEmpty()&&!resolved){
                routes.add(JsonObject().apply{addProperty("action","resolve");addProperty("server","dns-remote");addProperty("strategy","ipv4_only")})
                resolved=true
            }
            routes.add(JsonObject().apply{
                addProperty("rule_set",tag)
                if(r.action=="block")addProperty("action","reject") else addProperty("outbound",if(r.action=="direct")"direct" else "proxy")
            })
            if(rows.cidr.isEmpty())dnsRules.add(JsonObject().apply{
                addProperty("rule_set",tag)
                if(r.action=="block")addProperty("action","reject") else addProperty("server",if(r.action=="direct")"dns-direct" else "dns-remote")
            })
        }
        oldDns.drop(if(core.enableAdBlock)1 else 0).forEach { dnsRules.add(it) }
        dns.add("rules",dnsRules)
        val merged=JsonArray()
        for(rule in route.getAsJsonArray("rules")){
            merged.add(rule)
            if(rule.asJsonObject.has("ip_is_private"))merged.addAll(routes)
        }
        route.add("rules",merged)
        route.add("rule_set",sets)
    }
    fun preview(core:CoreConfig,name:String,dir:File):String{
        fun suffix(s:String)=name==s||name.endsWith(".$s")
        if(core.traffic.mode==TrafficMode.APPS)return tr("Маршрут зависит от приложения")
        if(core.enableAdBlock && AD_DOMAINS.split(" ").any(::suffix))return tr("Блокировка · локальный DNS")
        if(core.traffic.mode==TrafficMode.SITES)return if(core.traffic.sites.any(::suffix)) tr("VPN · выбранный сайт") else tr("Напрямую · вне списка")
        val rules=core.rules.map{it to load(it,dir)}
        val ips:List<InetAddress?> = if(core.rules.any{it.kind.endsWith("ip")})
            InetAddress.getAllByName(name).filterIsInstance<Inet4Address>().also{require(it.isNotEmpty()){tr("Нет IPv4 для GeoIP")}}
            else listOf(null)
        return ips.map {ip->
            val row=rules.firstOrNull{(_,v)->name in v.exact||v.suffix.any(::suffix)||ip!=null&&v.cidr.any{match(it,ip.address)}}?.first
            val label=when{
                ip!=null && (ip.isSiteLocalAddress||ip.isLoopbackAddress||ip.isLinkLocalAddress)->tr("Напрямую · локальная сеть")
                row!=null -> (when(row.action){"vpn"->"VPN";"block"->tr("Блокировка");else->tr("Напрямую")})+" · "+row.kind+":"+row.key
                core.customBypassDomains.any(::suffix)->tr("Напрямую · исключение")
                else->tr("VPN · по умолчанию")
            }
            if(ip==null)label else ip.hostAddress.orEmpty()+" → "+label
        }.distinct().joinToString("\n")
    }
}
