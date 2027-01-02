package com.misterdownloadmanager.android

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.webkit.CookieManager
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** The browser's process answering MDM's own ([BrowserLink]). */
class BrowserLine : LineProvider() {
    private val main = Handler(Looper.getMainLooper())

    override fun answer(context: Context, op: String, a: List<String?>): String? {
        Browser.init(context)
        val first = a.getOrNull(0).orEmpty()
        when (op) {
            "set" -> Browser.set(first, a.getOrNull(1).orEmpty())
            "updateLists" -> Browser.Lists.update(force = true)
            "clearData" -> main.post { Browser.clearData() }
            "clearHistory" -> Browser.History.clear()
            "prepare" -> main.post { BrowserStart.prepare(context) }
            "fault" -> main.post { DrawFault.set(first) }
            "expected" -> BrowserWatch.expected()
            "waiting" -> return AppLink.takeWaiting()
            "end" -> BrowserWatch.endUnseen()
            "cookies" -> return cookies(context, first)
            else -> throw IllegalArgumentException("unknown ask $op")
        }
        return null
    }

    /** The usual tabs' cookies for `url`, once WebView has started: never its start on this thread. */
    private fun cookies(context: Context, url: String): String? {
        val started = CountDownLatch(1)
        main.post { BrowserStart.whenReady(context) { started.countDown() } }
        if (!started.await(7, TimeUnit.SECONDS)) throw IllegalStateException("WebView hasn't started")
        return CookieManager.getInstance().getCookie(url)
    }
}
