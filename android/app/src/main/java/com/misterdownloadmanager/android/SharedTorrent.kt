package com.misterdownloadmanager.android

/**
 * The name MDM's copy of a `.torrent` gets when another app opens it with MDM or shares it: the
 * file's own, as Add torrent shows it. It was `shared-<time>.torrent`, which says nothing of what
 * is being added.
 *
 * The name comes from the other app, so it is only ever a plain file name: no folder in it, and
 * short enough for the phone's storage (255 bytes a name). It ends in `.torrent`, which is how MDM
 * knows the file. Plain Kotlin, so it can be checked on a computer's JVM.
 */
object SharedTorrent {
    private const val END = ".torrent"
    private const val MOST_BYTES = 200

    fun name(given: String?): String {
        val plain = given.orEmpty()
            .map { if (it == '/' || it == '\\' || it.isISOControl()) '_' else it }
            .joinToString("")
            .trim()
        val stem = if (plain.endsWith(END, ignoreCase = true)) plain.dropLast(END.length) else plain
        return atMost(stem).ifBlank { "shared" } + END
    }

    /** As much of `s` as fits in [MOST_BYTES], never half of a character. */
    private fun atMost(s: String): String {
        val kept = StringBuilder()
        var bytes = 0
        var i = 0
        while (i < s.length) {
            val one = String(Character.toChars(s.codePointAt(i)))
            bytes += one.toByteArray().size
            if (bytes > MOST_BYTES) break
            kept.append(one)
            i += one.length
        }
        return kept.toString()
    }
}
