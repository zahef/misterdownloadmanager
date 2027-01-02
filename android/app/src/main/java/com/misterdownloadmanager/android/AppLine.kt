package com.misterdownloadmanager.android

import android.content.Context
import org.json.JSONObject
import java.io.File

/** MDM's own process answering its browser's ([AppLink]). */
class AppLine : LineProvider() {
    override fun answer(context: Context, op: String, a: List<String?>): String? {
        val first = a.getOrNull(0).orEmpty()
        when (op) {
            "figures" -> {
                val o = JSONObject(first)
                BrowserLink.told(o.keys().asSequence().associateWith { o.getString(it) })
                return null
            }
            "stoodStill" -> {
                BrowserLink.stoodStill(hadPrivate = first == "1")
                return null
            }
            // Each site's cookies kept for yt-dlp (crates/app/src/signin.rs; crates/android makes
            // the app's data folder filesDir/mdm) go with the browser's.
            "forgetSignIns" -> {
                File(context.filesDir, "mdm/video-sign-ins").deleteRecursively()
                return null
            }
        }
        // The rest is the engine's and the interface's: only once MainActivity started them here.
        if (!Platform.ready()) throw NotRunning()
        return when (op) {
            "hello" -> if (BrowserLink.staysClosed) AppLink.CLOSED else ""
            "texts" -> BrowserNative.nativeTexts()
            "times" -> BrowserNative.nativeWhen(first)
            "openedAgain" -> BrowserLink.takeNotice()
            "notice" -> BrowserNative.nativeNotice()
            "refused" -> BrowserNative.nativeRefused(first)
            "fetchList" -> BrowserNative.nativeFetchList(first, a.getOrNull(1).orEmpty())
            "clickNLoad" -> BrowserNative.nativeClickNLoad(
                first, a.getOrNull(1).orEmpty(), a.getOrNull(2).orEmpty(), if (a.getOrNull(3) == "1") 1 else 0,
            )
            "clickNLoadShown" -> {
                BrowserNative.nativeClickNLoadShown()
                null
            }
            else -> take(op, first)
        }
    }

    companion object {
        /** What the browser hands to the engine ([AppLink.send]), now or after it waited. */
        fun take(op: String, what: String): String? = when (op) {
            "download" -> BrowserNative.nativeDownload(what)
            "video" -> BrowserNative.nativeVideo(what)
            "addLink" -> {
                BrowserNative.nativeAddLink(what)
                null
            }
            "showTab" -> {
                BrowserNative.nativeShowTab(what)
                null
            }
            else -> throw IllegalArgumentException("unknown ask $op")
        }
    }
}
