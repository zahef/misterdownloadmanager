package com.misterdownloadmanager.android

import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** #2736: what the browser's main thread asks of MDM's process never holds it up. */
class LineTest {
    private val thread = Executors.newSingleThreadExecutor()

    @After
    fun end() {
        thread.shutdownNow()
    }

    @Test
    fun `an answer that comes is given`() {
        assertEquals("Today 10:42", answerWithin(60_000, thread) { "Today 10:42" })
    }

    /** MDM busy for good: this test would never end if the question waited for its answer. */
    @Test
    fun `a question without an answer is given up, and so is one behind it`() {
        val never = CountDownLatch(1)
        assertNull(answerWithin(50, thread) { never.await(); "late" })
        assertNull(answerWithin(50, thread) { "behind it" })
        never.countDown()
        assertEquals("again", answerWithin(60_000, thread) { "again" })
    }

    @Test
    fun `a question that fails has no answer`() {
        assertNull(answerWithin<String>(60_000, thread) { throw IllegalStateException("MDM isn't running") })
    }
}
