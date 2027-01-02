package com.misterdownloadmanager.android

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** One press of the Back key is one Back, whichever way the phone delivers it (#3966). */
class BackKeyTest {
    @Test
    fun `a key only the views get is Back, every time`() {
        val k = BackKey()
        for (at in listOf(1000L, 2000L, 2200L)) {
            k.down(at)
            assertTrue("the press at $at", k.up(at, canceled = false))
            // Back then runs through the same callback as the dispatcher's.
            k.dispatched(at + 80)
        }
    }

    @Test
    fun `a held key is one Back`() {
        val k = BackKey()
        k.down(1000)
        k.down(1000)
        k.down(1000)
        assertTrue(k.up(1000, canceled = false))
        assertFalse(k.up(1000, canceled = false))
    }

    @Test
    fun `a press the dispatcher took isn't Back again`() {
        val k = BackKey()
        k.down(1000)
        k.dispatched(1080)
        assertFalse(k.up(1000, canceled = false))
    }

    @Test
    fun `a canceled key isn't Back, as Android 16 ends one the keyboard took`() {
        val k = BackKey()
        k.down(1000)
        assertFalse(k.up(1000, canceled = true))
    }

    @Test
    fun `the end of a press that began in another window isn't Back`() {
        val k = BackKey()
        assertFalse(k.up(1000, canceled = false))
        k.down(2000)
        assertFalse(k.up(3000, canceled = false))
    }

    @Test
    fun `a gesture's Back doesn't take the next press of the key`() {
        val k = BackKey()
        k.dispatched(900)
        k.down(1000)
        assertTrue(k.up(1000, canceled = false))
    }
}
