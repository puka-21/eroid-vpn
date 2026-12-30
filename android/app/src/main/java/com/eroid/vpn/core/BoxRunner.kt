package com.eroid.vpn.core
import com.eroid.vpn.tr

import android.content.Context
import android.util.Log
import io.nekohasekai.libbox.*
import java.io.File

class BoxRunner(private val context: Context) {

    companion object {
        @Volatile
        private var isSetupDone = false
    }

    private var client: CommandClient? = null
    private var commandServer: CommandServer? = null

    private fun ensureSetup() {
        if (!isSetupDone) {
            synchronized(BoxRunner::class.java) {
                if (!isSetupDone) {
                    val baseDir = context.filesDir
                    val workingDir = File(baseDir, "working").apply { mkdirs() }
                    val tempDir = File(context.cacheDir, "temp").apply { mkdirs() }

                    val options = SetupOptions().apply {
                        basePath = baseDir.absolutePath
                        workingPath = workingDir.absolutePath
                        tempPath = tempDir.absolutePath
                    }
                    Libbox.setup(options)
                    isSetupDone = true
                }
            }
        }
    }

    fun start(configJson: String, platformInterface: PlatformInterface, countTraffic: Boolean = true, saver:Boolean=false, rates: (Pair<Long,Long>?) -> Unit, onStopped: () -> Unit): Boolean {

        return try {
            ensureSetup()

            emitLog(tr("[EROID] Проверка конфигурации через Libbox..."))
            Libbox.checkConfig(configJson)

            val handler = object : CommandServerHandler {
                override fun serviceReload() {
                    emitLog(tr("[SingBox] Перезагрузка сервиса..."))
                }

                override fun serviceStop() {
                    emitLog(tr("[SingBox] Сервис остановлен."))
                    onStopped()
                }

                override fun writeDebugMessage(message: String?) {}

                override fun getSystemProxyStatus(): SystemProxyStatus? = null
                override fun setSystemProxyEnabled(enabled: Boolean) {}
                override fun connectSSHAgent(): Int = 0
                override fun triggerNativeCrash() {}
            }

            emitLog(tr("[EROID] Инициализация ядра Sing-Box 1.14 через libbox.aar..."))

            val server = Libbox.newCommandServer(handler, platformInterface)
            commandServer = server
            server.start()
            server.startOrReloadService(configJson, OverrideOptions())


            // Subscribe to aggregate counters only. No domains, logs or per-flow data.
            runCatching {
                val options = CommandClientOptions().apply {
                    addCommand(Libbox.CommandStatus)
                    statusInterval = if(saver) 5_000_000_000L else 1_000_000_000L
                }
                val handler = object : CommandClientHandler {
                    private var down=0L
                private var up=0L
                override fun writeStatus(status: StatusMessage?) {
                    if(countTraffic && status?.trafficAvailable == true) {
                        TrafficHistory.add(context,status.downlinkTotal-down,status.uplinkTotal-up)
                        down=status.downlinkTotal
                        up=status.uplinkTotal
                    }
                        rates(if (status?.trafficAvailable == true) status.downlink to status.uplink else null)
                    }
                    override fun disconnected(message: String?) { rates(null) }
                    override fun connected() {}
                    override fun clearLogs() {}
                    override fun initializeClashMode(modes: StringIterator?, currentMode: String?) {}
                    override fun setDefaultLogLevel(level: Int) {}
                    override fun updateClashMode(mode: String?) {}
                    override fun writeConnectionEvents(events: ConnectionEvents?) {}
                    override fun writeDNSQuery(query: DnsQuery?) {}
                    override fun writeGroups(groups: OutboundGroupIterator?) {}
                    override fun writeLogs(iterator: LogIterator?) {}
                    override fun writeOutbounds(outbounds: OutboundGroupItemIterator?) {}
                }
                client = Libbox.newCommandClient(handler, options)
                client?.connect()
            }
            emitLog(tr("[EROID] Туннель Sing-Box успешно запущен!"))
            true
        } catch (e: Exception) {
            emitLog(tr("Ядро отклонило конфигурацию или не смогло создать туннель."))
            false
        }
    }

    private fun emitLog(msg: String) {
        com.eroid.vpn.service.EroidVpnService.log(msg)
    }

    fun resetNetwork() { runCatching { commandServer?.resetNetwork() } }

    suspend fun stop() {
        runCatching { client?.disconnect() }
        client = null
        val server = commandServer
        commandServer = null
        runCatching { server?.closeService() }.onFailure { Log.w("BoxRunner", "closeService", it) }
        runCatching { server?.close() }.onFailure { Log.w("BoxRunner", "close", it) }
        emitLog(tr("[EROID] Sing-Box остановлен."))
    }
}
