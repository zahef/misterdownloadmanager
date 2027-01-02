package com.misterdownloadmanager.android

import java.util.Locale
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Test

/** The time picked for a queue, as the app reads it back (`crate::android::pick_time`). */
class PickerTest {
    private val before = Locale.getDefault()

    @After
    fun restore() = Locale.setDefault(before)

    /** Phones whose language writes its own digits sent "٠٧:٠٥", and the time was lost. */
    @Test
    fun aPickedTimeHasLatinDigitsOnEveryPhone() {
        for (phone in listOf("en-US", "de-DE", "ar-EG", "ar-SA", "fa-IR", "bn-BD", "mr-IN", "ne-NP")) {
            Locale.setDefault(Locale.forLanguageTag(phone))
            assertEquals(phone, "07:05", Picker.clock(7, 5))
            assertEquals(phone, "23:00", Picker.clock(23, 0))
        }
    }
}
