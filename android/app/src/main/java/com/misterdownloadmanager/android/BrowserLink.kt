package com.misterdownloadmanager.android

import android.app.Activity
import android.app.ActivityManager
import android.app.AlertDialog
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.os.SystemClock
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.Callable
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/**
 * MDM's side of its browser, which runs in a process of its own ([MdmApp]): its screen opened, its
 * settings' values for Settings → Browser, its cookies for Download video, and what happens after
 * it stood still ([BrowserWatch]). In MDM's own process, where nothing else of the browser's runs.
 */
object BrowserLink {
    private const val TAG = Browser.TAG
    private lateinit var app: Context
    private val main = Handler(Looper.getMainLooper())
    private val line = Line("browser", ":browser").apply { hold = true }

    /** In the order it was said, off the interface's thread. */
    private val later by lazy {
        Executors.newSingleThreadExecutor { r -> Thread(r, "mdm-to-browser").apply { isDaemon = true } }
    }

    /** For an answer waited for: a browser that never gives one holds only its own thread. */
    private val asking by lazy {
        Executors.newCachedThreadPool { r -> Thread(r, "mdm-ask-browser").apply { isDaemon = true } }
    }

    fun init(context: Context) {
        app = context.applicationContext
    }

    // ---- Platform's `browser` (crates/app/src/phonebrowser.rs) ----

    fun call(context: Context, op: String, a: String?, b: String?): String = when (op) {
        "open" -> {
            open(context, a, Motion.of(b))
            "ok:"
        }
        "get" -> get(a.orEmpty())?.let { "ok:$it" } ?: "none"
        "set" -> {
            set(a.orEmpty(), b.orEmpty())
            "ok:"
        }
        // Settings → Browser: the browser's own settings page (a = "clear": its clear-data question too).
        "settings" -> {
            start(context, screen(context).putExtra(Browser.EXTRA_SHOW, if (a == "clear") "clear" else "settings"), Motion.PUSH)
            "ok:"
        }
        "updateLists", "clearData", "clearHistory" -> {
            tell(op)
            "ok:"
        }
        // Download video's "Signed in, try again" (crates/app/src/signin.rs): the cookies the
        // browser's normal tabs (never the private ones) send to `a`, that address's site only.
        "cookies" -> when (val r = bounded(COOKIES_MS) { line.ask(app, true, "cookies", a) }) {
            is Answer.Said -> r.text?.takeIf { it.isNotBlank() }?.let { "ok:$it" } ?: "none"
            is Answer.Silent -> {
                Log.w(TAG, "the browser's cookies for a site: ${r.why}")
                "err:the browser didn't answer"
            }
        }
        else -> "err:unknown browser call $op"
    }

    private fun tell(op: String, vararg a: String?) = later.execute {
        // Once more when it ended just then: it is started again for it.
        var r = line.ask(app, true, op, *a)
        if (r is Answer.Silent) r = line.ask(app, true, op, *a)
        if (r is Answer.Silent) {
            Log.w(TAG, "the browser didn't take $op: ${r.why}")
            synchronized(this) { figures = null }
        }
    }

    private fun bounded(ms: Long, what: () -> Answer): Answer {
        val asked = asking.submit(Callable { what() })
        return try {
            asked.get(ms, TimeUnit.MILLISECONDS)
        } catch (e: Exception) {
            asked.cancel(true)
            Answer.Silent("no answer in $ms ms")
        }
    }

    // ---- its settings' values ----

    private var figures: MutableMap<String, String>? = null
    private var runs = false
    private var looked = 0L

    private val engines: List<String> by lazy {
        val a = JSONArray(BrowserNative.nativeEngines())
        List(a.length()) { a.getJSONObject(it).getString("id") }
    }

    private fun stored() = BrowserFigures.read(File(app.dataDir, "shared_prefs/browser.xml"))

    @Synchronized
    private fun known(): MutableMap<String, String> =
        figures ?: HashMap(BrowserFigures.from(stored(), engines)).also { figures = it }

    /** Read at every frame of Settings → Browser: from here, never waiting for the browser. */
    @Synchronized
    private fun get(key: String): String? {
        val value = known()[key]
        if (key == "listsStatus" && value == "updating") {
            // Said by a browser that may have ended since.
            val now = SystemClock.elapsedRealtime()
            if (now - looked > 2000) {
                looked = now
                runs = line.pid(app) != null
                if (!runs) figures = null
            }
        }
        return value
    }

    private fun set(key: String, value: String) {
        val kept = BrowserFigures.accepted(key, value, engines) ?: return
        synchronized(this) { known()[key] = kept }
        tell("set", key, kept)
    }

    /** The browser says what its settings are now. */
    @Synchronized
    fun told(all: Map<String, String>) {
        figures = HashMap(all)
    }

    // ---- its screen ----

    private fun screen(context: Context) = Intent(context, BrowserActivity::class.java)

    /** The browser on screen, `url` in a new tab (null: as it was left), coming in as `motion` says. */
    fun open(context: Context, url: String?, motion: Motion) {
        val i = screen(context)
        if (url != null) i.putExtra(Browser.EXTRA_URL, url)
        start(context, i, motion)
    }

