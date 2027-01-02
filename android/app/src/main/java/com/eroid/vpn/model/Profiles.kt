package com.eroid.vpn.model
import com.eroid.vpn.tr

import java.io.Serializable
import java.security.MessageDigest
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

// Bind to the actual profile, never a volatile list position. Latency is not part of identity.
fun Node.key(): String {
    val value = listOf(name, address, port, type, rawUri, vless, wireguard, trojan).joinToString("\u0000") + extra.orEmpty() + (trojanTransport?.let { "\u0000$it" } ?: "")
    return MessageDigest.getInstance("SHA-256").digest(value.toByteArray()).joinToString("") {
        (it.toInt() and 255).toString(16).padStart(2, '0')
    }
}

data class Quota(val left: Long?, val expires: Long?) : Serializable {
    companion object {
        fun parse(header: String?): Quota? {
            val fields = header?.split(';')?.mapNotNull { item ->
                val key = item.substringBefore('=').trim().lowercase()
                val value = item.substringAfter('=', "").trim().toLongOrNull()?.takeIf { it >= 0 }
                value?.let { key to it }
            }?.toMap() ?: return null
            val left = fields["total"]?.takeIf { it > 0 }?.let {
                val up = fields["upload"] ?: return@let null
                val down = fields["download"] ?: return@let null
                ((it - up).coerceAtLeast(0) - down).coerceAtLeast(0)
            }
            val expires = fields["expire"]?.takeIf { it in 1L..253402300799L }
            return if (left == null && expires == null) null else Quota(left, expires)
        }
    }
    fun label(): String = listOfNotNull(left?.let {
        if (it >= 1073741824) tr("Осталось %.1f ГиБ").format(it / 1073741824.0)
        else tr("Осталось %.1f МиБ").format(it / 1048576.0)
    }, expires?.let { tr("до ") + SimpleDateFormat(if(com.eroid.vpn.Languages.english)"yyyy-MM-dd" else "dd.MM.yyyy", Locale.ROOT).format(Date(it * 1000)) }).joinToString(" · ")
}
