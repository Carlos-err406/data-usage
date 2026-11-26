@file:Suppress("DEPRECATION")

package org.datausage.android

import android.app.Notification
import android.content.Intent
import android.os.SystemClock
import android.test.InstrumentationTestCase
import android.widget.TextView
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** Uses the public UI/service entry points. Run with notifications allowed on the test device. */
class DeviceTest : InstrumentationTestCase() {
    private val context get() = instrumentation.targetContext

    fun testNotificationIsPromotableAndOpensDashboard() {
        val notification = LiveNotification.build(context, UsageSnapshot(
            Rate(1_200_000.0, 340_000.0), System.currentTimeMillis(), SystemClock.elapsedRealtime(),
            DailyTotals(420_000_000, 2_600_000_000, dayStart(System.currentTimeMillis()), System.currentTimeMillis()), true,
        ))
        assertTrue(notification.hasPromotableCharacteristics())
        assertTrue(notification.flags and Notification.FLAG_ONGOING_EVENT != 0)
        assertTrue(notification.flags and Notification.FLAG_ONLY_ALERT_ONCE != 0)
        assertNotNull(notification.contentIntent)
        assertNotNull(notification.deleteIntent)
        assertEquals("Unpin", notification.actions.single().title.toString())
        assertTrue(notification.extras.getCharSequence(Notification.EXTRA_TEXT).toString().contains("420"))
        assertEquals("420MB", notification.extras.getCharSequence("android.shortCriticalText").toString())
        assertEquals(notification.extras.getCharSequence(Notification.EXTRA_TEXT).toString(),
            notification.extras.getCharSequence(Notification.EXTRA_BIG_TEXT).toString())
    }

    fun testChipUsesOnlyAvailableCurrentDayMobileTotals() {
        val now = System.currentTimeMillis()
        val snapshot = UsageSnapshot(totals = DailyTotals(1_200_000_000, 900_000_000, dayStart(now), now), access = true)
        fun chip(value: UsageSnapshot, resume: Boolean = false) =
            LiveNotification.build(context, value, resume).extras.getCharSequence("android.shortCriticalText").toString()
        // A daily total does not depend on a fresh speed sample or a lit screen.
        assertEquals("1.2GB", chip(snapshot))
        assertEquals("", chip(snapshot.copy(access = false)))
        assertEquals("", chip(snapshot.copy(totalsFailed = true)))
        assertEquals("", chip(snapshot.copy(totals = null)))
        assertEquals("", chip(snapshot.copy(totals = snapshot.totals!!.copy(day = dayStart(now) - 86_400_000))))
        assertEquals("", chip(snapshot, resume = true))
        assertEquals("0B", chip(snapshot.copy(totals = snapshot.totals!!.copy(mobile = 0))))
    }

    fun testDashboardShowsUnavailableTotalsWithoutAccess() {
        val activity = instrumentation.startActivitySync(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        try {
            instrumentation.waitForIdleSync()
            if (!hasUsageAccess(context)) {
                instrumentation.runOnMainSync {
                    assertEquals("—", activity.findViewById<TextView>(R.id.mobile).text.toString())
                    assertTrue(activity.findViewById<TextView>(R.id.totals_time).text.contains("Usage Access"))
                }
            }
        } finally { instrumentation.runOnMainSync { activity.finish() } }
    }

    fun testPinIsIdempotentAndUnpinCannotBeReposted() {
        val activity = instrumentation.startActivitySync(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        try {
            assertTrue("Allow notifications before device tests", LiveNotification.allowed(context))
            instrumentation.runOnMainSync { MonitoringService.pin(context); MonitoringService.pin(context) }
            await { MonitoringService.running }
            await { LiveNotification.manager(context).activeNotifications.count { it.id == LiveNotification.ID } == 1 }
            instrumentation.runOnMainSync { MonitoringService.unpin(context) }
            await { !MonitoringService.running }
            SystemClock.sleep(3_000)
            assertFalse("Unpin must clear persisted session intent", MonitoringPreferences(context).pinned)
            assertFalse("No notification may reappear after Unpin", LiveNotification.manager(context).activeNotifications.any { it.id == LiveNotification.ID })
            // Boot cannot revive an explicitly ended session.
            instrumentation.runOnMainSync { BootReceiver().onReceive(context, Intent(Intent.ACTION_BOOT_COMPLETED)) }
            assertFalse(MonitoringPreferences(context).pinned)
        } finally {
            instrumentation.runOnMainSync { MonitoringService.unpin(context); activity.finish() }
        }
    }

    fun testMonitorPublishesRealCounterSample() {
        val latch = CountDownLatch(1)
        val listener: (UsageSnapshot) -> Unit = { if (it.rate != null) latch.countDown() }
        instrumentation.runOnMainSync { UsageMonitor.get(context).subscribe(listener) }
        try { assertTrue("A second real counter sample should produce a rate", latch.await(8, TimeUnit.SECONDS)) }
        finally { instrumentation.runOnMainSync { UsageMonitor.get(context).unsubscribe(listener) } }
    }

    fun testTotalsMatchCurrentPermissionState() {
        val granted = hasUsageAccess(context)
        val latch = CountDownLatch(1)
        var received: UsageSnapshot? = null
        val listener: (UsageSnapshot) -> Unit = {
            if (it.access == granted && (!granted || it.totals != null || it.totalsFailed)) {
                received = it
                latch.countDown()
            }
        }
        instrumentation.runOnMainSync {
            UsageMonitor.get(context).subscribe(listener)
            UsageMonitor.get(context).refreshTotals()
        }
        try {
            assertTrue("Permission state and totals should resolve", latch.await(15, TimeUnit.SECONDS))
            if (granted) {
                assertNotNull("Granted access should query actual OS totals", received?.totals)
                assertEquals(dayStart(System.currentTimeMillis()), received!!.totals!!.day)
            } else {
                assertNull(received?.totals)
                assertFalse(received!!.totalsFailed)
            }
        } finally { instrumentation.runOnMainSync { UsageMonitor.get(context).unsubscribe(listener) } }
    }

    private fun await(condition: () -> Boolean) {
        val until = SystemClock.elapsedRealtime() + 8_000
        while (!condition() && SystemClock.elapsedRealtime() < until) SystemClock.sleep(100)
        assertTrue(condition())
    }
}
