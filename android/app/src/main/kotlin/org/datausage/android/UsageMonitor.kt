package org.datausage.android

import android.annotation.SuppressLint
import android.app.AppOpsManager
import android.app.usage.NetworkStatsManager
import android.content.Context
import android.net.ConnectivityManager
import android.net.TrafficStats
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.Process
import android.os.SystemClock
import java.util.concurrent.Executors

@Suppress("DEPRECATION")
fun hasUsageAccess(context: Context): Boolean =
    context.getSystemService(AppOpsManager::class.java).unsafeCheckOpNoThrow(
        AppOpsManager.OPSTR_GET_USAGE_STATS, Process.myUid(), context.packageName,
    ) == AppOpsManager.MODE_ALLOWED

/** One process-wide sampler, shared by the visible activity and the pinned service. */
class UsageMonitor private constructor(private val context: Context) {
    companion object {
        // Only the application context is retained, never an activity or service.
        @SuppressLint("StaticFieldLeak")
        private var instance: UsageMonitor? = null
        fun get(context: Context): UsageMonitor = instance ?: UsageMonitor(context.applicationContext).also { instance = it }
    }

    private val handler = Handler(Looper.getMainLooper())
    private val reader = Executors.newSingleThreadExecutor()
    private val listeners = linkedSetOf<(UsageSnapshot) -> Unit>()
    private var sampler = TrafficSampler()
    private var chipSampler = TrafficSampler(windowMillis = 10_000)
    private val totals = TotalsCache()
    private var generation = 0
    private var querying = false
    private var lastQueryElapsed = -60_000L
    var snapshot = UsageSnapshot()
        private set

    fun subscribe(listener: (UsageSnapshot) -> Unit) {
        val start = listeners.isEmpty()
        listeners.add(listener)
        if (start) {
            sampler = TrafficSampler()
            chipSampler = TrafficSampler(windowMillis = 10_000)
            generation++
            lastQueryElapsed = -60_000L
            handler.post(tick)
        }
        listener(snapshot)
    }

    fun unsubscribe(listener: (UsageSnapshot) -> Unit) {
        listeners.remove(listener)
        if (listeners.isEmpty()) {
            generation++
            querying = false
            handler.removeCallbacks(tick)
            snapshot = snapshot.copy(rate = null, chipRate = null, sampledAt = 0, sampledElapsed = 0)
        }
    }

    fun refreshTotals() {
        lastQueryElapsed = -60_000L
        if (listeners.isNotEmpty()) {
            handler.removeCallbacks(tick)
            handler.post(tick)
        }
    }

    private fun publish() { listeners.toList().forEach { it(snapshot) } }

    private val tick = object : Runnable {
        override fun run() {
            if (listeners.isEmpty()) return
            val now = System.currentTimeMillis()
            val elapsed = SystemClock.elapsedRealtime()
            val access = hasUsageAccess(context)
            val day = dayStart(now)
            if (!access) totals.clear()
            if (access != snapshot.access || snapshot.totals?.day?.let { it != day } == true) {
                lastQueryElapsed = -60_000L
            }
            val rx = TrafficStats.getTotalRxBytes()
            val tx = TrafficStats.getTotalTxBytes()
            snapshot = snapshot.copy(
                rate = sampler.sample(rx, tx, elapsed),
                chipRate = chipSampler.sample(rx, tx, elapsed),
                sampledAt = now, sampledElapsed = elapsed, totals = totals.forDay(day), access = access,
                totalsFailed = access && snapshot.totalsFailed,
            )
            if (access && !querying && elapsed - lastQueryElapsed >= 60_000) query(day, now, elapsed)
            publish()
            if (listeners.isNotEmpty()) {
                val interactive = context.getSystemService(PowerManager::class.java).isInteractive
                handler.postDelayed(this, if (interactive) 2_000 else 15_000)
            }
        }
    }

    @Suppress("DEPRECATION")
    private fun query(day: Long, now: Long, elapsed: Long) {
        querying = true
        lastQueryElapsed = elapsed
        val requestedGeneration = generation
        reader.execute {
            val result = runCatching {
                val stats = context.getSystemService(NetworkStatsManager::class.java)
                fun bytes(type: Int): Long {
                    val bucket = stats.querySummaryForDevice(type, null, day, now)
                        ?: error("Network summary unavailable")
                    return bucket.rxBytes + bucket.txBytes
                }
                DailyTotals(bytes(ConnectivityManager.TYPE_MOBILE), bytes(ConnectivityManager.TYPE_WIFI), day, now)
            }
            handler.post {
                if (requestedGeneration != generation || listeners.isEmpty()) return@post
                querying = false
                val currentDay = dayStart(System.currentTimeMillis())
                val access = hasUsageAccess(context)
                if (!access || result.isFailure) totals.clear()
                val accepted = access && result.getOrNull()?.let { totals.accept(it, currentDay) } == true
                snapshot = snapshot.copy(totals = totals.forDay(currentDay), access = access, totalsFailed = access && result.isFailure)
                if (day != currentDay) lastQueryElapsed = -60_000L
                if (accepted || result.isFailure || !access) publish()
            }
        }
    }
}
