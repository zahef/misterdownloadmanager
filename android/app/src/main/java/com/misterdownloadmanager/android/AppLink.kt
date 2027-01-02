package com.misterdownloadmanager.android

import android.content.Context
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors

/**
 * What the browser asks of MDM's own process ([AppLine] answers there): the interface's words,
 * downloads, videos and links for the engine, the block lists' downloads. In the browser's process.
 */
object AppLink {
    private val line = Line("app", "").apply { hold = true }
    private val context: Context get() = Browser.context

    /** For what needs no answer, in the order it was said. */
    private val later by lazy {
        Executors.newSingleThreadExecutor { r -> Thread(r, "mdm-to-app").apply { isDaemon = true } }
    }

    private fun ask(op: String, vararg a: String?): Answer = line.ask(context, false, op, *a)

    private fun said(op: String, vararg a: String?): String? = (ask(op, *a) as? Answer.Said)?.text

    /** Whether MDM runs; [CLOSED] when the browser isn't to open again by itself ([BrowserLink]). */
    fun hello(): String? = said("hello")

    /** The browser's words and the Look (phonebrowser.rs `texts_json`); null while MDM doesn't run. */
    fun texts(): String? = said("texts")

    /**
     * Times (a JSON array) in MDM's words ([Browser.times]); null while MDM doesn't run or is
     * busy. Asked as a page is made, on the main thread, which never waits longer for it:
     * [BrowserWatch] would take that for a browser standing still.
     */
    fun times(times: String): String? = answerWithin(300, later) { said("times", times) }

    /** What the browser says once it was opened again after it stood still; else null. */
    fun openedAgain(): String? = said("openedAgain")

    /** What Download video, opened from here, added ([BrowserNative.nativeNotice]), once. */
    fun notice(): String? = said("notice")

    /** Why this edition doesn't offer `url`, in the interface's language; null when it does. */
    fun refused(url: String): String? {
        // Whether is the edition's, the same here; the words are in the language MDM's process has.
        val own = BrowserNative.nativeRefused(url) ?: return null
        return said("refused", url) ?: own
    }

    fun fetchList(url: String, path: String): String? = when (val a = ask("fetchList", url, path)) {
        is Answer.Said -> a.text
        is Answer.Silent -> "MDM: ${a.why}"
    }

    /** Something Settings → Browser shows changed: MDM's copy of it ([BrowserFigures]). */
    fun figures(all: Map<String, String>) = later.execute { ask("figures", JSONObject(all).toString()) }

    /** The sites' cookies kept for Download video forgotten: MDM's own files. */
    fun forgetSignIns() = later.execute {
        val a = line.ask(context, true, "forgetSignIns")
        if (a is Answer.Silent) Log.w(Browser.TAG, "Download video's sign-ins weren't cleared: ${a.why}")
    }

    /** The browser stands still and is about to end ([BrowserWatch]). */
    fun stoodStill(hadPrivate: Boolean) {
        ask("stoodStill", if (hadPrivate) "1" else "0")
    }

    // ---- what goes to the engine ----

    /** What MDM wasn't there to take: it asks for them once its screen starts ([BrowserLink.screenStarted]). */
    private val waiting = ArrayList<Pair<String, String>>()

    /** Something waits for MDM's screen. */
    val waits: Boolean get() = synchronized(waiting) { waiting.isNotEmpty() }

    /**
     * A download, a video, an address or a page of MDM's (`op`) handed over: null when it went, or
     * waits for MDM, which Android ended meanwhile; else why not.
     */
    fun send(op: String, what: String): String? = when (val a = ask(op, what)) {
        is Answer.Said -> a.text
        is Answer.Silent -> {
            Log.w(Browser.TAG, "$op waits for MDM's screen: ${a.why}")
            synchronized(waiting) { if (waiting.size < MOST_WAITING) waiting += op to what }
            null
        }
    }

    /** What waits, once, as a JSON array of `[op, what]`. */
    fun takeWaiting(): String = synchronized(waiting) {
        val all = JSONArray()
        for ((op, what) in waiting) all.put(JSONArray().put(op).put(what))
        waiting.clear()
        all.toString()
    }

    fun clickNLoad(path: String, body: String, origin: String, private: Boolean): String =
        said("clickNLoad", path, body, origin, if (private) "1" else "0")
            ?: JSONObject().put("reply", "failed: MDM isn't running").toString()

    fun clickNLoadShown() {
        ask("clickNLoadShown")
    }

    const val CLOSED = "closed"

    /** As many as a page may start with nobody looking ([PageDownloads]). */
    private const val MOST_WAITING = 50
}
