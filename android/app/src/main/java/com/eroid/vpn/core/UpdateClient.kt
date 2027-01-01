package com.eroid.vpn.core
import com.eroid.vpn.tr

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.compose.runtime.*
import androidx.core.content.FileProvider
import androidx.lifecycle.lifecycleScope
import com.google.gson.JsonParser
import kotlinx.coroutines.*
import okhttp3.OkHttpClient
import okhttp3.Request
import okio.ByteString.Companion.decodeBase64
import java.io.File
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.security.MessageDigest
import java.security.Signature
import java.security.cert.CertificateFactory
import java.util.concurrent.TimeUnit

internal object ReleaseSignature {
    private const val CERT = "MIIFGDCCAwCgAwIBAgIQSpVaMJABP5NOdHFNQO8nFzANBgkqhkiG9w0BAQsFADAkMSIwIAYDVQQDDBlFUk9JRCBWUE4gV2luZG93cyBSZWxlYXNlMB4XDTI2MTIyODE0MzExNVoXDTMxMTIyODE0NDExNFowJDEiMCAGA1UEAwwZRVJPSUQgVlBOIFdpbmRvd3MgUmVsZWFzZTCCAiIwDQYJKoZIhvcNAQEBBQADggIPADCCAgoCggIBAMrjwTjG+MoH81TEXVUnaaAL9DKajeCHI1xGDb3P3xkhV9C5g6JSbtcSkdrgcREsdIMhXA8vW8RehW/fpOc/AXOOOgWX2CgQwvRljRtFcnoxhGClYMHFh7U0q+tZaYYWDKUDh9NtemQgARs7sVk+hKEeul8aJcQtIJDNEIJVhoXiCeg4JhwyEnP2RlxktuVzvmCJGjzJLzMl8x9Usqb1/KPeAn/b1Pcryc3lqr6f6LSJaHsNw0IXse1j3R68Ceass0wQGUKSFdwUbMpTU7kLqW/ZpCYm6+eF0p8DV0D7j3Mm8dfDnStMYlf3yzOQWN9f3OYOikV7DWzo2XboycelFXn2Dv24FlpdWs16UR9wRQ+lXYkd2f8R6wBzBk8QHPX3WiSoSBAT8DF3bc3wk+UoCiRwVrTDmkAcwGIpFjrRU6qQVq31ELznZNbYVeDVSNe2zir24Evj6wjNS1/HlhNlcZo9KCn92qBMMPbk+gVJS3SpSJhYZT+iqUDtDIpa3IJzMHYOTatn7PUvQgvQYxgAQzSuDZywwOCndsNyIhbxBpcasjnAdkim3rUISmj6FQb6tpooE8Gy6WH3GlFW947VbOZPdha6lZIGXof7u71huPWA2Jjq9I8iorufPs4YNHStysyD4RNyacc22YjbrIKQVn3Gn23TBLq3VlSSVIV1TC69AgMBAAGjRjBEMA4GA1UdDwEB/wQEAwIHgDATBgNVHSUEDDAKBggrBgEFBQcDAzAdBgNVHQ4EFgQUA+/cKKZqBER2ApWz4jo55JsXV9wwDQYJKoZIhvcNAQELBQADggIBAHnpUH4WMkEDCwrltoUxJUBhOxZfVsaj9dmmenyRL4ZEdMNyd75GiSwcGv/NZILetOEdp3ksgf4JexsmppH+3TkmDgeM+fS1w2WYHvqpkui+SAoIsuoRp5dj0zErumaIRAC2AA4zAxFzsIe8UoJwDPj/7ZLHNMdBYAI5yLFv4rO+GwBqZ8daDKalQHU/SewcsnrAcvwupO7yaA8yhTyRhIVEL6kRj6IEN1Lq1xL6LFR+rJCw2oj2Qr0fDFdHPtbk/hV0lp2Rw9Jr0CJb7eV0OXnUG4Lqp+ndTC4xKFO0NRgYK4M5m3DtsRTeWvVGvT6xMav2ilrnd9l6e+0zu0gyNVyP0eySGd7ghoaPcTM55DXm0/Jnz8U8XRvBBQho/P3dCCclQuc2ni9sUcmxD5HJPLhwgxVVk5IjjXINsK8R49cxFwImswIXft8TEHm4NGK6z4kPPTsF+ANwpTFcWpBuCsRGs5jY1lNJwxgLsJdxYOX/t5I9vxRtRt3giB3Er7bKld2VcPgCX2wRtjmOu5CL6kbfdk80zyccpu4Eq+1A6pWEHUFqrTLY65nakQihWI3MxCMXXWGa94W/QN8TLV4N59Tb+KBzdTnthVERIFSIg1GKzCcqexRhUZAvF97oZ1dW4qsyO389UQm8ps4UlkCbx8XzcN9ZwRJlZ852DwuXYMHY"
    fun verify(bytes:ByteArray,sig:ByteArray):Boolean=runCatching {
        val cert = CertificateFactory.getInstance("X.509").generateCertificate(
            CERT.decodeBase64()!!.toByteArray().inputStream())
        Signature.getInstance("SHA256withRSA").run {initVerify(cert.publicKey);update(bytes);verify(sig)}
    }.getOrDefault(false)
    fun version(s:String):Long {
        require(s.matches(Regex("""(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})""")))
        return s.split('.').fold(0L){n,v->n*100000L+v.toLong()}
    }
    fun stableVersion(info: com.google.gson.JsonObject): String {
        val v = info["version"].asString
        val number = version(v)
        require(if (info.has("channel")) info["channel"].asString == "stable"
                else number <= version("1.8.1"))
        require(info["tag"].asString == "v$v")
        require(info["repository"].asString == "https://github.com/puka-21/eroid-vpn")
        require(info["commit"].asString.matches(Regex("[a-fA-F0-9]{40}")))
        return v
    }
    fun sha(input:InputStream):String {
        val hash=MessageDigest.getInstance("SHA-256")
        val block=ByteArray(65536)
        while(true){val n=input.read(block);if(n<0)break;hash.update(block,0,n)}
        return hash.digest().joinToString(""){(it.toInt() and 255).toString(16).padStart(2,'0')}
    }
}
class UpdateClient(private val host:ComponentActivity){
    var busy by mutableStateOf(false)
        private set
    var ready by mutableStateOf(false)
        private set
    private var messageKey by mutableStateOf("Загружаем только подписанные сборки. Установку подтверждаете вы.")
    val message:String get()=tr(messageKey)
    private val url="https://github.com/puka-21/eroid-vpn/releases"
    private val client=OkHttpClient.Builder().callTimeout(15,TimeUnit.MINUTES).followSslRedirects(false).build()
    private val folder=File(host.cacheDir,"updates")
    private val file=File(folder,"eroid.apk")
    private data class Package(val digest: String, val version: String)
    private var expected: Package? = null
    private fun read(path:String,limit:Long,output:java.io.OutputStream){
        val request=Request.Builder().url("$url/$path").header("Cache-Control","no-cache").build()
        client.newCall(request).execute().use { r ->
            require(r.code==200 && r.request.url.isHttps)
            val input=requireNotNull(r.body).byteStream()
            val block=ByteArray(65536)
            var size=0L
            while(true){
                val n=input.read(block)
                if(n<0)break
                size+=n
                require(size<=limit)
                output.write(block,0,n)
            }
        }
    }
    private fun small(name:String)=ByteArrayOutputStream().apply{read("latest/download/$name",65536,this)}.toByteArray()
    @Suppress("DEPRECATION")
    private fun validate(apk:File,expected:Package) {
        require(apk.inputStream().use(ReleaseSignature::sha)==expected.digest)
        val pm=host.packageManager
        val current=pm.getPackageInfo(host.packageName,0)
        val flag = if (Build.VERSION.SDK_INT >= 28) android.content.pm.PackageManager.GET_SIGNING_CERTIFICATES
            else android.content.pm.PackageManager.GET_SIGNATURES
        val info = requireNotNull(pm.getPackageArchiveInfo(apk.path, flag))
        require(info.packageName==host.packageName && info.versionName==expected.version && info.versionCode>current.versionCode)
        val signers = if (Build.VERSION.SDK_INT >= 28) info.signingInfo?.apkContentsSigners else info.signatures
        val certificate=requireNotNull(signers?.singleOrNull()).toByteArray()
        require(ReleaseSignature.sha(certificate.inputStream())=="559e06588ad30b008453989076ae6fb2e2667f0890a71934c1b1f87d1915e8d0")
    }
    fun check(){
        if(busy||ready)return
        busy=true
        messageKey="Проверяем GitHub…"
        host.lifecycleScope.launch {
            try {
                val candidateInfo=withContext(Dispatchers.IO){
                    val body=small("BUILD-INFO.json")
                    require(ReleaseSignature.verify(body,small("BUILD-INFO.sig")))
                    val info=JsonParser.parseString(String(body,Charsets.UTF_8)).asJsonObject
                    val version=ReleaseSignature.stableVersion(info)
                    val current=requireNotNull(host.packageManager.getPackageInfo(host.packageName,0).versionName)
                    if(ReleaseSignature.version(version)<=ReleaseSignature.version(current))return@withContext null
                    val arm=Build.SUPPORTED_ABIS.firstOrNull()?.startsWith("arm")==true
                    val name="EROID-VPN-$version"+(if(arm)"-arm" else "")+".apk"
                    val candidate = Package(info.getAsJsonObject("sha256").get(name).asString, version)
                    folder.mkdirs()
                    val tmp=File.createTempFile("update-",".apk",folder)
                    try {
                        tmp.outputStream().use{read("download/v$version/$name",240L*1024*1024,it)}
                        validate(tmp,candidate)
                        require(tmp.renameTo(file))
                    } finally {tmp.delete()}
                    candidate
                }
                expected=candidateInfo
                ready=candidateInfo!=null
                messageKey=if(ready)"Обновление проверено и готово к установке" else "Установлена актуальная версия"
            }catch(e:CancellationException){throw e}
            catch(_:Exception){messageKey="Не удалось загрузить или проверить обновление. Установка отменена."}
            finally{busy=false}
        }
    }
    fun install(){
        if(busy||!ready)return
        busy=true
        host.lifecycleScope.launch {
            try{
                withContext(Dispatchers.IO){validate(file,requireNotNull(expected))}
                if(Build.VERSION.SDK_INT>=26 && !host.packageManager.canRequestPackageInstalls()){
                    messageKey="Разрешите установку и нажмите «Установить обновление» ещё раз."
                    host.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,Uri.parse("package:"+host.packageName)))
                }else {
                    val uri=FileProvider.getUriForFile(host,host.packageName+".updates",file)
                    host.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri,"application/vnd.android.package-archive")
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
                }
            }catch(_:Exception){messageKey="Не удалось проверить APK или открыть установщик."}
            finally{busy=false}
        }
    }
}
