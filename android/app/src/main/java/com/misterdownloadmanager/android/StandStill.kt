package com.misterdownloadmanager.android

/**
 * Whether the browser stands still: its main thread gave no sign of life for [limit] ms while it
 * was in front. A phone's graphics driver can stop for good inside a page (#2736), and the main
 * thread with it at the next thing it draws. Nothing wakes such a process again; it is ended, and
 * MDM opens the browser again.
 *
 * Other browsers end their drawing process after 10 to 15 s, and give it twice the time when it
 * has just come to the front; so does this, from a shorter limit (Android offers to close the app
 * from 5 s on). Plain Kotlin, for a computer's JVM: [look] is called every second or so with a
 * clock that stands while the phone sleeps.
 */
class StandStill(private val limit: Long = 8_000) {
    enum class Step {
        NOTHING,

        /** Ask the main thread for a sign of life ([answered]). */
        ASK,

        /** Half the time is over: keep the tabs, once. */
        SAVE,

        /** It stands still. */
        END,
    }

    private var front = NONE
    private var asked = NONE
    private var looked = NONE
    private var saved = false

    @Synchronized
    fun cameToFront(now: Long) {
        front = now
        asked = NONE
        looked = NONE
        saved = false
    }

    @Synchronized
    fun wentAway() {
        front = NONE
        asked = NONE
    }

    @Synchronized
    fun answered() {
        asked = NONE
        saved = false
    }

    @Synchronized
    fun look(now: Long): Step {
        if (front == NONE) return Step.NOTHING
        // This look came late itself: everything stood (a phone short of memory), not the browser alone.
        val late = looked != NONE && now - looked > LATE_MS
        looked = now
        if (asked == NONE) {
            asked = now
            return Step.ASK
        }
        if (late) {
            asked = now
            return Step.NOTHING
        }
        val patience = if (asked - front < 2 * limit) 2 * limit else limit
        val waited = now - asked
        return when {
            waited >= patience -> Step.END
            waited >= patience / 2 && !saved -> {
                saved = true
                Step.SAVE
            }
            else -> Step.NOTHING
        }
    }

    private companion object {
        const val NONE = -1L
        const val LATE_MS = 3_000L
    }
}

/**
 * Whether the browser is opened again after it stood still: not when that happened [most] times
 * within [within] ms, or a page that stops the phone's driver each time would come back for ever.
 */
class OpenAgain(private val most: Int = 3, private val within: Long = 5 * 60_000L) {
    private val ends = ArrayDeque<Long>()

    @Synchronized
    fun afterEnd(now: Long): Boolean {
        while (ends.isNotEmpty() && now - ends.first() > within) ends.removeFirst()
        ends.addLast(now)
        return ends.size < most
    }
}
