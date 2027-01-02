package com.eroid.vpn

import com.eroid.vpn.core.*
import org.junit.Assert.*
import org.junit.Test

class QaRegressionTest {
    @Test fun physicalNetworkRetainsDefaultUntilLoss() {
        val both = listOf("cell" to true, "wifi" to true)
        assertEquals("wifi",com.eroid.vpn.service.selectPhysical("wifi",both))
        assertEquals("cell",com.eroid.vpn.service.selectPhysical("wifi",both.take(1)))
        assertEquals("wifi",com.eroid.vpn.service.selectPhysical("cell",listOf("cell" to false,"wifi" to true)))
        assertNull(com.eroid.vpn.service.selectPhysical("wifi", emptyList()))
    }

    @Test fun localAuthorityFallbackIsRestricted() {
        val link = "vless://test@sub_1.example.org:8443?security=tls"
        assertTrue(subscriptionLink(link))
        val node = SubscriptionFetcher().parseNodes(link).single()
        assertEquals("sub_1.example.org",node.address)
        assertEquals(8443,node.port)
        assertFalse(subscriptionLink("https://sub_1.example.org/path"))
        for (bad in listOf("a@b_c.example.org","x_y..example","x_y.example:65536","x_y.example:abc"))
            assertFalse(subscriptionLink("trojan://test@$bad"))
    }

    @Test fun trojanJsonPreservesTransportAndRequiresTls() {
        val fetch = SubscriptionFetcher()
        for (net in listOf("grpc","ws")) {
            val text = """{"type":"trojan","server":"demo.example","server_port":443,"password":"demo",
                "tls":{"enabled":true},"transport":{"type":"$net","service_name":"service","path":"/ws","headers":{"Host":"ws.example"}}}"""
            val node = fetch.parseNodes(text).single()
            val json = ConfigGenerator().generateJson(node,com.eroid.vpn.model.CoreConfig())
            val transport = com.google.gson.JsonParser.parseString(json).asJsonObject["outbounds"].asJsonArray[0].asJsonObject["transport"].asJsonObject
            assertEquals(net,transport["type"].asString)
            if (net == "grpc") assertEquals("service",transport["service_name"].asString)
            else {
                assertEquals("/ws",transport["path"].asString)
                assertEquals("ws.example",transport["headers"].asJsonObject["Host"].asString)
            }
            assertTrue(fetch.parseNodes(text.replace("true","false")).isEmpty())
        }
    }

    @Test fun subscriptionValidationAndIdentity() {
        assertFalse(subscriptionLink("hy2://pass@[a:b]:443"))
        assertTrue(subscriptionLink("hy2://pass@[2001:db8::1]:443"))
        assertFalse(subscriptionLink("hy2://not-a-valid-host"))
        assertFalse(subscriptionLink("ssh://no-credentials-no-key"))
        assertTrue(subscriptionLink("hy2://pass@example.org"))
        val links = listOf("https://a.example", "https://b.example")
        assertEquals(expiryKey(links[1],42), expiryKey(links.drop(1).first(),42))
        assertNotEquals(expiryKey(links[0],42), expiryKey(links[1],42))
        assertFalse(expiryKey(links[0],42).contains("example"))
        assertEquals("ads.example.org",com.eroid.vpn.model.normalizeSite("ADS.EXAMPLE.ORG"))
    }

    @Test fun failedReadCannotOverwriteEncryptedSettings() {
        val gate = SettingsAccess()
        var writes = 0
        assertFalse(gate.write { ++writes; true })
        gate.read { com.eroid.vpn.model.AppSettings() }
        assertFalse(gate.write { false })
        gate.read { throw java.security.KeyStoreException() }
        assertFalse(gate.readable)
        assertFalse(gate.write { ++writes; true })
        assertEquals(0, writes)
        gate.read { com.eroid.vpn.model.AppSettings() }
        assertTrue(gate.write { ++writes; true })
        assertEquals(1, writes)
    }

    @Test fun uriQueryValuesAreNotFormFields() {
        val link = "wg://key@example.org?publickey=a+b%2Bc%20d%252B="
        val node = SubscriptionFetcher().parseNodes(link).single()
        assertEquals("a+b+c d%2B=", node.wireguard!!.peerPublicKey)
    }
}
