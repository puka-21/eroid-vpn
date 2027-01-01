package com.eroid.vpn.core
import com.eroid.vpn.tr

import android.app.*
import android.app.job.*
import android.content.*
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import com.eroid.vpn.MainActivity
import com.eroid.vpn.R
import com.eroid.vpn.model.*
import kotlinx.coroutines.*

internal fun expiryKey(url: String, expires: Long): String =
    ReleaseSignature.sha(url.byteInputStream()) + "-" + expires

object TrafficHistory {
    private fun prefs(context: Context) = context.getSharedPreferences("volume",0)
    private fun today() = System.currentTimeMillis() / 86400000L
    @Synchronized fun add(context: Context, down: Long, up: Long) {
        if (down <= 0L && up <= 0L) return
        val p = prefs(context)
        val day = today()
        val edit = p.edit()
        p.all.keys.filter { it.drop(1).toLongOrNull() !in (day-29)..day }.forEach { edit.remove(it) }
        edit.putLong("d$day",p.getLong("d$day",0L) + down.coerceAtLeast(0))
            .putLong("u$day",p.getLong("u$day",0L) + up.coerceAtLeast(0)).apply()
    }
    fun totals(context: Context): List<Pair<Long,Long>> {
        val p = prefs(context)
        val day = today()
        return listOf(1,7,30).map { days ->
            val range = day-days+1..day
            range.sumOf { p.getLong("d$it",0L) } to range.sumOf { p.getLong("u$it",0L) }
        }
    }
    @Synchronized fun reset(context: Context) = prefs(context).edit().clear().apply()
}

fun usageGranted(context: Context): Boolean = runCatching {
    val ops = context.getSystemService(AppOpsManager::class.java)
    @Suppress("DEPRECATION")
    ops.checkOpNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS,android.os.Process.myUid(),context.packageName) == AppOpsManager.MODE_ALLOWED
}.getOrDefault(false)

internal fun reminderDay(seconds: Long): Int? =
    listOf(0,1,3,7).firstOrNull { seconds <= it * 86400L }

class ExpiryJob : JobService() {
    private var task: Job? = null
    override fun onStartJob(params: JobParameters): Boolean {
        task = CoroutineScope(Dispatchers.IO).launch {
            try { checkDates(applicationContext,PreferencesManager(applicationContext).loadSettings()) }
            finally { if (isActive) jobFinished(params,false) }
        }
        return true
    }
    override fun onStopJob(params: JobParameters): Boolean { task?.cancel(); return true }

    companion object {
        private const val JOB = 1602
        fun schedule(context: Context, enabled: Boolean) {
            val scheduler = context.getSystemService(JobScheduler::class.java)
            if (!enabled) scheduler.cancel(JOB)
            else if (scheduler.getPendingJob(JOB) == null) {
                scheduler.schedule(JobInfo.Builder(JOB,ComponentName(context,ExpiryJob::class.java))
                    .setPeriodic(12*3600_000L).build())
            }
        }
        @Suppress("MissingPermission")
        @Synchronized fun checkDates(context: Context, settings: AppSettings) {
            val manager = NotificationManagerCompat.from(context)
            if (!settings.reminders || !manager.areNotificationsEnabled()) return
            val store = context.getSharedPreferences("expiration",0)
            val edit = store.edit().clear()
            if (Build.VERSION.SDK_INT >= 26) manager.createNotificationChannel(
                NotificationChannel("expiry",tr("Срок подписки"),NotificationManager.IMPORTANCE_DEFAULT))
            val intent = PendingIntent.getActivity(context, JOB, Intent(context, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            settings.subscriptions.forEachIndexed { index, p ->
                val expiry = p.usage?.expires ?: return@forEachIndexed
                val days = reminderDay(expiry - System.currentTimeMillis()/1000) ?: return@forEachIndexed
                val key = expiryKey(p.url, expiry)
                val previous = store.getInt(key,Int.MAX_VALUE)
                if (days < previous) {
                    val text = if (days==0) tr("Срок истёк") else tr("До окончания не более {0} дн.", days)
                    val message = NotificationCompat.Builder(context,"expiry")
                        .setSmallIcon(R.drawable.ic_vpn).setContentTitle(tr("EROID VPN · Подписка №{0}", index+1))
                        .setContentText(text).setContentIntent(intent).setAutoCancel(true).build()
                    manager.notify(key, JOB, message)
                }
                edit.putInt(key,minOf(days,previous))
            }
            edit.apply()
        }
    }
}
