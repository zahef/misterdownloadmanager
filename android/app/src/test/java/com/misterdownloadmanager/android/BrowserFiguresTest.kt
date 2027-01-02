package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

/** The browser's settings as MDM's own process reads them: from the file, which it never touches. */
class BrowserFiguresTest {
    @get:Rule
    val folder = TemporaryFolder()

    // As Android writes its preferences.
    private val stored = """<?xml version='1.0' encoding='utf-8' standalone='yes' ?>
        <map>
            <boolean name="adblock" value="false" />
            <string name="search">ddg</string>
            <string name="home">https://example.org/?a=1&amp;b=2</string>
            <long name="listsUpdated" value="1750000000" />
            <int name="listRules" value="81234" />
            <set name="shieldsDown">
                <string>example.com</string>
            </set>
            <string name="tabs">[{&quot;u&quot;:&quot;https:\/\/example.org&quot;}]</string>
        </map>"""
    private val engines = listOf("google", "ddg")

    @Test
    fun `what the browser kept is what Settings shows`() {
        val got = BrowserFigures.from(BrowserFigures.parse(stored), engines)
        assertEquals(
            mapOf(
                "adblock" to "0", "search" to "ddg", "home" to "https://example.org/?a=1&b=2",
                "listsUpdated" to "1750000000", "listRules" to "81234", "listsStatus" to "ready",
            ),
            got,
        )
        assertTrue("tabs" in BrowserFigures.parse(stored))
    }

    @Test
    fun `a browser never opened has its defaults`() {
        val got = BrowserFigures.from(BrowserFigures.read(File(folder.root, "browser.xml")), engines)
        assertEquals(mapOf("adblock" to "1", "search" to "google", "home" to "", "listsStatus" to "none"), got)
    }

    @Test
    fun `an engine no longer offered is the first one`() {
        assertEquals("google", BrowserFigures.from(mapOf("search" to "gone"), engines)["search"])
    }

    @Test
    fun `while the browser saves, its backup is read and both files stay as they are`() {
        val file = File(folder.root, "browser.xml").apply { writeText("<map><string name=\"ho") }
        val backup = File(folder.root, "browser.xml.bak").apply { writeText(stored) }
        assertEquals("ddg", BrowserFigures.read(file)["search"])
        assertEquals("<map><string name=\"ho", file.readText())
        assertTrue(backup.exists())
    }

    @Test
    fun `a file that can't be read is no settings, not a crash`() {
        val file = File(folder.root, "browser.xml").apply { writeText("<map>") }
        assertEquals(emptyMap<String, String>(), BrowserFigures.read(file))
        assertFalse(File(folder.root, "browser.xml.bak").exists())
    }

    @Test
    fun `only what the browser would keep is taken`() {
        assertEquals("1", BrowserFigures.accepted("adblock", "true", engines))
        assertNull(BrowserFigures.accepted("search", "gone", engines))
        assertEquals("https://example.org", BrowserFigures.accepted("home", " https://example.org ", engines))
        assertNull(BrowserFigures.accepted("home", "file:///sdcard/a", engines))
        assertNull(BrowserFigures.accepted("listRules", "9", engines))
    }
}
