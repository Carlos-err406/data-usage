package org.datausage.android

import android.annotation.SuppressLint
import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.app.ForegroundServiceStartNotAllowedException
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.os.IBinder

// Persist a stop before the service exits, including during process teardown.
@SuppressLint("ApplySharedPref")
class MonitoringPreferences(context: Context) {
    private val preferences = context.getSharedPreferences("monitoring", Context.MODE_PRIVATE)
    val pinned: Boolean get() = preferences.getBoolean("pinned", false)
    fun pin() { preferences.edit().putBoolean("pinned", true).putLong("pinnedAt", System.currentTimeMillis()).commit() }
    fun unpin() { preferences.edit().putBoolean("pinned", false).commit() }

    fun reconcileUserStop(context: Context) {
        if (!pinned) return
        val since = preferences.getLong("pinnedAt", Long.MAX_VALUE)
        val exits = context.getSystemService(ActivityManager::class.java).getHistoricalProcessExitReasons(null, 0, 8)
        if (exits.any { it.timestamp >= since && it.reason == ApplicationExitInfo.REASON_USER_REQUESTED }) unpin()
    }
}

class MonitoringService : Service() {
    companion object {
        var running = false
            private set

        fun pin(context: Context) {
            check(LiveNotification.allowed(context)) { "Notifications are disabled" }
            MonitoringPreferences(context).pin()
            try { context.startForegroundService(Intent(context, MonitoringService::class.java)) }
            catch (error: RuntimeException) { MonitoringPreferences(context).unpin(); throw error }
        }

        fun unpin(context: Context) {
            MonitoringPreferences(context).unpin()
            context.stopService(Intent(context, MonitoringService::class.java))
            LiveNotification.cancel(context)
        }
    }

    private lateinit var monitor: UsageMonitor
    private var subscribed = false
    private var lastContent: String? = null
    private val listener: (UsageSnapshot) -> Unit = { snapshot ->
        if (MonitoringPreferences(this).pinned && LiveNotification.allowed(this)) {
            val notification = LiveNotification.build(this, snapshot)
            val key = notification.extras.getCharSequence("android.title").toString() +
                notification.extras.getCharSequence("android.bigText").toString() +
                notification.extras.getString("android.shortCriticalText")
            if (key != lastContent) {
                LiveNotification.manager(this).notify(LiveNotification.ID, notification)
                lastContent = key
            }
        } else {
            MonitoringPreferences(this).unpin()
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
        }
    }
    private val screenChanges = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            // Rebuild immediately when the screen turns off so an old speed is labelled a sample.
            listener(monitor.snapshot)
        }
    }

    override fun onCreate() {
        super.onCreate()
        monitor = UsageMonitor.get(this)
        registerReceiver(screenChanges, IntentFilter().apply {
            addAction(Intent.ACTION_SCREEN_OFF)
            addAction(Intent.ACTION_SCREEN_ON)
        }, RECEIVER_NOT_EXPORTED)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val settings = MonitoringPreferences(this)
        settings.reconcileUserStop(this)
        if (!settings.pinned || !LiveNotification.allowed(this)) {
            settings.unpin()
            stopSelf()
            return START_NOT_STICKY
        }
        startForeground(LiveNotification.ID, LiveNotification.build(this, monitor.snapshot), ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        running = true
        if (!subscribed) {
            subscribed = true
            monitor.subscribe(listener)
        }
        return START_STICKY
    }

    override fun onDestroy() {
        if (subscribed) monitor.unsubscribe(listener)
        unregisterReceiver(screenChanges)
        running = false
        super.onDestroy()
    }
    override fun onBind(intent: Intent?): IBinder? = null
}

class UnpinReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) { MonitoringService.unpin(context) }
}

class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED) return
        val settings = MonitoringPreferences(context)
        settings.reconcileUserStop(context)
        if (!settings.pinned) return
        if (!LiveNotification.allowed(context)) { settings.unpin(); return }
        try {
            context.startForegroundService(Intent(context, MonitoringService::class.java))
        } catch (_: ForegroundServiceStartNotAllowedException) {
            LiveNotification.manager(context).notify(LiveNotification.ID, LiveNotification.build(context, UsageSnapshot(), resume = true))
        } catch (_: SecurityException) {
            LiveNotification.manager(context).notify(LiveNotification.ID, LiveNotification.build(context, UsageSnapshot(), resume = true))
        }
    }
}
