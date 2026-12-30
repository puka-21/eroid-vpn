package com.eroid.vpn
import com.eroid.vpn.service.EroidVpnService
import com.eroid.vpn.core.*
import com.eroid.vpn.model.*
import org.junit.Test
import org.junit.Assert.*
class ConnectionTest {
    @Test fun previousAndNext(){
        assertEquals(2,EroidVpnService.cycle(0,-1,3))
        assertEquals(0,EroidVpnService.cycle(2,1,3))
        assertEquals(0,EroidVpnService.cycle(0,1,1))
    }
    @Test fun compatibleDefaultsAndSeparatePorts(){
        assertFalse(CoreConfig().batterySaver)
        val session=ProxySession.create()
        assertNotEquals(session.port,Probe(session.port).port)
        assertTrue(com.eroid.vpn.ui.theme.getThemeColors(AppTheme.GLASS).glass)
    }
    @Test fun rejectsOtherResponses(){
        val q=byteArrayOf(1,2,1,0,0,1,0,0,0,0,0,0,0,0,1,0,1)
        val a=(q+byteArrayOf(0xc0.toByte(),12,0,1,0,1,0,0,0,60,0,4,192.toByte(),0,2,1)).also{it[2]=0x81.toByte();it[7]=1}
        assertTrue(NetworkCheck.valid(a,q))
        a[0]=0
        assertFalse(NetworkCheck.valid(a,q))
        assertFalse(NetworkCheck.valid(a.copyOf(2),q))
    }
}
