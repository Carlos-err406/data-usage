package org.datausage.android

import java.time.Instant
import java.time.ZoneId
import java.util.Locale
import kotlin.math.round

data class Rate(val rx: Double, val tx: Double)
data class DailyTotals(val mobile: Long, val wifi: Long, val day: Long, val readAt: Long)
data class UsageSnapshot(
    val rate: Rate? = null,
    val sampledAt: Long = 0,
    val sampledElapsed: Long = 0,
    val totals: DailyTotals? = null,
    val access: Boolean = false,
    val totalsFailed: Boolean = false,
    val chipRate: Rate? = null,
)

class TrafficSampler(private val windowMillis: Long = 0) {
    private val samples = ArrayDeque<Triple<Long, Long, Long>>()

    fun sample(rx: Long, tx: Long, elapsed: Long): Rate? {
        val previous = samples.lastOrNull()
        if (rx < 0 || tx < 0) { samples.clear(); return null }
        if (previous != null && (elapsed <= previous.third || elapsed - previous.third > 30_000 ||
                rx < previous.first || tx < previous.second)) samples.clear()
        samples.addLast(Triple(rx, tx, elapsed))
        // Keep the baseline immediately before the requested window boundary.
        while (samples.size > 2 && samples[1].third <= elapsed - windowMillis) samples.removeFirst()
        if (samples.size < 2) return null
        val old = samples.first()
        val interval = elapsed - old.third
        return Rate((rx - old.first) * 1000.0 / interval, (tx - old.second) * 1000.0 / interval)
    }
}

fun dayStart(now: Long, zone: ZoneId = ZoneId.systemDefault()): Long =
    Instant.ofEpochMilli(now).atZone(zone).toLocalDate().atStartOfDay(zone).toInstant().toEpochMilli()

class TotalsCache {
    var value: DailyTotals? = null
        private set
    fun accept(totals: DailyTotals, currentDay: Long): Boolean {
        if (totals.day != currentDay) return false
        value = totals
        return true
    }
    fun forDay(day: Long): DailyTotals? = value?.takeIf { it.day == day }
    fun clear() { value = null }
}

fun formatBytes(bytes: Double): String {
    if (!bytes.isFinite() || bytes < 0) return "—"
    val units = arrayOf("B", "KB", "MB", "GB", "TB", "PB")
    var value = bytes
    var unit = 0
    while (value >= 999.5 && unit < units.lastIndex) { value /= 1000; unit++ }
    val number = if (unit > 0 && round(value * 10) / 10 < 10) {
        String.format(Locale.getDefault(), "%.1f", value)
    } else String.format(Locale.getDefault(), "%.0f", value)
    return "$number ${units[unit]}"
}

/** Keep byte-based units explicit within the status chip's seven-character budget. */
fun formatChipRate(bytesPerSecond: Double): String {
    if (!bytesPerSecond.isFinite() || bytesPerSecond < 0) return ""
    return (formatBytes(bytesPerSecond).replace(" ", "") + "/s").takeIf { it.length <= 7 } ?: ""
}
