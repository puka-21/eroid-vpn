package com.eroid.vpn.core

import com.eroid.vpn.model.*
import com.google.gson.*
import okio.ByteString.Companion.decodeBase64
import java.net.URLDecoder
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import org.yaml.snakeyaml.LoaderOptions
import org.yaml.snakeyaml.Yaml
import org.yaml.snakeyaml.constructor.SafeConstructor

/** Only fields explicitly reconstructed here may reach libbox. */
object Protocols {
    val schemes=setOf("hy","hysteria","hy2","hysteria2","tuic","anytls","vmess","ss","shadowsocks",
        "naive","naive+https","naive+quic","snell","https-proxy","http+tls","ssh","openconnect",
        "anyconnect","openvpn","openvpn-client")
    private val methods=setOf("aes-128-gcm","aes-192-gcm","aes-256-gcm","chacha20-ietf-poly1305",
        "xchacha20-ietf-poly1305","2022-blake3-aes-128-gcm","2022-blake3-aes-256-gcm","2022-blake3-chacha20-poly1305")
    private fun decode(s:String)=URLDecoder.decode(s.replace("+","%2B"),"UTF-8")
    private fun obj(vararg pairs:Pair<String,Any?>)=JsonObject().apply {
        for((key,v) in pairs) when(v) {
            is String->addProperty(key,v)
            is Number->addProperty(key,v)
            is Boolean->addProperty(key,v)
            is JsonElement->add(key,v)
            is List<*>->add(key,JsonArray().apply { v.forEach { if(it is JsonElement)add(it) else add(it.toString()) } })
        }
    }

    fun yaml(text:String):JsonObject? = runCatching {
        val limits=LoaderOptions().apply {
            maxAliasesForCollections=0
            nestingDepthLimit=24
            codePointLimit=2097152
            isAllowDuplicateKeys=false
        }
        val writer=org.yaml.snakeyaml.DumperOptions()
        val data=Yaml(SafeConstructor(limits),org.yaml.snakeyaml.representer.Representer(writer),writer,limits).load<Any>(text) as? Map<*,*> ?: return null
        val rows=data["proxies"] as? List<*> ?: return null
        obj("proxies" to Gson().toJsonTree(rows.take(4096)))
    }.getOrNull()

    fun link(raw:String):Node? = runCatching {
        val scheme=raw.substringBefore("://")
        if(scheme !in schemes)return null
        val tail=raw.substringAfter("://")
        val base=tail.substringBefore('#').substringBefore('?')
        if(scheme=="vmess" && '@' !in base) {
            val json=JsonParser.parseString(decode(base).decodeBase64()?.utf8() ?: return null).asJsonObject
            json.addProperty("type","vmess")
            return profile(json)
        }
        val target=if(scheme in setOf("ss","shadowsocks") && '@' !in base)
            decode(base).decodeBase64()?.utf8() ?: return null else base
        val cred=target.substringBeforeLast('@',"")
        val remote=target.substringAfterLast('@').trimEnd('/')
        val portSpecified=':' in remote && !remote.endsWith(']')
        val host=if(portSpecified) remote.substringBeforeLast(':') else remote
        val p=JsonObject()
        tail.substringBefore('#').substringAfter('?',"").split('&').filter{'=' in it}.forEach {
            val key=decode(it.substringBefore('='))
            p.addProperty(if(key=="protocol")"protocol-type" else key,decode(it.substringAfter('=')))
        }
        p.addProperty("server",host)
        p.addProperty("type",scheme)
        if(portSpecified)p.addProperty("server_port",remote.substringAfterLast(':'))
        if('#' in tail)p.addProperty("name",decode(tail.substringAfter('#')))
        if(cred.isNotEmpty()) {
            val auth=decode(cred)
            when(scheme){
                "ss","shadowsocks"->{
                    val pair=auth.decodeBase64()?.utf8() ?: auth
                    require(':' in pair)
                    p.addProperty("method",pair.substringBefore(':'))
                    p.addProperty("password",pair.substringAfter(':'))
                }
                "tuic","naive","naive+https","naive+quic","https-proxy","http+tls","ssh","openvpn","openvpn-client","openconnect","anyconnect"->{
                    require(':' in cred)
                    p.addProperty(if(scheme=="tuic")"uuid" else "username",decode(cred.substringBefore(':')))
                    p.addProperty("password",decode(cred.substringAfter(':')))
                }
                "hy","hysteria"->p.addProperty("auth_str",auth)
                "vmess"->p.addProperty("uuid",auth)
                "snell"->p.addProperty("psk",auth)
                else->p.addProperty("password",auth)
            }
        }
        if(scheme in setOf("hy","hysteria") && p.has("auth"))p.add("auth_str",p.remove("auth"))
        profile(p)
    }.getOrNull()

