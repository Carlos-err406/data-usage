package org.datausage.android

import android.Manifest
import android.app.Activity
import android.app.Notification
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.os.SystemClock
import android.provider.Settings
import android.view.View
import android.view.WindowInsets
import android.widget.Button
import android.widget.TextView
import android.widget.Toast

class MainActivity : Activity() {
    private lateinit var monitor: UsageMonitor
    private var pinAfterPermission = false
    private val listener: (UsageSnapshot) -> Unit = { render(it) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)
        monitor = UsageMonitor.get(this)
        pinAfterPermission = savedInstanceState?.getBoolean("pinAfterPermission") ?: false
        val content = findViewById<View>(R.id.content)
        val padding = content.paddingTop
        findViewById<View>(R.id.root).setOnApplyWindowInsetsListener { _, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            content.setPadding(padding + bars.left, padding + bars.top, padding + bars.right, padding + bars.bottom)
            insets
        }
        findViewById<Button>(R.id.usage_access).setOnClickListener {
            openSettings(Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS, Uri.parse("package:$packageName")))
        }
        findViewById<Button>(R.id.promotion).setOnClickListener {
            openSettings(Intent(Settings.ACTION_APP_NOTIFICATION_PROMOTION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, packageName))
        }
        findViewById<Button>(R.id.notifications).setOnClickListener {
            openSettings(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, packageName))
        }
        findViewById<Button>(R.id.pin).setOnClickListener {
            if (MonitoringService.running) MonitoringService.unpin(this) else pin()
            render(monitor.snapshot)
        }
    }

    override fun onStart() {
        super.onStart()
        MonitoringPreferences(this).reconcileUserStop(this)
        monitor.subscribe(listener)
        monitor.refreshTotals()
    }
    override fun onStop() {
        monitor.unsubscribe(listener)
        super.onStop()
    }
    override fun onSaveInstanceState(outState: Bundle) {
        outState.putBoolean("pinAfterPermission", pinAfterPermission)
        super.onSaveInstanceState(outState)
    }

    private fun pin() {
        if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            pinAfterPermission = true
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
            return
        }
        if (!LiveNotification.allowed(this)) {
            openSettings(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, packageName))
            return
        }
        try { MonitoringService.pin(this) }
        catch (_: RuntimeException) { Toast.makeText(this, R.string.pin_error, Toast.LENGTH_LONG).show() }
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == 1) {
            val shouldPin = pinAfterPermission
            pinAfterPermission = false
            if (shouldPin && grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED) pin()
            render(monitor.snapshot)
        }
    }

    private fun openSettings(intent: Intent) {
        try { startActivity(intent) }
        catch (_: ActivityNotFoundException) { startActivity(Intent(Settings.ACTION_SETTINGS)) }
    }

    private fun render(snapshot: UsageSnapshot) {
        val fresh = SystemClock.elapsedRealtime() - snapshot.sampledElapsed in 0..30_000
        val rate = snapshot.rate?.takeIf { fresh }
        fun metric(id: Int, label: Int, value: String) {
            findViewById<TextView>(id).apply {
                text = value
                contentDescription = getString(R.string.value_description, getString(label), value)
            }
        }
        metric(R.id.download, R.string.download, rate?.let { "${formatBytes(it.rx)}/s" } ?: getString(R.string.pending))
        metric(R.id.upload, R.string.upload, rate?.let { "${formatBytes(it.tx)}/s" } ?: getString(R.string.pending))
        val access = hasUsageAccess(this)
        val totals = snapshot.totals?.takeIf { it.day == dayStart(System.currentTimeMillis()) && access }
        metric(R.id.mobile, R.string.mobile, totals?.let { formatBytes(it.mobile.toDouble()) } ?: getString(R.string.pending))
        metric(R.id.wifi, R.string.wifi, totals?.let { formatBytes(it.wifi.toDouble()) } ?: getString(R.string.pending))
        findViewById<TextView>(R.id.speed_time).text = if (rate == null) getString(R.string.speed_waiting)
            else getString(R.string.speed_updated, clockTime(snapshot.sampledAt))
        findViewById<TextView>(R.id.totals_time).text = when {
            !access -> getString(R.string.usage_explanation)
            snapshot.totalsFailed -> getString(R.string.totals_error)
            totals == null -> getString(R.string.totals_loading)
            else -> getString(R.string.totals_updated, clockTime(totals.readAt))
        }
        findViewById<View>(R.id.usage_access).visibility = if (!access || snapshot.totalsFailed) View.VISIBLE else View.GONE
        val pinned = MonitoringService.running && MonitoringPreferences(this).pinned
        findViewById<TextView>(R.id.status).setText(if (pinned) R.string.pinned else R.string.unpinned)
        findViewById<Button>(R.id.pin).setText(when {
            pinned -> R.string.unpin
            MonitoringPreferences(this).pinned -> R.string.resume
            else -> R.string.pin
        })
        val manager = LiveNotification.manager(this)
        val promoted = manager.activeNotifications.any { it.id == LiveNotification.ID && it.notification.flags and Notification.FLAG_PROMOTED_ONGOING != 0 }
        val allowed = manager.canPostPromotedNotifications()
        findViewById<TextView>(R.id.promotion_status).setText(when {
            promoted -> R.string.promoted
            allowed -> R.string.promotion_available
            else -> R.string.promotion_off
        })
        findViewById<View>(R.id.promotion).visibility = if (promoted) View.GONE else View.VISIBLE
        findViewById<View>(R.id.notifications).visibility = if (LiveNotification.allowed(this)) View.GONE else View.VISIBLE
    }
}
