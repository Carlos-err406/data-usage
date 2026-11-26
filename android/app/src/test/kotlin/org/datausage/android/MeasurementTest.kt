package org.datausage.android

import org.junit.Assert.*
import org.junit.Test
import java.time.Instant
import java.time.ZoneId

class MeasurementTest {
    @Test fun ratesUseElapsedTimeAndResetAcrossGaps() {
        val sampler = TrafficSampler()
        assertNull(sampler.sample(100, 200, 1_000))
        val rate = sampler.sample(2_000_100, 500_200, 3_000)!!
        assertEquals(1_000_000.0, rate.rx, 0.01)
        assertEquals(250_000.0, rate.tx, 0.01)
        assertNull(sampler.sample(3_000_100, 600_200, 40_000))
        assertEquals(500.0, sampler.sample(3_001_100, 601_200, 42_000)!!.rx, 0.01)
    }

    @Test fun unsupportedResetAndDuplicateTimesNeverCreateSpikes() {
        val sampler = TrafficSampler()
        sampler.sample(500, 500, 1_000)
        assertNull(sampler.sample(20, 30, 2_000))
        assertNull(sampler.sample(-1, -1, 3_000))
        assertNull(sampler.sample(100, 100, 4_000))
        assertNull(sampler.sample(200, 200, 4_000))
        assertEquals(0.0, sampler.sample(200, 200, 6_000)!!.rx, 0.01)
    }

    @Test fun localDayHandlesDstAndTimezone() {
        val zone = ZoneId.of("America/New_York")
        val now = Instant.parse("2026-03-08T18:00:00Z").toEpochMilli()
        assertEquals(Instant.parse("2026-03-08T05:00:00Z").toEpochMilli(), dayStart(now, zone))
        assertNotEquals(dayStart(now, zone), dayStart(now, ZoneId.of("Asia/Tokyo")))
    }

    @Test fun totalsAreReplacedAndOldDaysRejected() {
        val cache = TotalsCache()
        val day = 10L
        assertTrue(cache.accept(DailyTotals(100, 200, day, 20), day))
        assertTrue(cache.accept(DailyTotals(120, 220, day, 30), day))
        assertEquals(120L, cache.value!!.mobile)
        assertFalse(cache.accept(DailyTotals(999, 999, day, 40), 50))
        assertNull(cache.forDay(50))
        cache.clear()
        assertNull(cache.forDay(day))
    }

    @Test fun unitsRoundWithoutPrintingOneThousandOfSmallerUnit() {
        assertEquals("1.0 MB", formatBytes(999_600.0))
        assertEquals("10 KB", formatBytes(9_960.0))
        assertEquals("0 B", formatBytes(0.0))
        assertEquals("—", formatBytes(Double.NaN))
        assertEquals("—", formatBytes(-1.0))
    }

    @Test fun chipTotalsKeepUnitsAndFitSevenCharacters() {
        assertEquals("0B", formatChipTotal(0))
        assertEquals("340KB", formatChipTotal(340_000))
        assertEquals("1.2GB", formatChipTotal(1_200_000_000))
        assertEquals("1.0MB", formatChipTotal(999_600))
        for (value in listOf(999L, 9_960L, 999_000L, 999_000_000L, 1_000_000_000_000L, Long.MAX_VALUE)) {
            assertTrue(formatChipTotal(value).length <= 7)
        }
        assertEquals("", formatChipTotal(-1))
    }
}
