package com.misterdownloadmanager.android

/**
 * Where the downloads a tab's page starts go (#3964).
 *
 * At a page's first download the browser's screen closes, to show MDM's question about it, and the
 * page goes on without a screen. One that starts several (Google Drive gives a big folder as
 * several zip files) starts the rest then: they used to go to the closed screen, so nowhere.
 * They go to MDM itself, which asks about each, as about the first.
 *
 * With no screen the person can't stop the page, so no more than [most] are taken until the page
 * starts one with a screen again. Plain Kotlin, so it can be checked on a computer's JVM.
 */
class PageDownloads(private val most: Int = 50) {
    enum class To {
        /** The browser's screen, which says what is wrong, or goes to MDM's question. */
        SCREEN,

        /** MDM itself. */
        MDM,

        /** Nowhere: the page started too many with nobody looking at it. */
        NOWHERE,
    }

    private var unseen = 0

    /** The page starts a download; `screen`: the browser has a screen to give it to. */
    fun next(screen: Boolean): To = when {
        screen -> {
            unseen = 0
            To.SCREEN
        }
        unseen < most -> {
            unseen++
            To.MDM
        }
        else -> To.NOWHERE
    }
}
