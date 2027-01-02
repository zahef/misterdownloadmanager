package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** #3243: a path on a removable drive and the external storage provider's document, both ways. */
class DocsTest {
    @Test
    fun `a removable drive's path is its volume's document`() {
        assertEquals("4A60-E415:Cinema", Docs.documentId("/storage/4A60-E415/Cinema"))
        assertEquals("4A60-E415:Cinema/Films 2026/a.mkv", Docs.documentId("/storage/4A60-E415/Cinema/Films 2026/a.mkv"))
        assertEquals("4A60-E415:", Docs.documentId("/storage/4A60-E415"))
        assertEquals("4A60-E415:", Docs.documentId("/storage/4A60-E415/"))
    }

    @Test
    fun `the phone's own storage and odd paths have none`() {
        assertNull(Docs.documentId("/storage/emulated/0/Download/a.zip"))
        assertNull(Docs.documentId("/storage/self/primary/Download"))
        assertNull(Docs.documentId("/data/user/0/com.misterdownloadmanager.android/files/a"))
        assertNull(Docs.documentId("storage/4A60-E415/a"))
        assertNull(Docs.documentId("/storage/"))
        assertNull(Docs.documentId("/storage/4A60-E415/a/../b"))
        assertNull(Docs.documentId("/storage/4A60-E415/a//b"))
    }

    @Test
    fun `a picked tree's path and back`() {
        for (path in listOf("/storage/4A60-E415", "/storage/4A60-E415/Cinema", "/storage/1234-ABCD/a b/c")) {
            assertEquals(path, Docs.pathOf(Docs.documentId(path)!!))
        }
        assertNull(Docs.pathOf("primary:Download"))
        assertNull(Docs.pathOf("no volume"))
    }

    @Test
    fun `a picked folder is in use while a path in it or above it is`() {
        val root = "/storage/4A60-E415/Cinema"
        assertTrue(Docs.inUse(root, listOf("/storage/emulated/0/Download", "/storage/4A60-E415/Cinema")))
        assertTrue(Docs.inUse(root, listOf("/storage/4A60-E415/Cinema/Films/a.mkv")))
        assertTrue(Docs.inUse(root, listOf("/storage/4A60-E415")))
        assertFalse(Docs.inUse(root, listOf("/storage/4A60-E415/Cinema 2/a.mkv", "/storage/1234-ABCD/Cinema")))
        assertFalse(Docs.inUse(root, emptyList()))
        assertTrue(Docs.inUse(root, listOf("/storage/4A60-E415/CINEMA/a.mkv")))
    }

    @Test
    fun `only the grants of folders nothing uses are given back`() {
        val given = mutableListOf<String>()
        val grants = object : Docs.Grants<String> {
            override fun kept() = listOf("Cinema", "Old", "Stuck", "Older").map { it to "/storage/4A60-E415/$it" }

            override fun giveBack(grant: String) {
                if (grant == "Stuck") throw SecurityException("not kept")
                given.add(grant)
            }
        }
        assertEquals(2, Docs.release(grants, listOf("/storage/4A60-E415/Cinema/a.mkv")))
        assertEquals(listOf("Old", "Older"), given)
    }

    @Test
    fun `inside a tree means the tree or below it, never a neighbour of the same start`() {
        assertTrue(Docs.within("/storage/4A60-E415/Cinema", "/storage/4A60-E415/Cinema"))
        assertTrue(Docs.within("/storage/4A60-E415/Cinema/a.mkv", "/storage/4A60-E415/Cinema"))
        assertTrue(Docs.within("/storage/4A60-E415/Cinema/a.mkv", "/storage/4A60-E415"))
        assertFalse(Docs.within("/storage/4A60-E415/Cinema2/a.mkv", "/storage/4A60-E415/Cinema"))
        assertFalse(Docs.within("/storage/4A60-E415", "/storage/4A60-E415/Cinema"))
    }
}
