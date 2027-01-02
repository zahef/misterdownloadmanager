package com.misterdownloadmanager.android

import android.os.Debug
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.os.SystemClock
import android.util.Log
import android.webkit.CookieManager
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/**
 * The browser's watch over itself ([StandStill] has the rule): when its main thread stands still in
 * front of the person, as it does for good when the phone's graphics driver stops inside a page
 * (#2736), it keeps the tabs, tells MDM and ends this process. MDM and its downloads are in another
 * one; it opens the browser again at its tabs ([BrowserLink]).
 */
object BrowserWatch {
    private val rule = StandStill()
    private val main = Handler(Looper.getMainLooper())
    private val clock = Executors.newSingleThreadScheduledExecutor { r ->
        Thread(r, "mdm-browser-watch").apply { isDaemon = true }
    }
    private var looking: ScheduledFuture<*>? = null

    /** The browser's screen is in front of the person. */
    @Volatile
    var inFront = false
        private set

    /** How many times it came there ([DrawFault]). */
    @Volatile
    var fronts = 0
        private set

    @Synchronized
    fun cameToFront() {
        inFront = true
        fronts++
        watch()
    }

    /**
     * MDM opens the browser, whose process runs already ([BrowserLink]). It may have stopped while
     * it left the front, with nobody watching; its screen would then never come. Watched from now
     * on, until its main thread answers.
     */
    @Synchronized
    fun expected() {
        if (!inFront) watch()
    }

    private fun watch() {
        rule.cameToFront(SystemClock.uptimeMillis())
        if (looking == null) looking = clock.scheduleWithFixedDelay(Runnable { look() }, 1, 1, TimeUnit.SECONDS)
    }

    @Synchronized
    fun wentAway() {
        inFront = false
        stop()
    }

    private fun stop() {
        rule.wentAway()
        looking?.cancel(false)
        looking = null
    }

    private fun look() {
        try {
            when (rule.look(SystemClock.uptimeMillis())) {
                StandStill.Step.NOTHING -> {}
                StandStill.Step.ASK -> main.post { answered() }
                StandStill.Step.SAVE -> {
                    Log.w(Browser.TAG, "the browser stands still; its tabs are kept")
                    atMost(1500) { keep() }
                }
                // A debugger holds the main thread on purpose.
                StandStill.Step.END -> if (Debug.isDebuggerConnected()) rule.answered() else end()
            }
        } catch (e: Exception) {
            Log.w(Browser.TAG, "the browser's watch", e)
        }
    }

    @Synchronized
    private fun answered() {
        // Only expected, and it lives: its screen watches from when it is there.
        if (inFront) rule.answered() else stop()
    }

    private fun end() {
        // Where it stands: for a report's log, and for the next one who looks into it.
        val stack = Looper.getMainLooper().thread.stackTrace.take(25).joinToString("\n") { "    at $it" }
        Log.e(Browser.TAG, "the browser stood still and ends:\n$stack")
        atMost(1500) { AppLink.stoodStill(BrowserTabs.all().any { it.private }) }
        Process.killProcess(Process.myPid())
    }

    /** MDM ends, and this process with it, unless the person is looking at the browser. */
    fun endUnseen() {
        if (inFront) return
        clock.schedule(Runnable {
            if (!inFront) {
                atMost(1500) { keep() }
                Process.killProcess(Process.myPid())
            }
        }, 50, TimeUnit.MILLISECONDS)
    }

    /** What would be lost with the process, on the storage: settings, tabs, sign-ins. */
    private fun keep() {
        Browser.keepTabs(now = true)
        // Needs no main thread. Never a start of WebView just for this.
        if (BrowserStart.ready) CookieManager.getInstance().flush()
    }

    private fun atMost(ms: Long, what: () -> Unit) {
        thread(name = "mdm-browser-keep", isDaemon = true) {
            try {
                what()
            } catch (e: Exception) {
                Log.w(Browser.TAG, "before the browser ends", e)
            }
        }.join(ms)
    }
}
