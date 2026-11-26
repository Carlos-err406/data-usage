package org.datausage.android

import org.junit.Assert.*
import org.junit.Test
import java.time.Instant
import java.time.ZoneId

class MeasurementTest {
    @Test fun rollingRateKeepsBurstsVisibleThenReturnsToZero() {
        val sampler = TrafficSampler(windowMillis = 10_000)
        assertNull(sampler.sample(0, 0, 0))
        assertEquals(1_000_000.0, sampler.sample(2_000_000, 0, 2_000)!!.rx, 0.01)
        assertEquals(500_000.0, sampler.sample(2_000_000, 0, 4_000)!!.rx, 0.01)
        sampler.sample(2_000_000, 0, 6_000)
        sampler.sample(2_000_000, 0, 8_000)
        assertEquals(200_000.0, sampler.sample(2_000_000, 0, 10_000)!!.rx, 0.01)
        assertEquals(0.0, sampler.sample(2_000_000, 0, 12_000)!!.rx, 0.01)
    }

    @Test fun rollingRateWeightsElapsedTimeAndDiscardsBrokenBaselines() {
        val sampler = TrafficSampler(windowMillis = 10_000)
        sampler.sample(0, 0, 0)
        sampler.sample(1_000, 2_000, 1_000)
        assertEquals(100.0, sampler.sample(1_000, 2_000, 10_000)!!.rx, 0.01)
        assertNull(sampler.sample(100, 100, 11_000))
        assertEquals(100.0, sampler.sample(200, 200, 12_000)!!.rx, 0.01)
        assertNull(sampler.sample(10_000, 10_000, 50_000))
        assertEquals(0.0, sampler.sample(10_000, 10_000, 52_000)!!.rx, 0.01)
        assertNull(sampler.sample(-1, -1, 53_000))
        assertNull(sampler.sample(20_000, 20_000, 54_000))
    }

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

    @Test fun chipRatesKeepUnitsAndFitSevenCharacters() {
        assertEquals("0B/s", formatChipRate(0.0))
        assertEquals("340KB/s", formatChipRate(340_000.0))
        assertEquals("1.2MB/s", formatChipRate(1_200_000.0))
        assertEquals("1.0MB/s", formatChipRate(999_600.0))
        for (value in listOf(999.0, 9_960.0, 999_000.0, 999_000_000.0, 1e12, Double.MAX_VALUE)) {
            assertTrue(formatChipRate(value).length <= 7)
        }
        assertEquals("", formatChipRate(Double.NaN))
        assertEquals("", formatChipRate(-1.0))
    }
}
