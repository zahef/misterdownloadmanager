package com.misterdownloadmanager.android

import com.misterdownloadmanager.android.StandStill.Step
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** When the browser ends because it stands still, and when it opens again (#2736). */
class StandStillTest {
    /** A look every second from `from` to `to`; the main thread answers each ask while `alive`. */
    private fun StandStill.run(from: Long, to: Long, alive: Boolean): List<Pair<Long, Step>> =
        (from..to step 1000).map { now ->
            val step = look(now)
            if (step == Step.ASK && alive) answered()
            now to step
        }.filter { it.second == Step.SAVE || it.second == Step.END }

    @Test
    fun `a browser that answers is left alone`() {
        val s = StandStill()
        s.cameToFront(0)
        assertEquals(emptyList<Any>(), s.run(1000, 120_000, alive = true))
    }

    @Test
    fun `one that stops is saved after 4 s and ended after 8`() {
        val s = StandStill()
        s.cameToFront(0)
        s.run(1000, 60_000, alive = true)
        val seen = s.run(61_000, 69_000, alive = false)
        assertEquals(listOf(65_000L to Step.SAVE, 69_000L to Step.END), seen)
    }

    @Test
    fun `just come to the front it has twice the time`() {
        val s = StandStill()
        s.cameToFront(0)
        val seen = s.run(1000, 17_000, alive = false)
        assertEquals(listOf(9_000L to Step.SAVE, 17_000L to Step.END), seen)
    }

    @Test
    fun `an answer in time starts the count again`() {
        val s = StandStill()
        s.cameToFront(0)
        s.run(1000, 60_000, alive = true)
        s.run(61_000, 67_000, alive = false)
        s.answered()
        assertEquals(listOf(72_000L to Step.SAVE), s.run(68_000, 75_000, alive = false))
    }

    @Test
    fun `behind another screen it is never ended`() {
        val s = StandStill()
        s.cameToFront(0)
        s.look(1000)
        s.wentAway()
        assertTrue((2000L..100_000L step 1000).all { s.look(it) == Step.NOTHING })
    }

    @Test
    fun `a watcher that stood still itself blames nobody`() {
        val s = StandStill()
        s.cameToFront(0)
        s.run(1000, 60_000, alive = true)
        assertEquals(Step.ASK, s.look(61_000))
        // The whole phone stood for half a minute: the count starts again from now.
        assertEquals(Step.NOTHING, s.look(91_000))
        assertEquals(Step.NOTHING, s.look(92_000))
    }

    @Test
    fun `it opens again twice, then stays closed until it was well for a while`() {
        val o = OpenAgain()
        assertTrue(o.afterEnd(0))
        assertTrue(o.afterEnd(30_000))
        assertFalse(o.afterEnd(60_000))
        assertFalse(o.afterEnd(90_000))
        assertTrue(o.afterEnd(90_000 + 5 * 60_000L + 1))
    }
}