    private fun start(context: Context, i: Intent, motion: Motion) {
        i.putExtra(Motion.EXTRA, motion.name.lowercase(java.util.Locale.ROOT))
        if (context !is Activity) i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        staysClosed = false
        later.execute { line.ask(app, false, "expected") }
        main.post {
            // The interface's reading direction picks the side a push comes from.
            context.startActivity(i, motion.options(context, words().optBoolean("__rtl", false)))
        }
    }

    private fun words(): JSONObject = try {
        JSONObject(BrowserNative.nativeTexts())
    } catch (e: Throwable) {
        Log.w(TAG, "the browser's words", e)
        JSONObject()
    }

    /**
     * The app has drawn: WebView's library read in the browser's process, so its first page waits
     * less. Only for who uses the browser (it has kept tabs): a process has its cost in memory.
     */
    fun prepare() = later.execute {
        val small = app.getSystemService(ActivityManager::class.java)?.isLowRamDevice == true
        if (!small && "tabs" in stored()) line.ask(app, true, "prepare")
    }

    /** A test's fault in the browser's process ([DrawFault], debug builds only). */
    fun fault(name: String) = tell("fault", name)

    /** MDM's screen is there: what the browser couldn't hand over while MDM had ended comes now. */
    fun screenStarted() = later.execute {
        val a = line.ask(app, false, "waiting") as? Answer.Said ?: return@execute
        try {
            val all = JSONArray(a.text.orEmpty())
            for (i in 0 until all.length()) {
                val one = all.getJSONArray(i)
                AppLine.take(one.getString(0), one.getString(1))?.let { Log.w(TAG, "${one.getString(0)}, after waiting: $it") }
            }
        } catch (e: Exception) {
            Log.w(TAG, "what the browser kept for MDM", e)
        }
    }

    /** MDM ends: its browser with it, unless the person is looking at it. */
    fun end() {
        val pid = line.pid(app) ?: return
        val r = bounded(END_MS) { line.ask(app, false, "end") }
        // It doesn't answer: nothing of it would be left to save.
        if (r is Answer.Silent && line.pid(app) == pid) Process.killProcess(pid)
    }

    // ---- after it stood still ----

    private class Ended(val again: Boolean, val hadPrivate: Boolean)

    private val openAgain = OpenAgain()
    private var ended: Ended? = null
    private var notice: String? = null

    /** It stood still too often: it opens again only when the person asks. */
    @Volatile
    var staysClosed = false
        private set

    @Synchronized
    fun stoodStill(hadPrivate: Boolean) {
        val again = openAgain.afterEnd(SystemClock.elapsedRealtime())
        Log.w(TAG, "the browser stood still and ends; " + if (again) "it is opened again" else "it stays closed: too often")
        ended = Ended(again, hadPrivate)
        staysClosed = !again
        figures = null
    }

    private fun openedAgain(e: Ended): String = words().let { w ->
        val english = if (e.hadPrivate) OPENED_AGAIN_PRIVATE else OPENED_AGAIN
        w.optString(english, english)
    }

    /** What the browser says as it comes to the front after that, once (Android may open it again by itself). */
    @Synchronized
    fun takeNotice(): String? {
        ended?.takeIf { it.again }?.let {
            ended = null
            return openedAgain(it)
        }
        return notice.also { notice = null }
    }

    /** MDM's screen is in front: after the browser stood still, it opens again at its tabs, or MDM says why not. */
    fun inFront(activity: Activity) {
        val e = synchronized(this) { ended.also { ended = null } } ?: return
        if (e.again) {
            synchronized(this) { notice = openedAgain(e) }
            open(activity, null, Motion.RETURN)
            return
        }
        val w = words()
        fun tr(english: String) = w.optString(english, english)
        val dark = when (w.optString("__look")) {
            "dark" -> true
            "light" -> false
            else -> activity.resources.configuration.uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK ==
                android.content.res.Configuration.UI_MODE_NIGHT_YES
        }
        AlertDialog.Builder(
            activity,
            if (dark) android.R.style.Theme_DeviceDefault_Dialog_Alert else android.R.style.Theme_DeviceDefault_Light_Dialog_Alert,
        )
            .setTitle(tr("Browser"))
            .setMessage(tr(STAYS_CLOSED))
            .setPositiveButton(tr("Settings")) { _, _ -> call(activity, "settings", null, null) }
            .setNegativeButton(tr("OK"), null)
            .show()
    }

    // In phonebrowser.rs's texts_json, word for word.
    private const val OPENED_AGAIN = "The browser stopped responding and was opened again."
    private const val OPENED_AGAIN_PRIVATE = "The browser stopped responding and was opened again. Its private tabs are closed."
    private const val STAYS_CLOSED =
        "The browser stopped responding several times, so MDM closed it. Your downloads go on. If it happens again, turn on \"Draw pages without the graphics chip\" in the browser's settings."

    private const val COOKIES_MS = 8_000L
    private const val END_MS = 700L
}
