package com.misterdownloadmanager.android

import android.content.Context
import android.content.Intent
import android.content.UriPermission
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.util.Log
import org.json.JSONArray
import java.io.FileNotFoundException

/**
 * A folder picked on a removable drive (an SD card, a USB drive), written through the access the
 * folder picker granted (#3243): Android 11 and later refuse writing there by path, whatever the
 * picker said. The engine asks for it by path (crates/engine/src/docs.rs, through
 * `Platform.call("doc")`); a path is reached here only when a grant kept across restarts
 * ([Picker] takes it) covers it. Internal storage keeps its path, as before.
 *
 * The external storage provider names its documents `<volume>:<path inside it>`, so a path
 * `/storage/<volume>/<inside>` is the document `<volume>:<inside>` of the tree that holds it.
 * It never replaces a file: a name that is taken gets `name (1).ext` instead, which is checked
 * after every create and rename.
 */
object Docs {
    const val AUTHORITY = "com.android.externalstorage.documents"

    private const val READ_WRITE = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION

    /** The phone's own storage's volume, which MDM writes by path. */
    private const val PRIMARY = "primary"

    /**
     * The document of `path` on a removable volume, `<volume>:<inside>`; null for a path
     * elsewhere (the phone's own storage, `/storage/emulated`, a relative or odd path).
     */
    fun documentId(path: String): String? {
        if (!path.startsWith("/storage/")) return null
        val rest = path.removePrefix("/storage/").trimEnd('/')
        val volume = rest.substringBefore('/')
        if (volume.isEmpty() || volume == "emulated" || volume == "self" || volume.equals(PRIMARY, true)) return null
        val inside = rest.substringAfter('/', "")
        if (inside.split('/').any { it == "." || it == ".." || (it.isEmpty() && inside.isNotEmpty()) }) return null
        return "$volume:$inside"
    }

    /** The path a removable volume's document stands for; null for another volume's. */
    fun pathOf(documentId: String): String? {
        val volume = documentId.substringBefore(':', "")
        if (volume.isEmpty() || volume.equals(PRIMARY, true)) return null
        val inside = documentId.substringAfter(':').trim('/')
        return if (inside.isEmpty()) "/storage/$volume" else "/storage/$volume/$inside"
    }

    /** Whether `path` is `root` or inside it. */
    fun within(path: String, root: String): Boolean =
        path == root || path.startsWith(root.trimEnd('/') + "/")

    /** The grants the system keeps for MDM, as [release] needs them. */
    interface Grants<G> {
        /** Each grant on a removable drive that may be given back, and its folder. */
        fun kept(): List<Pair<G, String>>

        fun giveBack(grant: G)
    }

    /**
     * Give back each of `grants` whose folder nothing uses: `used` is every path MDM's files name.
     * One the system doesn't take back doesn't keep the others. How many were given back.
     */
    fun <G> release(grants: Grants<G>, used: List<String>): Int =
        grants.kept().filter { !inUse(it.second, used) }.count {
            try {
                grants.giveBack(it.first)
                true
            } catch (e: SecurityException) {
                false
            }
        }

    /** A tree picked on a removable volume, whose grant is worth keeping. */
    fun removable(tree: Uri): Boolean =
        tree.authority == AUTHORITY && pathOf(DocumentsContract.getTreeDocumentId(tree)) != null

    /** The kept grant (read and write) whose tree holds `path`, the deepest one. */
    private fun treeFor(context: Context, path: String): Uri? =
        context.contentResolver.persistedUriPermissions
            .filter { it.isReadPermission && it.isWritePermission && it.uri.authority == AUTHORITY }
            .mapNotNull { p ->
                val root = try {
                    pathOf(DocumentsContract.getTreeDocumentId(p.uri))
                } catch (e: IllegalArgumentException) {
                    null
                }
                root?.takeIf { within(path, it) }?.let { p.uri to it }
            }
            .maxByOrNull { it.second.length }?.first

    /** The trees picked since MDM started: what asked for each may not have saved its path yet. */
    private val picked = mutableSetOf<Uri>()

    /** Keep a picked tree's grant across restarts. */
    @Synchronized
    fun keep(context: Context, tree: Uri) {
        picked.add(tree)
        context.contentResolver.takePersistableUriPermission(tree, READ_WRITE)
    }

