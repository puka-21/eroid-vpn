package com.eroid.vpn

import com.eroid.vpn.core.SettingsTransfer
import com.eroid.vpn.core.subscriptionLink
import com.eroid.vpn.model.*
import org.junit.Assert.*
import org.junit.Test

class TransferTest {
    private val link = "https://example.org/profile?token=example"
    private val settings = AppSettings(
        customHwid = "original-device",
        theme = AppTheme.OLED,
        subscriptions = listOf(SubscriptionProfile(link)),
        core = CoreConfig(
            traffic = Traffic(TrafficMode.APPS, listOf("org.example.client"), listOf("example.org")),
            mtu = 1400
        )
    )

    @Test fun privateValuesExcludedByDefault() {
        val json = SettingsTransfer.export(settings, false)
        assertFalse(json.contains("original-device"))
        assertFalse(json.contains(link))
        assertTrue(SettingsTransfer.parse(json).links.isEmpty())
    }

    @Test fun restoreKeepsLocalIdentityAndDoesNotDuplicateSubscriptions() {
        val data = SettingsTransfer.parse(SettingsTransfer.export(settings, true))
        val restored = data.restore(AppSettings(customHwid = "current-device"))
        assertEquals("current-device", restored.customHwid)
        assertEquals(settings.core, restored.core)
        assertEquals(settings.subscriptions, data.restore(restored).subscriptions)
    }

    @Test fun windowsProgramRulesAreNotAppliedToAndroid() {
        val local = AppSettings(core = CoreConfig(traffic = Traffic(TrafficMode.ALL, listOf("org.local.app"))))
        val windows = SettingsTransfer.export(settings, false)
            .replace("\"android\"", "\"windows\"")
            .replace("org.example.client", "browser.exe")
        val result = SettingsTransfer.parse(windows).restore(local)
        assertEquals(AppTheme.OLED, result.theme)
        assertEquals(local.core.mtu, result.core.mtu)
        assertEquals(local.core.traffic.apps, result.core.traffic.apps)
        assertEquals(TrafficMode.ALL, result.core.traffic.mode)
        assertEquals(listOf("example.org"), result.core.traffic.sites)
    }

    @Test fun rejectUntrustedInput() {
        val json = SettingsTransfer.export(settings, true)
        assertTrue(subscriptionLink(link))
        assertFalse(subscriptionLink("file:///data/test"))
        for (bad in listOf("{}", json.replace("https://", "file://"), json.replace("1400", "1"),
            json.replace("eroid-settings-v1", "unknown"))) {
            assertTrue(runCatching { SettingsTransfer.parse(bad) }.isFailure)
        }
    }
}
