package com.eroid.vpn

import com.eroid.vpn.core.*
import com.eroid.vpn.model.*
import com.google.gson.JsonParser
import org.junit.Assert.*
import org.junit.Test
import java.io.File

class ReleaseTest {
    private val sample = Node("Test", "127.0.0.1", 9, NodeType.VLESS, "",
        vless = VlessConfig(java.util.UUID(0,1).toString(), security = "tls"))
    @Test fun quotasAreOptionalAndDoNotUnderflow() {
        assertNull(Quota.parse("expire=0; total=0"))
        assertNull(Quota.parse("total=10;download=no"))
        assertEquals(0L,Quota.parse("total=10;download=9;upload=8")?.left)
        assertEquals(4L,Quota.parse("total=10;download=5;upload=1")?.left)
        assertNotNull(Quota.parse("expire=1800000000")?.expires)
    }
    @Test fun assignmentIsStableAndStaleAssignmentsAreRejected() {
        val other=sample.copy(name="Two",port=10)
        assertEquals(other.key(),other.copy(pingMs=273).key())
        val traffic=Traffic(TrafficMode.APPS, listOf("sample.one","sample.two"),assigned=mapOf("sample.one" to other.key()))
        val core=CoreConfig(traffic=traffic,enableAdBlock=true)
        val json=ConfigGenerator().generateJson(sample,core,null,listOf(other,sample))
        val root=JsonParser.parseString(json).asJsonObject
        assertEquals("reject",root["dns"].asJsonObject["rules"].asJsonArray[0].asJsonObject["action"].asString)
        val route=root["route"].asJsonObject
        val rule=route["rules"].asJsonArray.last().asJsonObject
        assertEquals("app-0",rule["outbound"].asString)
        assertEquals("sample.one",rule["package_name"].asJsonArray[0].asString)
        assertEquals("proxy",route["final"].asString)
        assertTrue(runCatching{ConfigGenerator().generateJson(sample,core)}.isFailure)
        val exclude=core.copy(traffic=traffic.copy(exclude=true))
        assertFalse(ConfigGenerator().generateJson(sample,exclude).contains("app-0"))
        assertFalse(Traffic(TrafficMode.APPS,exclude=true).empty)
    }
    @Test fun measurementNeverUsesSiteBypass(){
        val json=ConfigGenerator().generateJson(sample,CoreConfig(traffic=Traffic(TrafficMode.SITES,sites=listOf("example.org"))))
        val cfg=JsonParser.parseString(Probe().attach(json,true)).asJsonObject
        val ingress=cfg["inbounds"].asJsonArray.single().asJsonObject
        assertEquals("127.0.0.1",ingress["listen"].asString)
        assertEquals(1,ingress["users"].asJsonArray.size())
        assertEquals("proxy",cfg["route"].asJsonObject["rules"].asJsonArray[0].asJsonObject["outbound"].asString)
    }
    @Test fun updateIntegrity(){
        assertFalse(ReleaseSignature.verify("{}".toByteArray(),ByteArray(256)))
        assertTrue(ReleaseSignature.version("1.11.0")>ReleaseSignature.version("1.9.9"))
        assertTrue(runCatching{ ReleaseSignature.version("2.0.0/../") }.isFailure)
        System.getenv("EROID_TEST_SIGNED_DIR")?.let {
            val data=File(it,"BUILD-INFO.json").readBytes()
            val sig=File(it,"BUILD-INFO.sig").readBytes()
            assertTrue(ReleaseSignature.verify(data,sig))
            assertFalse(ReleaseSignature.verify(data+0,sig))
        }
    }
}
