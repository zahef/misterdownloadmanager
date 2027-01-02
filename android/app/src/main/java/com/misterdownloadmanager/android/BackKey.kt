package com.misterdownloadmanager.android

/**
 * The Back key on Android 13 and later, where Back normally comes through the back dispatcher.
 *
 * Android gives the key to the dispatcher before the views, and then either keeps it (13 to 15) or
 * hands its end on to the views as canceled (16), also when the keyboard took that Back. But where
 * the system has its back dispatcher turned off, no callback is registered and the key goes to the
 * views alone: dropped there, Back did nothing (#3966). So a press that began here and ends without
 * being canceled, with no Back from the dispatcher since it began, is Back itself.
 *
 * Times are `SystemClock.uptimeMillis`, as a key event's are. Plain Kotlin, so it can be checked on
 * a computer's JVM.
 */
class BackKey {
    /** When the press going on began; null while there is none. */
    private var began: Long? = null

    /** When the dispatcher last said Back. */
    private var dispatched = Long.MIN_VALUE

    /** The dispatcher said Back, at `now`. */
    fun dispatched(now: Long) {
        dispatched = now
    }

    /** The key went down, in a press that began at `downTime` (the same for its repeats). */
    fun down(downTime: Long) {
        began = downTime
    }

    /** The key came up: whether Back is still to be done for this press. */
    fun up(downTime: Long, canceled: Boolean): Boolean {
        val here = began == downTime
        began = null
        return here && !canceled && dispatched < downTime
    }
}
