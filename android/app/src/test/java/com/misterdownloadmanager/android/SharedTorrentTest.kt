package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** A `.torrent` shared to MDM keeps its name, which is never more than a file's name. */
class SharedTorrentTest {
    @Test
    fun `a file keeps its own name`() {
        assertEquals("Some set.torrent", SharedTorrent.name("Some set.torrent"))
        assertEquals("مجموعة صور.torrent", SharedTorrent.name("مجموعة صور.torrent"))
    }

    @Test
    fun `one without the ending gets it, as MDM knows a torrent by it`() {
        assertEquals("Some set.torrent", SharedTorrent.name("Some set"))
        assertEquals("Some set.torrent", SharedTorrent.name("Some set.TORRENT"))
    }

    @Test
    fun `a name is never a path`() {
        assertEquals(".._.._files_a.torrent", SharedTorrent.name("../../files/a.torrent"))
        assertEquals("C:_x_a.torrent", SharedTorrent.name("C:\\x\\a.torrent"))
        assertEquals("a_b.torrent", SharedTorrent.name("a\u0000b.torrent"))
        assertEquals("...torrent", SharedTorrent.name(".."))
    }

    @Test
    fun `no name at all still gives a torrent file`() {
        for (none in listOf(null, "", "  ", ".torrent")) assertEquals("shared.torrent", SharedTorrent.name(none))
    }

    @Test
    fun `a long name fits the phone's storage, its last character whole`() {
        for (c in listOf("a", "ع", "漢", "\uD83D\uDE00")) {
            val name = SharedTorrent.name(c.repeat(300) + ".torrent")
            assertTrue(name, name.endsWith(".torrent"))
            assertTrue("${name.toByteArray().size} bytes", name.toByteArray().size <= 255)
            assertEquals("", name.removeSuffix(".torrent").replace(c, ""))
        }
    }
}
