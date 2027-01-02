package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Test

/** #2736: several downloads shared at once: the one type Android picks the apps by. */
class OpenerTest {
    @Test
    fun `files of one type keep it`() {
        assertEquals("image/jpeg", Opener.commonType(listOf("image/jpeg", "image/jpeg")))
        assertEquals("application/zip", Opener.commonType(listOf("application/zip")))
    }

    @Test
    fun `files of one kind share the kind`() {
        assertEquals("image/*", Opener.commonType(listOf("image/jpeg", "image/png", "image/jpeg")))
    }

    @Test
    fun `other files are of any type`() {
        assertEquals("*/*", Opener.commonType(listOf("image/jpeg", "video/mp4")))
        assertEquals("*/*", Opener.commonType(listOf("")))
        assertEquals("*/*", Opener.commonType(emptyList()))
    }
}
