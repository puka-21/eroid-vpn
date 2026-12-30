package com.eroid.vpn

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.os.Build
import com.eroid.vpn.service.EroidVpnService
import kotlinx.coroutines.*
import java.io.File


class EroidApplication : Application() {

    companion object {
        const val CHANNEL_ID = "eroid_vpn_channel"
        lateinit var instance: EroidApplication
            private set
    }

    override fun onCreate() {
        super.onCreate()
        instance = this
        Languages.initialize(this)
        // Remove obsolete packaged datasets left by earlier installs.
        listOf("geoip-ru.srs","geosite-category-ru.srs").forEach { File(filesDir,"rules/$it").delete() }
        CoroutineScope(SupervisorJob() + Dispatchers.Main).launch {
            kotlinx.coroutines.flow.combine(EroidVpnService.status,Languages.revisions){ state,_->state }.collect { state -> runCatching { VpnWidget.update(this@EroidApplication, state) } }
        }
    }

    override fun onConfigurationChanged(newConfig: android.content.res.Configuration) {
        super.onConfigurationChanged(newConfig)
        Languages.refresh(this)
    }

    fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                getString(R.string.channel_name),
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = tr("Уведомления о состоянии VPN")
                setShowBadge(false)
            }
            val manager = getSystemService(NotificationManager::class.java)
            manager.createNotificationChannel(channel)
        }
    }
}
