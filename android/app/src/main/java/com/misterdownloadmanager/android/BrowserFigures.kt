package com.misterdownloadmanager.android

import org.w3c.dom.Element
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory

/**
 * What Settings → Browser shows, in the app's process. The browser's process owns the settings
 * (`browser.xml`, Android's preferences) and says what changed; until it has, they are read from
 * that file here.
 *
 * Read as text, never opened as preferences: Android's own reading puts the file's backup back
 * when it finds one, which would undo what the browser is saving at that moment. One writer only.
 */
object BrowserFigures {
    /** The preferences of `file` by name, as text; empty when there are none, or they can't be read. */
    fun read(file: File): Map<String, String> {
        // A backup beside it: a save is under way, and the file may be half written.
        val backup = File(file.path + ".bak")
        for (from in listOf(backup, file, file)) {
            if (!from.exists()) continue
            try {
                return parse(from.readText())
            } catch (e: Exception) {
                // Renamed or half written meanwhile: the next one.
            }
        }
        return emptyMap()
    }

    fun parse(xml: String): Map<String, String> {
        val root = DocumentBuilderFactory.newInstance().newDocumentBuilder()
            .parse(xml.byteInputStream()).documentElement
        val out = HashMap<String, String>()
        val all = root.childNodes
        for (i in 0 until all.length) {
            val e = all.item(i) as? Element ?: continue
            when (e.tagName) {
                "string" -> out[e.getAttribute("name")] = e.textContent
                "boolean", "int", "long" -> out[e.getAttribute("name")] = e.getAttribute("value")
            }
        }
        return out
    }

    /**
     * The settings' values (phonebrowser.rs `Setting`) from the stored ones: `engines` the
     * search engines' ids, the first the one of who never chose.
     */
    fun from(stored: Map<String, String>, engines: List<String>): Map<String, String> {
        val out = HashMap<String, String>()
        out["adblock"] = if (stored["adblock"] == "false") "0" else "1"
        (stored["search"]?.takeIf { it in engines } ?: engines.firstOrNull())?.let { out["search"] = it }
        out["home"] = stored["home"].orEmpty()
        val updated = stored["listsUpdated"]?.toLongOrNull() ?: 0
        if (updated > 0) out["listsUpdated"] = updated.toString()
        stored["listRules"]?.toIntOrNull()?.takeIf { it > 0 }?.let { out["listRules"] = it.toString() }
        out["listsStatus"] = BlockListsState.of(loaded = false, updating = false, failed = false, updated = updated)
        return out
    }

    /** `value` as the browser would keep it for `key`, or null when it wouldn't. */
    fun accepted(key: String, value: String, engines: List<String>): String? = when (key) {
        "adblock" -> if (value == "1" || value == "true") "1" else "0"
        "search" -> value.takeIf { it in engines }
        "home" -> value.trim().takeIf { it.isEmpty() || it.startsWith("https://") || it.startsWith("http://") }
        else -> null
    }
}
