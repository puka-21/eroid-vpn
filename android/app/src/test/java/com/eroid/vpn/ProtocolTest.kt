package com.eroid.vpn
import com.eroid.vpn.core.*
import com.eroid.vpn.model.*
import com.google.gson.*
import java.io.File
import org.junit.Assert.*
import org.junit.Test

class ProtocolTest {
    private val links="""hysteria2://user:p%40ss%2Bword@test.example:443,2000-3000/?sni=edge.example&obfs=salamander&obfs-password=demo&insecure=1#India%20Mumbai
hy2://pass@[2001:db8::1]:443#Delhi
hysteria://test.example:8443?auth=pass&upmbps=60&downmbps=100&peer=edge.example#Legacy
tuic://00000000-0000-4000-8000-000000000001:pass@test.example:8443?congestion_control=bbr&alpn=h3
anytls://pass@test.example:443#AnyTLS
vmess://eyJwcyI6IkFtc3RlcmRhbSIsImFkZCI6InRlc3QuZXhhbXBsZSIsInBvcnQiOjQ0MywiaWQiOiIwMDAwMDAwMC0wMDAwLTQwMDAtODAwMC0wMDAwMDAwMDAwMDEiLCJuZXQiOiJ3cyIsInRscyI6InRscyIsInBhdGgiOiIvZGF0YSIsImhvc3QiOiJ0ZXN0LmV4YW1wbGUiLCJzY3kiOiJhdXRvIn0=
ss://YWVzLTEyOC1nY206cGFzcw@test.example:1234/#Shadowsocks
snell://example-secret-key@test.example:8443?version=6
naive+https://demo:pass@test.example:443
https-proxy://demo:pass@test.example:443
openconnect://demo:pass@test.example:443?flavor=anyconnect
openvpn://demo:pass@test.example:1194?peer-fingerprint=aabbccddaabbccddaabbccddaabbccddaabbccddaabbccddaabbccddaabbccdd
ssh://demo:pass@test.example:22?host_key=ssh-ed25519%20AAAAC3NzaC1lZDI1NTE5AAAAIIpjfzYdrWk87JRj0zCu2VJqTN6HuIlNqpYMJyFu5474"""
    @Test fun groupsAndProxy(){
        val old=CoreConfig(rules=GeoRules.prepare("direct domain:a.example\nvpn domain:b.example\ndirect domain:c.example",File(".")))
        val order=listOf("block","vpn","direct")
        val groups=mapOf("direct" to "a.example\nc.example","vpn" to "b.example","block" to "198.51.100.1")
        val preserved=com.eroid.vpn.ui.groupLines(old,order,groups,false)
        assertTrue(preserved.startsWith(old.rules.joinToString("\n"){it.line()}))
        assertTrue(com.eroid.vpn.ui.groupLines(old,order,groups,true).startsWith("block ip:198.51.100.1/32"))
        val node=Protocols.link("hy2://pass@test.example")!!
        val config=ConfigGenerator().generateJson(node,CoreConfig(localProxy=true),session=ProxySession(38452))
        val inbound=JsonParser.parseString(config).asJsonObject.getAsJsonArray("inbounds").single().asJsonObject
        assertEquals("mixed",inbound["type"].asString)
        assertEquals("127.0.0.1",inbound["listen"].asString)
        assertTrue(inbound["users"].asJsonArray[0].asJsonObject["password"].asString.length>=16)
        assertTrue(node.udpOnly)
    }
    @Test fun imports() {
        val fetch=SubscriptionFetcher()
        val rows=fetch.parseNodes(java.util.Base64.getEncoder().encodeToString(links.toByteArray()))
        assertEquals(13,rows.size)
        assertEquals("India Mumbai",rows[0].name)
        val cfg=JsonParser.parseString(rows[0].extra).asJsonObject
        assertEquals("user:p@ss+word",cfg["password"].asString)
        assertEquals("2000:3000",cfg["server_ports"].asJsonArray[1].asString)
        assertFalse(cfg["tls"].asJsonObject.has("insecure"))
        assertEquals("demo",cfg["obfs"].asJsonObject["password"].asString)
        assertEquals("Mumbai",fetch.parseNodes("proxies:\n  - {name: Mumbai, type: hysteria2, server: example.org, port: 443, password: secret, obfs: salamander, obfs-password: demo}").single().name)
        for(bad in listOf("hy2://a@host:0","hy2://a@host:500-12","ss://none:a@host:123","hy2://test@example.org?obfs=salamander","tuic://a@host","ssh://u:p@host","openvpn://u:p@host"))assertNull(Protocols.link(bad))
        val json="""{"outbounds":[{"type":"direct"},{"type":"hysteria2","server":"example.org","server_port":443,"password":"test","detour":"direct","tls":{"insecure":true}},{"type":"anytls","password":"demo","server":"test.example","server_port":443}]}"""
        val nodes=fetch.parseNodes(json)
        assertEquals(2,nodes.size)
        assertFalse(nodes.first().extra!!.contains("detour"))
    }
    @Test fun configForAllLinks() {
        val combined=JsonObject().apply{add("outbounds",JsonArray());add("endpoints",JsonArray())}
        for((i,line) in links.lines().withIndex()) {
            assertTrue(subscriptionLink(line))
            val node=SubscriptionFetcher().parseNodes(line).single()
            val cfg=JsonParser.parseString(ConfigGenerator().generateJson(node,CoreConfig())).asJsonObject
            val key=if(cfg.has("endpoints"))"endpoints" else "outbounds"
            val server=cfg.getAsJsonArray(key)[0].asJsonObject
            assertEquals("proxy",server["tag"].asString)
            server.addProperty("tag","n-$i")
            combined.getAsJsonArray(key).add(server)
        }
        System.getenv("EROID_TEST_PROTOCOL_OUTPUT")?.let{File(it,"android.json").writeText(combined.toString())}
    }
}
