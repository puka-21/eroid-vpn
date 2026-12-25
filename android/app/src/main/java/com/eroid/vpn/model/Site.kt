package com.eroid.vpn.model

import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

// Only a hostname is stored. Paths, query strings and fragments never enter settings.
fun normalizeSite(input: String): String? {
    val value = input.trim().removePrefix("*.").removePrefix(".")
    if (value.isEmpty() || value.any { it.isWhitespace() || it == '\\' }) return null
    val url = (if ("://" in value) value else "https://$value").toHttpUrlOrNull() ?: return null
    if (url.username.isNotEmpty() || url.password.isNotEmpty()) return null
    val host = url.host.removeSuffix(".")
    val labels = host.split('.')
    if (host.length > 253 || labels.size < 2 || labels.last().all { it.isDigit() }) return null
    if (labels.any { it.length !in 1..63 || it.startsWith('-') || it.endsWith('-') ||
            it.any { ch -> ch !in 'a'..'z' && ch !in '0'..'9' && ch != '-' } }) return null
    return host
}