    /**
     * Give back the grants kept on removable drives that nothing uses any more: `used` is a JSON
     * list of every path MDM's list and settings name. How many were given back.
     */
    @Synchronized
    private fun release(context: Context, used: String): Int {
        val list = JSONArray(used)
        val system = object : Grants<UriPermission> {
            override fun kept() = context.contentResolver.persistedUriPermissions
                .filter { it.uri.authority == AUTHORITY && it.uri !in picked }
                .mapNotNull { p ->
                    try {
                        pathOf(DocumentsContract.getTreeDocumentId(p.uri))?.let { p to it }
                    } catch (e: IllegalArgumentException) {
                        null
                    }
                }

            override fun giveBack(grant: UriPermission) {
                val held = (if (grant.isReadPermission) Intent.FLAG_GRANT_READ_URI_PERMISSION else 0) or
                    (if (grant.isWritePermission) Intent.FLAG_GRANT_WRITE_URI_PERMISSION else 0)
                context.contentResolver.releasePersistableUriPermission(grant.uri, held)
            }
        }
        return release(system, (0 until list.length()).map { list.getString(it) })
    }

    /** Whether any of `paths` is in the folder `root`, or holds it, letter case aside as on such drives. */
    fun inUse(root: String, paths: List<String>): Boolean {
        val low = root.lowercase()
        return paths.any { within(it.lowercase(), low) || within(low, it.lowercase()) }
    }

    /** `path`'s document under the kept grant that holds it; null when none does. */
    fun uriFor(context: Context, path: String): Uri? {
        val id = documentId(path) ?: return null
        val tree = treeFor(context, path) ?: return null
        return DocumentsContract.buildDocumentUriUsingTree(tree, id)
    }

    /** What is at `uri`: its MIME type and size, null when nothing is. */
    private fun stat(context: Context, uri: Uri): Pair<String, Long>? = try {
        context.contentResolver.query(
            uri,
            arrayOf(DocumentsContract.Document.COLUMN_MIME_TYPE, DocumentsContract.Document.COLUMN_SIZE),
            null, null, null,
        )?.use { if (it.moveToFirst()) it.getString(0).orEmpty() to it.getLong(1) else null }
    } catch (e: FileNotFoundException) {
        null
    } catch (e: IllegalArgumentException) {
        // The provider's answer for a document that isn't there.
        null
    } catch (e: IllegalStateException) {
        null
    }

    private fun displayName(context: Context, uri: Uri): String? =
        context.contentResolver.query(uri, arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null }

    private fun parent(path: String) = path.substringBeforeLast('/')
    private fun name(path: String) = path.substringAfterLast('/')

    /**
     * A new document `path` of `mime` (a file, or a folder), never another name: one the provider
     * gave instead (the name was taken, or isn't allowed on the drive) is deleted again.
     */
    private fun create(context: Context, path: String, mime: String): Uri {
        val parentUri = uriFor(context, parent(path)) ?: throw SecurityException("no access")
        val made = DocumentsContract.createDocument(context.contentResolver, parentUri, mime, name(path))
            ?: throw Refused()
        val named = displayName(context, made)
        if (named != name(path)) {
            DocumentsContract.deleteDocument(context.contentResolver, made)
            val taken = uriFor(context, path)?.let { stat(context, it) } != null
            throw if (taken) Taken() else BadName()
        }
        return made
    }

    /** The name asked for is taken. */
    private class Taken : Exception()

    /** The drive doesn't allow the name asked for (FAT's reserved characters). */
    private class BadName : Exception()

    /** The provider made no document. */
    private class Refused : Exception()

    /** The document to change isn't there (any more): a drive pulled, a file deleted. */
    private class Gone : Exception()

    /** A file is where a folder is asked for. */
    private class NotAFolder : Exception()

    /** `uri` opened in `mode`, its descriptor handed over (the caller closes it). */
    private fun open(context: Context, uri: Uri, mode: String): Int {
        val pfd: ParcelFileDescriptor = context.contentResolver.openFileDescriptor(uri, mode)
            ?: throw FileNotFoundException()
        return pfd.detachFd()
    }

