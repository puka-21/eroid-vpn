package com.eroid.vpn

import com.eroid.vpn.core.*
import org.junit.Assert.*
import org.junit.Test

class QaRegressionTest {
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
