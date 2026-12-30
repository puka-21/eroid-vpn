package com.eroid.vpn.core
import com.eroid.vpn.tr

import java.io.DataInputStream
import java.io.DataOutputStream
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetSocketAddress
import java.net.Socket
import java.security.SecureRandom

/** Use only the authenticated check-in. Never retry a failed test on the default network. */
internal object NetworkCheck {
    private const val TIMEOUT=4000
    private val dns=byteArrayOf(1,1,1,1,0,53)
    private val header=byteArrayOf(0,0,0,1)+dns
    internal fun valid(response:ByteArray, question:ByteArray):Boolean =
        response.size>=question.size+12 && question.size>=12 &&
        response[0]==question[0] && response[1]==question[1] &&
        response[2].toInt() and 128 !=0 && response[3].toInt() and 15 ==0 &&
        response[4]==0.toByte() && response[5]==1.toByte() &&
        (response[6]!=0.toByte() || response[7]!=0.toByte()) &&
        (12 until question.size).all{response[it]==question[it]}

    private fun time(probe:Probe,udp:Boolean):Long?=runCatching {
        val started=System.nanoTime()
        Socket().use { socket ->
            socket.soTimeout=TIMEOUT
            socket.connect(InetSocketAddress("127.0.0.1",probe.port),TIMEOUT)
            val input=DataInputStream(socket.getInputStream())
            val output=DataOutputStream(socket.getOutputStream())
            output.write(byteArrayOf(5,1,2))
            check(input.readUnsignedShort()==0x0502)
            val secret=probe.secret.toByteArray()
            output.write(byteArrayOf(1,5)+"eroid".toByteArray()+secret.size.toByte()+secret)
            check(input.readUnsignedShort()==0x0100)
            output.write(if(udp) byteArrayOf(5,3,0,1)+ByteArray(6) else byteArrayOf(5,1,0,1)+dns)
            val reply=ByteArray(10).also{input.readFully(it)}
            check(reply.take(4)==byteArrayOf(5,0,0,1).toList())
            val q=ByteArray(2).also{SecureRandom().nextBytes(it)}+byteArrayOf(1,0,0,1,0,0,0,0,0,0,7)+
                "example".toByteArray()+byteArrayOf(3)+"com".toByteArray()+byteArrayOf(0,0,1,0,1)
            val answer=if(udp){
                val addr=reply.copyOfRange(4,8)
                check(addr.contentEquals(byteArrayOf(127,0,0,1))||addr.contentEquals(ByteArray(4)))
                val port=(reply[8].toInt() and 255)*256+(reply[9].toInt() and 255)
                DatagramSocket(InetSocketAddress("127.0.0.1",0)).use { client ->
                    client.soTimeout=TIMEOUT
                    val target=InetSocketAddress("127.0.0.1",port)
                    client.connect(target)
                    val packet=header+q
                    client.send(DatagramPacket(packet,packet.size,target))
                    val incoming=DatagramPacket(ByteArray(4096),4096)
                    client.receive(incoming)
                    check(incoming.length>10 && incoming.data.copyOfRange(0,10).contentEquals(header))
                    incoming.data.copyOfRange(10,incoming.length)
                }
            } else {
                output.writeShort(q.size)
                output.write(q)
                val size=input.readUnsignedShort()
                check(size in 12..4096)
                ByteArray(size).also{input.readFully(it)}
            }
            check(valid(answer,q))
        }
        ((System.nanoTime()-started)/1000000).coerceAtLeast(1)
    }.getOrNull()

    fun diagnose(probe:Probe):String {
        val tcp=time(probe,false)
        val udp=time(probe,true)
        val tls=probe.latency()
        fun show(ms:Long?)=ms?.let{tr("{0} мс", it)}?:tr("нет ответа")
        val dnsResult=if(tcp!=null || udp!=null)tr("получен ответ") else tr("не подтверждён")
        return "TCP · ${show(tcp)}\nUDP · ${show(udp)}\nDNS · $dnsResult\nTLS / HTTPS · ${show(tls)}"
    }
}
