package com.eroid.vpn

import com.google.gson.JsonParser
import java.io.File
import org.junit.Assert.*
import org.junit.Test

class LanguageTest {
    @Test fun resolvesManualOverridesAndSystemDefault() {
        assertFalse(Languages.resolve("","ru"))
        assertTrue(Languages.resolve("","en"))
        assertTrue(Languages.resolve("","fr"))
        assertTrue(Languages.resolve("en","ru"))
        assertFalse(Languages.resolve("ru","en"))
    }

    @Test fun substitutionDoesNotProcessServerNames() {
        assertEquals("B · A {1}", Languages.format("{1} · {0}",arrayOf("A {1}","B")))
    }

    @Test fun sharedCatalogMatchesBothLanguages() {
        val catalog=JsonParser.parseString(File("../../locales/en.json").readText()).asJsonObject
        assertEquals("Settings",catalog["Настройки"].asString)
        val placeholder=Regex("""\{\d+\}|%\.\d+f""")
        fun tokens(text:String)=placeholder.findAll(text).map{it.value}.sorted().toList()
        catalog.entrySet().forEach { (original,translation) ->
            assertTrue(original,translation.asString.isNotBlank())
            assertEquals(original,tokens(original),tokens(translation.asString))
        }
    }
}
