package com.eroid.vpn

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.google.gson.Gson
import com.google.gson.reflect.TypeToken
import kotlinx.coroutines.flow.MutableStateFlow

/** The choice is local to this installation. No profile data is used as a message key. */
internal object Languages {
    val choices = listOf("", "ru", "en")
    var choice by mutableStateOf("")
        private set
    var english by mutableStateOf(false)
        private set
    private var catalog:Map<String,String> = emptyMap()
    val revisions = MutableStateFlow(0)
    private val slots = Regex("""\{([0-9]+)\}""")

    fun resolve(preference:String, system:String):Boolean = when(preference) {
        "ru" -> false
        "en" -> true
        else -> system != "ru"
    }

    fun initialize(context: Context) {
        val type = object : TypeToken<Map<String,String>>() {}.type
        catalog = context.assets.open("en.json").bufferedReader().use { Gson().fromJson(it,type) }
        val saved = context.getSharedPreferences("interface",Context.MODE_PRIVATE).getString("language","")
        choice = saved?.takeIf { it in choices }.orEmpty()
        refresh(context)
    }

    fun select(context:Context,code:String) {
        require(code in choices)
        choice=code
        context.getSharedPreferences("interface",Context.MODE_PRIVATE).edit().putString("language",code).apply()
        refresh(context)
    }

    fun refresh(context:Context) {
        english = resolve(choice, context.resources.configuration.locales[0].language)
        revisions.value++
    }

    fun format(template:String,args:Array<out Any?>):String = slots.replace(template) {
        args.getOrNull(it.groupValues[1].toInt())?.toString() ?: it.value
    }

    fun translate(key:String):String = if(english) catalog[key] ?: key else key
}

internal fun tr(key:String):String = Languages.translate(key)
internal fun tr(key:String,vararg args:Any?):String = Languages.format(tr(key),args)
