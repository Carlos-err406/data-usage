package org.datausage.android

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.os.PowerManager
import android.os.SystemClock
import java.text.DateFormat
import java.util.Date

fun clockTime(time: Long): String = if (time == 0L) "—" else DateFormat.getTimeInstance(DateFormat.MEDIUM).format(Date(time))

object LiveNotification {
    const val ID = 1
    private const val CHANNEL = "live_usage"
    private var channelCreated = false

    fun manager(context: Context): NotificationManager = context.getSystemService(NotificationManager::class.java)

    fun ensureChannel(context: Context) {
        if (channelCreated) return
        manager(context).createNotificationChannel(NotificationChannel(
            CHANNEL, context.getString(R.string.channel), NotificationManager.IMPORTANCE_LOW,
        ).apply { setShowBadge(false); setSound(null, null); enableVibration(false) })
        channelCreated = true
    }

    fun allowed(context: Context): Boolean {
        ensureChannel(context)
        return manager(context).areNotificationsEnabled() && manager(context).getNotificationChannel(CHANNEL).importance != NotificationManager.IMPORTANCE_NONE
    }

    fun build(context: Context, snapshot: UsageSnapshot, resume: Boolean = false): Notification {
        ensureChannel(context)
        val open = PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val unpin = PendingIntent.getBroadcast(context, 0, Intent(context, UnpinReceiver::class.java), PendingIntent.FLAG_IMMUTABLE)
        val fresh = SystemClock.elapsedRealtime() - snapshot.sampledElapsed in 0..30_000
        val rate = snapshot.rate?.takeIf { fresh }
        val speed = rate?.let {
            context.getString(R.string.notification_speed, formatBytes(it.rx), formatBytes(it.tx))
        } ?: context.getString(R.string.notification_waiting)
        val interactive = context.getSystemService(PowerManager::class.java).isInteractive
        val title = when {
            resume -> context.getString(R.string.resume_message)
            !interactive -> context.getString(R.string.notification_last_sample, speed)
            else -> speed
        }
        val totals = snapshot.totals?.takeIf { it.day == dayStart(System.currentTimeMillis()) }?.let {
            context.getString(R.string.notification_totals, formatBytes(it.mobile.toDouble()), formatBytes(it.wifi.toDouble()))
        } ?: context.getString(when {
            !snapshot.access -> R.string.notification_no_totals
            snapshot.totalsFailed -> R.string.notification_totals_error
            else -> R.string.notification_totals_loading
        })
        val times = context.getString(R.string.notification_times, clockTime(snapshot.sampledAt), clockTime(snapshot.totals?.readAt ?: 0))
        val chipRate = snapshot.chipRate?.takeIf { fresh && interactive && !resume }
        val chipText = when {
            chipRate == null -> ""
            chipRate.rx == 0.0 && chipRate.tx == 0.0 -> context.getString(R.string.chip_idle)
            else -> formatChipRate(chipRate.rx)
        }
        return Notification.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_usage)
            .setColor(context.getColor(R.color.accent))
            .setContentTitle(title)
            .setContentText(totals)
            .setStyle(Notification.BigTextStyle().bigText("$totals\n$times\n${context.getString(R.string.chip_explanation)}"))
            .setSubText(context.getString(R.string.app_name))
            .setShowWhen(false)
            .setShortCriticalText(chipText)
            .setOngoing(!resume)
            .setOnlyAlertOnce(true)
            .setContentIntent(open)
            .setDeleteIntent(unpin)
            .addAction(Notification.Action.Builder(null, context.getString(R.string.unpin), unpin).build())
            .addExtras(Bundle().apply { putBoolean("android.requestPromotedOngoing", !resume) })
            .build()
    }

    fun cancel(context: Context) { manager(context).cancel(ID) }
}
