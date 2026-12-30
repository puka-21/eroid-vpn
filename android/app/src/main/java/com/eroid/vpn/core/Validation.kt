package com.eroid.vpn.core

import com.eroid.vpn.model.*

fun validDnsAddress(value: String): Boolean {
    val octets = value.split('.')
    return octets.size == 4 && octets.all { part ->
        part.length in 1..3 && part.all { it in '0'..'9' } &&
            part.toInt() in 0..255 && part.toInt().toString() == part
    } && octets.first().toInt() in 1..223 && octets.first() != "127"
}

fun supportedNode(node: Node): Boolean {
    if (node.port !in 1..65535 || node.address.length !in 1..253 ||
        node.address.any { it.isWhitespace() || it.isISOControl() } || node.address == "0.0.0.0") return false
    return when (node.type) {
        NodeType.VLESS -> node.vless?.let {
            it.uuid.isNotBlank() && (it.security == "tls" ||
                it.security == "reality" && !it.pbk.isNullOrBlank())
        } == true
        NodeType.TROJAN -> !node.trojan?.password.isNullOrBlank()
        NodeType.WIREGUARD -> node.wireguard?.let { it.privateKey.isNotBlank() && it.peerPublicKey.isNotBlank() } == true
        NodeType.UNKNOWN -> false
        else -> !node.extra.isNullOrBlank() && node.extra.length <= 65536
    }
}
