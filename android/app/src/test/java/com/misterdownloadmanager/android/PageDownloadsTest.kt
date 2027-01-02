package com.misterdownloadmanager.android

import com.misterdownloadmanager.android.PageDownloads.To
import org.junit.Assert.assertEquals
import org.junit.Test

/** Every download a page starts reaches MDM, also once the browser's screen has closed (#3964). */
class PageDownloadsTest {
    @Test
    fun `a folder in eight parts gives all eight`() {
        val d = PageDownloads()
        // The screen closes at the first, and is gone after the second or so.
        val went = (1..8).map { d.next(screen = it <= 2) }
        assertEquals(List(2) { To.SCREEN } + List(6) { To.MDM }, went)
    }

    @Test
    fun `a page nobody looks at can't start downloads without end`() {
        val d = PageDownloads(most = 3)
        assertEquals(listOf(To.MDM, To.MDM, To.MDM, To.NOWHERE, To.NOWHERE), (1..5).map { d.next(false) })
    }

    @Test
    fun `back on the screen, the page may go on`() {
        val d = PageDownloads(most = 1)
        assertEquals(To.MDM, d.next(false))
        assertEquals(To.NOWHERE, d.next(false))
        assertEquals(To.SCREEN, d.next(true))
        assertEquals(To.MDM, d.next(false))
    }
}