    /**
     * `Platform.call("doc", op, path, arg)`: `covers` (`1` or `0`), `stat` (`d` a folder, `f<size>`
     * a file, `none`), `mkdirs`, `create` (a new file's descriptor), `open` (a descriptor,
     * `arg` `r` or `rw`), `rename` (to the name `arg`; the name it has now), `delete`. `err:exists`
     * when a name is taken, `err:name` for a name the drive doesn't allow, `err:refused` when
     * nothing was made, `err:gone` when what a change is asked of isn't there (any more),
     * `err:not a folder` for a file where a folder is asked for, `err:no access` without a grant,
     * `err:<why>` for the rest. `release` takes a JSON list of the paths in use for `path`: the
     * grants on removable drives that hold none of them are given back (how many).
     */
    fun call(context: Context, op: String, path: String, arg: String?): String = try {
        if (op == "covers") {
            "ok:" + if (documentId(path) != null && treeFor(context, path) != null) "1" else "0"
        } else if (op == "release") {
            // `path` is the list of the paths in use ([release]).
            "ok:" + release(context, path)
        } else {
            val uri = uriFor(context, path) ?: throw SecurityException("no access")
            when (op) {
                "stat" -> stat(context, uri)?.let { (mime, size) ->
                    "ok:" + if (mime == DocumentsContract.Document.MIME_TYPE_DIR) "d" else "f$size"
                } ?: "none"
                "mkdirs" -> {
                    mkdirs(context, path)
                    "ok:"
                }
                "create" -> {
                    val made = create(context, path, "application/octet-stream")
                    val fd = try {
                        open(context, made, "rw")
                    } catch (e: Exception) {
                        // Nothing of an empty file left behind.
                        try {
                            DocumentsContract.deleteDocument(context.contentResolver, made)
                        } catch (ignored: Exception) {
                        }
                        throw e
                    }
                    "ok:$fd"
                }
                "open" -> if (stat(context, uri) == null) "none" else "ok:" + open(context, uri, if (arg == "rw") "rw" else "r")
                "rename" -> {
                    val to = arg.orEmpty()
                    if (to.isEmpty() || to.contains('/')) throw BadName()
                    if (stat(context, uri) == null) throw Gone()
                    val target = uriFor(context, parent(path) + "/" + to)
                    if (target?.let { stat(context, it) } != null) throw Taken()
                    val now = try {
                        DocumentsContract.renameDocument(context.contentResolver, uri, to) ?: uri
                    } catch (e: FileNotFoundException) {
                        throw Gone()
                    }
                    // The name it has now; the one asked for only when a file is there by it (it
                    // was free just before), never claimed blind.
                    val named = displayName(context, now)
                        ?: to.takeIf { target?.let { t -> stat(context, t) } != null }
                        ?: throw Gone()
                    "ok:$named"
                }
                "delete" -> if (stat(context, uri) == null) {
                    "none"
                } else {
                    DocumentsContract.deleteDocument(context.contentResolver, uri)
                    "ok:"
                }
                else -> "err:unknown doc op $op"
            }
        }
    } catch (e: Taken) {
        "err:exists"
    } catch (e: BadName) {
        "err:name"
    } catch (e: Refused) {
        "err:refused"
    } catch (e: Gone) {
        "err:gone"
    } catch (e: NotAFolder) {
        "err:not a folder"
    } catch (e: FileNotFoundException) {
        // Nothing there: an answer for a look (stat, open, delete); a failure for a change.
        if (op == "stat" || op == "open" || op == "delete") "none" else "err:gone"
    } catch (e: Exception) {
        Log.w("mdm", "doc $op", e)
        "err:${e.message ?: e.javaClass.simpleName}"
    }

    /**
     * `path` and the folders above it inside its tree made, those missing. A folder another
     * download made meanwhile is taken.
     */
    private fun mkdirs(context: Context, path: String) {
        val uri = uriFor(context, path) ?: throw SecurityException("no access")
        when (stat(context, uri)?.first) {
            null -> {}
            DocumentsContract.Document.MIME_TYPE_DIR -> return
            else -> throw NotAFolder()
        }
        mkdirs(context, parent(path))
        try {
            create(context, path, DocumentsContract.Document.MIME_TYPE_DIR)
        } catch (e: Exception) {
            // Made meanwhile by another download: the provider numbered ours ([Taken]) or, on
            // newer Androids, failed its mkdir ("Failed to mkdir"). The folder there is taken.
            when (stat(context, uri)?.first) {
                DocumentsContract.Document.MIME_TYPE_DIR -> return
                null -> throw e
                else -> throw NotAFolder()
            }
        }
    }

    /** The folder at `path` as Files opens it; null for a path not on a removable volume. */
    fun folderIntent(path: String): Intent? {
        val id = documentId(path) ?: return null
        return Intent(Intent.ACTION_VIEW)
            .setDataAndType(DocumentsContract.buildDocumentUri(AUTHORITY, id), DocumentsContract.Document.MIME_TYPE_DIR)
    }
}
