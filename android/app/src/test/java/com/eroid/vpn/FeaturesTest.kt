package com.eroid.vpn

import com.eroid.vpn.core.*
import com.eroid.vpn.model.*
import com.google.gson.JsonParser
import org.junit.Assert.*
import org.junit.Test
import org.junit.rules.TemporaryFolder

class FeaturesTest {
    @get:org.junit.Rule val tmp = TemporaryFolder()

    @Test fun realitySurvivesEarlierBrokenProfiles() {
        val fetcher=SubscriptionFetcher()
        val result=fetcher.parseNodes("""{"outbounds":[null,{"type":"vless","tag":"Germany","server":"de.example.org","uuid":"test","tls":{"enabled":true}},{"protocol":"vless","tag":"India · Mumbai","settings":{"vnext":[{},{"address":"in.example.org","port":"443","users":[{},{"id":"test"}]}]},"streamSettings":{"security":"reality","realitySettings":{"password":"dummy-public","serverName":"example.org","shortId":"ab12"}}}]}""")
        assertEquals(2,result.size)
        val india=result.last()
        assertEquals("India · Mumbai",india.name)
        assertEquals("dummy-public",india.vless?.pbk)
        assertEquals("reality",india.vless?.security)
        assertTrue(subscriptionLink("vless://test@in.example.org?security=reality&pbk=dummy#🇮🇳 India & Delhi"))
        val other=fetcher.parseNodes("vless://test@in.example.org?security=reality&pbk=dummy#🇮🇳 India & Delhi")
        assertEquals("🇮🇳 India & Delhi",other.single().name)
        assertTrue(fetcher.parseNodes("vless://test@in.example.org?security=reality#India").isEmpty())
    }

    @Test fun geoRulesUseRealEntries() {
        val dir=tmp.root
        fun dataset(kind:String,label:String,action:String,data:String):GeoRule {
            val hash=ReleaseSignature.sha(data.byteInputStream())
            java.io.File(dir,hash).writeText(data)
            return GeoRule(action,kind,label,hash)
        }
        val sites=dataset("geosite","video","vpn","+.video.example.org\nexact.example.org")
        val ip=dataset("geoip","sample","direct","203.0.113.0/24\n2001:db8::/32")
        val node=Node("Test","example.org",443,NodeType.VLESS,"",vless=VlessConfig("test",security="tls"))
        val core=CoreConfig(rules=listOf(sites,ip))
        val root=JsonParser.parseString(ConfigGenerator().generateJson(node,core,dir)).asJsonObject
        val route=root["route"].asJsonObject
        assertEquals(2,route["rule_set"].asJsonArray.size())
        assertTrue(route["rules"].toString().contains("resolve"))
        assertTrue(route["rules"].toString().contains("user-1"))
        assertTrue(GeoRules.preview(core.copy(rules=listOf(sites)),"cdn.video.example.org",dir).contains("geosite:video"))
        assertFalse(GeoRules.preview(core.copy(rules=listOf(sites)),"cdn.exact.example.org",dir).contains("geosite:video"))
        java.io.File(dir,sites.hash).writeText("+.bad.example.org")
        assertThrows(IllegalArgumentException::class.java){ ConfigGenerator().generateJson(node,core,dir) }
    }

    @Test fun orderAndValidation() {
        val dir=tmp.root
        val rules=GeoRules.prepare("block domain:ads.example.org\ndirect domain:example.org",dir)
        val core=CoreConfig(rules=rules)
        assertTrue(GeoRules.preview(core,"x.ads.example.org",dir).contains("Блокировка"))
        assertTrue(GeoRules.preview(core,"x.example.org",dir).contains("Напрямую"))
        assertTrue(GeoRules.preview(core,"fakeexample.org",dir).contains("VPN"))
        assertThrows(IllegalArgumentException::class.java){GeoRules.prepare("direct geoip:../x",dir)}
        assertThrows(IllegalArgumentException::class.java){GeoRules.prepare("vpn ip:127.0.0.1/65",dir)}
    }
    @Test fun expiryThresholds() {
        assertNull(reminderDay(8*86400L))
        assertEquals(3,reminderDay(3*86400L))
        assertEquals(1,reminderDay(60))
        assertEquals(0,reminderDay(-1))
    }
}
