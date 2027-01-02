package com.misterdownloadmanager.android

import android.app.ActivityManager
import android.content.ContentProvider
import android.content.ContentProviderClient
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.net.Uri
import android.os.Binder
import android.os.Bundle
import android.os.Process
import android.util.Log
import java.util.concurrent.ExecutorService
import java.util.concurrent.TimeUnit

/** What one of MDM's processes got when it asked the other ([Line]). */
sealed interface Answer {
    /** It answered: `text` (null: nothing to say). */
    data class Said(val text: String?) : Answer

    /** It didn't: it isn't running, ended meanwhile, or couldn't do it. */
    data class Silent(val why: String) : Answer
}

/**
 * One process's side that the other asks (see [MdmApp]): a content provider, as Android answers
 * its `call` at once on a thread of its own, also while the asked process's main thread is busy.
 * Not exported, and no other app is answered even if it were.
 */
abstract class LineProvider : ContentProvider() {
    /** The answer to `op`; a throw is an [Answer.Silent] for the one who asked. */
    protected abstract fun answer(context: Context, op: String, a: List<String?>): String?

    override fun call(method: String, arg: String?, extras: Bundle?): Bundle {
        if (Binder.getCallingUid() != Process.myUid()) throw SecurityException("MDM's own")
        val out = Bundle()
        try {
            val a = extras?.getStringArray(ARGS)?.toList().orEmpty()
            out.putString(SAID, answer(requireNotNull(context), method, a))
        } catch (e: Exception) {
            if (e !is NotRunning) Log.w(Browser.TAG, "asked for $method", e)
            out.putString(WHY, e.message ?: e.javaClass.simpleName)
        }
        return out
    }

    override fun onCreate() = true
    override fun query(uri: Uri, p: Array<String>?, s: String?, a: Array<String>?, o: String?): Cursor? = null
    override fun getType(uri: Uri): String? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, s: String?, a: Array<String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, s: String?, a: Array<String>?) = 0

    /** What was asked needs the app, and it doesn't run in its process. */
    class NotRunning : Exception("MDM isn't running")

    companion object {
        const val ARGS = "a"
        const val SAID = "said"
        const val WHY = "why"
    }
}

/**
 * The way to the other process's [LineProvider]. `name` ends its authority, `process` its process
 * name ("" the app's own).
 *
 * Its clients are unstable ones: the other process ending never ends this one. The last one used
 * is kept while `hold` is set, and Android gives the other process this one's importance for it:
 * with the browser in front the app's downloads are not the first to be ended, and a page goes on
 * starting its downloads behind MDM's screen (#3964).
 */
class Line(private val name: String, private val process: String) {
    private var held: ContentProviderClient? = null

    @Volatile
    var hold = false

    /** The other process's number, or null while it doesn't run. */
    fun pid(context: Context): Int? = try {
        context.getSystemService(ActivityManager::class.java)?.runningAppProcesses
            ?.firstOrNull { it.processName == context.packageName + process }?.pid
    } catch (e: RuntimeException) {
        null
    }

    /** `op` asked of the other process, which is started for it only if `start`. Waits for the answer. */
    fun ask(context: Context, start: Boolean, op: String, vararg a: String?): Answer {
        if (!start && pid(context) == null) return Answer.Silent("not running")
        var client: ContentProviderClient? = null
        return try {
            client = context.contentResolver.acquireUnstableContentProviderClient("${context.packageName}.line.$name")
                ?: return Answer.Silent("no such process")
            val out = client.call(op, null, Bundle().apply { putStringArray(LineProvider.ARGS, arrayOf(*a)) })
            val why = out?.getString(LineProvider.WHY)
            if (out == null || why != null) Answer.Silent(why ?: "no answer") else Answer.Said(out.getString(LineProvider.SAID))
        } catch (e: Exception) {
            // It ended while it was asked (a DeadObjectException), or can't be started.
            Answer.Silent(e.javaClass.simpleName)
        } finally {
            keep(client)
        }
    }

    @Synchronized
    private fun keep(client: ContentProviderClient?) {
        if (client == null) return
        if (hold) {
            held?.close()
            held = client
        } else {
            client.close()
        }
    }
}

/** What `ask` gives on `thread`, or null when that takes longer than `ms` or fails. */
internal fun <T> answerWithin(ms: Long, thread: ExecutorService, ask: () -> T?): T? {
    val asked = thread.submit<T?> { ask() }
    return try {
        asked.get(ms, TimeUnit.MILLISECONDS)
    } catch (e: Exception) {
        // Not asked at all any more, if it still waits for its turn.
        asked.cancel(false)
        null
    }
}
