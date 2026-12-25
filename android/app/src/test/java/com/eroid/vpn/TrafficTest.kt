package com.eroid.vpn

import com.eroid.vpn.core.ConfigGenerator
import com.eroid.vpn.model.*
import com.google.gson.Gson
import com.google.gson.JsonObject
import org.junit.Assert.*
import org.junit.Test

class TrafficTest {
    private val gson = Gson()

    private fun config(traffic: Traffic, webPort: Int? = null): JsonObject {
        val node = Node("Test", "127.0.0.1", 9, NodeType.VLESS, "",
            vless = VlessConfig("00000000-0000-4000-8000-000000000001"))
        return gson.fromJson(ConfigGenerator().generateJson(node, CoreConfig(traffic = traffic), webPort = webPort), JsonObject::class.java)
    }

    @Test fun oldSettingsAndSavedChoices() {
        val old = gson.fromJson("""{"core":{"mtu":1400}}""", AppSettings::class.java)
        assertEquals(1400, old.core.mtu)
        assertEquals(TrafficMode.ALL, old.core.traffic.mode)
        val selection = Traffic(TrafficMode.APPS, listOf("sample.one", "sample.two"), listOf("example.ru"))
        val settings = old.copy(core = old.core.copy(traffic = selection))
        assertEquals(selection, gson.fromJson(gson.toJson(settings), AppSettings::class.java).core.traffic)
        assertTrue(config(old.core.traffic).toString().contains("2ip.ru"))
    }

    @Test fun onlySelectedDomainsUseProxyAndRemoteDns() {
        val sites = listOf("example.ru", "vk.com")
        val cfg = config(Traffic(TrafficMode.SITES, sites = sites))
        for ((section, fallback, outbound) in listOf(
            Triple("route", "direct", "proxy"), Triple("dns", "dns-direct", "dns-remote")
        )) {
            val part = cfg.getAsJsonObject(section)
            assertEquals(fallback, part["final"].asString)
            val rule = part.getAsJsonArray("rules").single { it.asJsonObject.has("domain_suffix") }.asJsonObject
            assertEquals(gson.toJsonTree(sites), rule["domain_suffix"])
            assertEquals(outbound, rule[if (section == "dns") "server" else "outbound"].asString)
        }
        assertFalse(cfg.toString().contains("2ip.ru"))
    }

    @Test fun appsUseAndroidAllowlistWithoutDomainOverrides() {
        val cfg = config(Traffic(TrafficMode.APPS, listOf("sample.one")))
        assertEquals("proxy", cfg.getAsJsonObject("route")["final"].asString)
        assertEquals("dns-remote", cfg.getAsJsonObject("dns")["final"].asString)
        assertFalse(cfg.toString().contains("domain_suffix"))
    }

    @Test fun allBrowserRequestsUseProxyRegardlessOfHost() {
        val cfg = config(Traffic(TrafficMode.SITES, sites = listOf("example.org")), 34567)
        val route = cfg.getAsJsonObject("route")
        val first = route.getAsJsonArray("rules").first().asJsonObject
        assertEquals("web-in", first["inbound"].asString)
        assertEquals("proxy", first["outbound"].asString)
        assertEquals("direct", route["final"].asString)
        assertEquals(34567, cfg.getAsJsonArray("inbounds")[1].asJsonObject["listen_port"].asInt)
        assertFalse(config(Traffic(), 34567).toString().contains("web-in"))
    }

    @Test fun noEmptySelection() {
        listOf(TrafficMode.SITES, TrafficMode.APPS).forEach { mode ->
            assertThrows(IllegalArgumentException::class.java) { config(Traffic(mode)) }
        }
    }

    @Test fun onlyStoreValidHosts() {
        assertEquals("example.com", normalizeSite("https://Example.COM:8443/path?token=123"))
        assertEquals("xn--e1afmkfd.xn--p1ai", normalizeSite("*.Пример.РФ"))
        for (bad in listOf("127.0.0.1", "bad..ru", "localhost", "http://u@abc.org", "file://test.com", "*.ru")) {
            assertNull(bad, normalizeSite(bad))
        }
    }
}