    fun profile(p:JsonObject, title:String?=null):Node? = runCatching {
        fun field(path:String):JsonElement? {
            var v:JsonElement=p
            for (key in path.split('.')) {
                v=when {
                    v.isJsonObject -> v.asJsonObject[key] ?: return null
                    v.isJsonArray -> v.asJsonArray.firstOrNull() ?: return null
                    else->return null
                }
            }
            return v
        }
        fun get(keys:String):String?=keys.split('|').firstNotNullOfOrNull { k->
            field(k)?.takeIf{it.isJsonPrimitive}?.asString?.takeIf{it.isNotBlank()}
        }
        val scheme=get("type|protocol")?.lowercase() ?: return null
        if(scheme !in schemes && scheme !in setOf("http","vless","trojan"))return null
        val kind=when(scheme){
            "hy","hysteria"->if(get("version|settings.version")=="2")"hysteria2" else "hysteria"
            "hy2"->"hysteria2"
            "ss"->"shadowsocks"
            "https-proxy","http+tls"->"http"
            "naive+https","naive+quic"->"naive"
            "anyconnect"->"openconnect"
            "openvpn"->"openvpn-client"
            else->scheme
        }
        var host=get("server|address|add|settings.address|servers.0.server") ?: return null
        var portText=get("server_port|port|settings.port|servers.0.server_port") ?: when(kind){
            "ssh"->"22";"openvpn-client"->"1194";else->"443"
        }
        if(kind=="openconnect" && host.startsWith("https://")){
            val u=java.net.URI(host)
            require(u.rawUserInfo==null && u.query==null && u.fragment==null && u.path in listOf("","/"))
            host=requireNotNull(u.host)
            portText=(if(u.port<0)443 else u.port).toString()
        }
        host=host.removeSurrounding("[","]")
        require(host.length in 1..253 && host!="0.0.0.0" && host.matches(Regex("[A-Za-z0-9.:_-]+")))
        // Parse a bracketed literal locally. Importing profiles must not resolve hosts.
        if (':' in host) require("https://[$host]/".toHttpUrlOrNull()?.host?.contains(':') == true)
        val many=field("server_ports")?.takeIf{it.isJsonArray}?.asJsonArray?.joinToString(","){it.asString} ?: get("server_ports|ports|mport")
        val ranges=(many ?: portText).split(',').map {
            val pair=it.replace('-',':')
            val a=pair.substringBefore(':').toInt()
            val b=pair.substringAfter(':').toInt()
            require(a in 1..65535 && b in a..65535)
            "$a:$b"
        }
        require(ranges.size<=32)
        val port=ranges.first().substringBefore(':').toInt()
        val hopping=many!=null || portText.toIntOrNull()==null
        var cfg=obj("type" to kind,"server" to host,"server_port" to port)
        if(hopping){
            require(kind in setOf("hysteria","hysteria2"))
            cfg.remove("server_port")
            cfg.add("server_ports",JsonArray().apply{ranges.forEach{add(it)}})
            get("hop_interval|hop-interval|hopInterval")?.let{
                val rate=it.removeSuffix("s").toInt()
                require(rate>0)
                cfg.addProperty("hop_interval","${rate}s")
            }
        }
        val password=get("password|passwd|settings.password")
        val username=get("username|user")
        val sni=get("sni|peer|servername|serverName|tls.server_name|streamSettings.tlsSettings.serverName") ?: host
        if(get("pinSHA256|pinsha256|tls.certificate_path|plugin")!=null || field("tls.certificate_public_key_sha256")!=null)return null
        val secure=get("tls.enabled|tls|streamSettings.security") in setOf("true","tls","1")
        if(kind in setOf("hysteria","hysteria2","tuic","anytls","naive","http")||kind=="vmess" && secure){
            require(scheme!="http" || secure)
            val tls=obj("enabled" to true,"server_name" to sni)
            val alpn=(field("tls.alpn") ?: field("alpn"))?.let {v->
                if(v.isJsonArray) v.asJsonArray.map{it.asString} else v.asString.split(',').map{it.trim()}.filter{it.isNotEmpty()}
            }
            if(!alpn.isNullOrEmpty())tls.add("alpn",JsonArray().apply{alpn.forEach{add(it)}})
            cfg.add("tls",tls)
        }
        val name=get("name|ps|remarks|tag") ?: title ?: host
        val type=when(kind){
            "hysteria","hysteria2"->{
                for((k,aliases) in listOf("up_mbps" to "up_mbps|upmbps|up","down_mbps" to "down_mbps|downmbps|down")){
                    get(aliases)?.substringBefore(' ')?.toInt()?.takeIf{it>0}?.let{cfg.addProperty(k,it)}
                }
                if(kind=="hysteria"){
                    if(!cfg.has("up_mbps"))cfg.addProperty("up_mbps",10)
                    if(!cfg.has("down_mbps"))cfg.addProperty("down_mbps",50)
                    require(get("protocol-type").let{it==null||it=="udp"})
                    val auth=get("auth_str|auth-str|password")
                    if(auth!=null)cfg.addProperty("auth_str",auth)
                    else get("auth")?.let{require(it.decodeBase64()!=null);cfg.addProperty("auth",it)}
                    get("obfs")?.let{cfg.addProperty("obfs",it)}
                    NodeType.HYSTERIA
                }else{
                    cfg.addProperty("password",password ?: get("auth|settings.auth|streamSettings.hysteriaSettings.auth") ?: return null)
                    get("obfs.type|obfs")?.let{
                        require(it=="salamander" || it=="gecko")
                        val key=get("obfs.password|obfs-password|obfsPassword|obfs_password") ?: return null
                        cfg.add("obfs",obj("type" to it,"password" to key))
                    }
                    NodeType.HYSTERIA2
                }
            }
            "tuic"->{
                cfg.addProperty("uuid",get("uuid|id") ?: return null)
                cfg.addProperty("password",password ?: return null)
                get("congestion_control|congestion-controller|congestion-control")?.let{
                    require(it in setOf("bbr","cubic","new_reno"))
                    cfg.addProperty("congestion_control",it)
                }
                get("udp_relay_mode|udp-relay-mode")?.let{
                    require(it=="native" || it=="quic")
                    cfg.addProperty("udp_relay_mode",it)
                }
                NodeType.TUIC
            }
            "anytls"->{cfg.addProperty("password",password ?: return null);NodeType.ANYTLS}
            "shadowsocks"->{
                val method=get("method|cipher") ?: return null
                require(method in methods)
                cfg.addProperty("method",method)
                cfg.addProperty("password",password ?: return null)
                NodeType.SHADOWSOCKS
            }
            "vmess"->{
                val cipher=get("scy|security|cipher") ?: "auto"
                require(cipher in setOf("auto","aes-128-gcm","chacha20-poly1305"))
                cfg.addProperty("security",cipher)
                cfg.addProperty("uuid",get("uuid|id") ?: return null)
                val aid=(get("aid|alterId|alter_id") ?: "0").toInt()
                require(aid in 0..65535)
                cfg.addProperty("alter_id",aid)
                when(get("transport.type|net|streamSettings.network|network")?:"tcp"){
                    "ws"->{
                        val ws=obj("type" to "ws","path" to (get("transport.path|path|ws-opts.path|streamSettings.wsSettings.path") ?: "/"))
                        get("transport.headers.Host|ws-opts.headers.Host|streamSettings.wsSettings.headers.Host|host")?.let{ ws.add("headers",obj("Host" to it)) }
                        cfg.add("transport",ws)
                    }
                    "grpc"->cfg.add("transport",obj("type" to "grpc","service_name" to get("transport.service_name|grpc-opts.grpc-service-name|streamSettings.grpcSettings.serviceName|serviceName|path").orEmpty()))
                    "tcp","raw"->Unit
                    else->return null
                }
                NodeType.VMESS
            }
            "snell"->{
                val v=(get("version") ?: "4").toInt()
                require(v==4||v==6)
                cfg.addProperty("version",v)
                val psk=get("psk|password") ?: return null
                if(v==6)require(psk.toByteArray().size in 12..255)
                cfg.addProperty("psk",psk)
                get("userkey")?.let{cfg.addProperty("userkey",it)}
                NodeType.SNELL
            }
            "http","naive"->{
                cfg.addProperty("username",username ?: return null)
                cfg.addProperty("password",password ?: return null)
                if(kind=="naive"){
                    cfg.addProperty("quic",scheme=="naive+quic"||get("quic")=="true")
                    NodeType.NAIVE
                }else NodeType.HTTPS_PROXY
            }
            "ssh"->{
                val key=get("host_key|host-key|host_key.0") ?: return null
                require(key.startsWith("ssh-")||key.startsWith("ecdsa-"))
                cfg.addProperty("user",username ?: return null)
                cfg.addProperty("password",password ?: return null)
                cfg.add("host_key",JsonArray().apply{add(key)})
                NodeType.SSH
            }
            "openconnect"->{
                val flavor=get("flavor")?:"anyconnect"
                require(flavor in setOf("anyconnect","gp","fortinet","f5","pulse","nc"))
                val authority=if(':' in host)"[$host]" else host
                cfg=obj("type" to kind,"system" to false,"server" to "https://$authority:$port",
                    "username" to requireNotNull(username),"password" to requireNotNull(password),"flavor" to flavor,"auth_group" to get("auth_group"))
                NodeType.OPENCONNECT
            }
            "openvpn-client"->{
                val fp=get("tls.peer_fingerprint|peer-fingerprint|peer_fingerprint|tls.peer_fingerprint.0")?.replace(":","")?.lowercase() ?: return null
                require(fp.matches(Regex("[a-f0-9]{64}")))
                val net=get("network|proto") ?: "udp"
                require(net=="udp"||net=="tcp")
                cfg=obj("type" to kind,"system" to false,"mode" to "tls","network" to net,
                    "servers" to listOf(obj("server" to host,"server_port" to port)),
                    "username" to requireNotNull(username),"password" to requireNotNull(password),
                    "tls" to obj("peer_fingerprint" to listOf(fp),"remote_certificate_tls" to "server","version_min" to "1.2"))
                NodeType.OPENVPN
            }
            "vless"->{
                val key=get("reality-opts.public-key")
                require(key!=null||secure)
                val v=VlessConfig(uuid=get("uuid") ?: return null,flow=get("flow"),security=if(key==null)"tls" else "reality",
                    sni=sni,pbk=key,sid=get("reality-opts.short-id"),type=get("network")?:"tcp",path=get("ws-opts.path|grpc-opts.grpc-service-name"),host=get("ws-opts.headers.Host"))
                return Node(name,host,port,NodeType.VLESS,"",vless=v)
            }
            "trojan"->return Node(name,host,port,NodeType.TROJAN,"",trojan=TrojanConfig(password ?: return null,sni))
            else->return null
        }
        Node(name,host,port,type,"",extra=cfg.toString())
    }.getOrNull()
}
