package com.eroid.vpn.core

import com.google.gson.JsonArray
import com.google.gson.JsonObject
import com.google.gson.JsonParser
import okhttp3.Credentials
import okhttp3.OkHttpClient
import okhttp3.Request
import java.net.InetSocketAddress
import java.net.Proxy
import java.net.ServerSocket
import java.util.concurrent.TimeUnit

/** A loopback-only inbound, isolated from per-app/site bypass rules. */
class Probe {
    private val secret = java.util.UUID.randomUUID().toString()
    private val port = ServerSocket().use { s -> s.bind(InetSocketAddress("127.0.0.1",0)); s.localPort }
    fun attach(json: String, only: Boolean): String {
        val root = JsonParser.parseString(json).asJsonObject
        val inbound = JsonObject().apply {
            addProperty("type","mixed")
            addProperty("tag","check-in")
            addProperty("listen","127.0.0.1")
            addProperty("listen_port",port)
            add("users",JsonArray().apply { add(JsonObject().apply {
                addProperty("username","eroid")
                addProperty("password",secret)
            }) })
        }
        if (only) root.add("inbounds", JsonArray())
        root.getAsJsonArray("inbounds").add(inbound)
        val route = root.getAsJsonObject("route")
        val rules = JsonArray()
        rules.add(JsonObject().apply { addProperty("inbound","check-in");addProperty("outbound","proxy") })
        if (!only) rules.addAll(route.getAsJsonArray("rules"))
        route.add("rules",rules)
        return root.toString()
    }
    @Volatile private var cancelled=false
    @Volatile private var active:okhttp3.Call?=null
    fun cancel(){cancelled=true;active?.cancel()}
    fun measure(download:Boolean):Double? {
        return try { request(download,false) ?: if(cancelled) null else request(download,true) }
        finally { active=null }
    }
    private fun request(download: Boolean, alternate:Boolean): Double? = runCatching {
        val client = OkHttpClient.Builder()
            .proxy(Proxy(Proxy.Type.HTTP, InetSocketAddress("127.0.0.1",port)))
            .proxyAuthenticator { _, response ->
                if(response.request.header("Proxy-Authorization") != null) null else response.request.newBuilder()
                    .header("Proxy-Authorization",Credentials.basic("eroid",secret)).build()
            }
            .callTimeout(if (download) 28L else 9L,TimeUnit.SECONDS)
            .followRedirects(download && alternate).followSslRedirects(false).retryOnConnectionFailure(false).build()
        val url = when {
            download && alternate -> "https://github.com/puka-21/eroid-vpn/releases/download/v1.4.0/EROID-VPN-1.4.0-arm.apk"
            download -> "https://speed.cloudflare.com/__down?bytes=4194304"
            alternate -> "https://github.com/puka-21/eroid-vpn/releases/latest"
            else -> "https://cp.cloudflare.com/generate_204"
        }
        val builder = Request.Builder().url(url).header("Accept-Encoding","identity").header("Cache-Control","no-store")
        if(download && alternate) builder.header("Range","bytes=0-4194303")
        val call=client.newCall(builder.build())
        active=call
        if(cancelled){call.cancel();return@runCatching null}
        call.execute().use { response ->
            if (!download) return@use if (response.code == (if(alternate)302 else 204)) 0.0 else null
            check(response.code == (if(alternate)206 else 200))
            val input = requireNotNull(response.body).byteStream()
            val block = ByteArray(32768)
            var count = 0L
            val start = System.nanoTime()
            while (count <= 4194304L) {
                val n = input.read(block)
                if (n < 0) break
                count += n
            }
            check(count == 4194304L)
            count * 8000.0 / (System.nanoTime() - start).coerceAtLeast(1000000)
        }
    }.getOrNull()
}
