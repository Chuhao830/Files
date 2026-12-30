package com.chuhao.filesphone

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** One file waiting to be sent. `id` and `offset` make a transfer resumable after the process was killed or the screen locked. */
data class QueueItem(
    var uri: String,
    var name: String,
    var size: Long,
    var mtime: Long,
    var id: String = "",
    var offset: Long = 0,
    var rel: String = "",
    var paused: Boolean = false,
)

object UploadQueue {
    private const val PREFS = "files_phone"
    private const val KEY = "queue"
    private const val PAUSED_KEY = "queue_paused"

    /** Whole-queue pause, shared by the UI and the upload service through the same preferences file. */
    fun isPaused(ctx: Context): Boolean = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getBoolean(PAUSED_KEY, false)

    fun setPaused(ctx: Context, value: Boolean) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putBoolean(PAUSED_KEY, value).commit()
    }

    /** Files still waiting, in send order. */
    fun pending(ctx: Context): List<QueueItem> = load(ctx).filter { !it.paused }

    fun setItemPaused(ctx: Context, item: QueueItem, value: Boolean) {
        val items = load(ctx)
        val ix = items.indexOfFirst { it.uri == item.uri && it.name == item.name && it.rel == item.rel }
        if (ix >= 0) {
            items[ix].paused = value
            save(ctx, items)
        }
    }

    fun remove(ctx: Context, item: QueueItem) {
        val items = load(ctx)
        items.removeAll { it.uri == item.uri && it.name == item.name && it.rel == item.rel }
        save(ctx, items)
    }

    /** Moves one file earlier (-1) or later (+1) in the queue; returns true when the order changed. */
    fun move(ctx: Context, item: QueueItem, delta: Int): Boolean {
        val items = load(ctx)
        val ix = items.indexOfFirst { it.uri == item.uri && it.name == item.name && it.rel == item.rel }
        val to = ix + delta
        if (ix < 0 || to < 0 || to >= items.size) return false
        val row = items.removeAt(ix)
        items.add(to, row)
        save(ctx, items)
        return true
    }

    fun load(ctx: Context): MutableList<QueueItem> {
        val raw = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, "[]") ?: "[]"
        val out = mutableListOf<QueueItem>()
        try {
            val arr = JSONArray(raw)
            for (i in 0 until arr.length()) {
                val o = arr.getJSONObject(i)
                out.add(QueueItem(o.getString("uri"), o.getString("name"), o.getLong("size"), o.optLong("mtime", 0), o.optString("id", ""), o.optLong("offset", 0), o.optString("rel", ""), o.optBoolean("paused", false)))
            }
        } catch (_: Exception) {
        }
        return out
    }

    fun save(ctx: Context, items: List<QueueItem>) {
        val arr = JSONArray()
        for (it in items) {
            arr.put(
                JSONObject()
                    .put("uri", it.uri).put("name", it.name).put("size", it.size).put("mtime", it.mtime)
                    .put("id", it.id).put("offset", it.offset).put("rel", it.rel).put("paused", it.paused)
            )
        }
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(KEY, arr.toString()).commit()
    }

    fun add(ctx: Context, uri: Uri, rel: String = "", mtimeOverride: Long = 0) {
        val item = describe(ctx.contentResolver, uri) ?: return
        item.rel = rel
        if (mtimeOverride > 0) item.mtime = mtimeOverride
        addItem(ctx, item)
    }

    fun addFile(ctx: Context, file: File, rel: String = "") {
        if (!file.isFile) return
        val item = QueueItem(Uri.fromFile(file).toString(), file.name, file.length(), file.lastModified(), rel = rel)
        addItem(ctx, item)
    }

    private fun key(item: QueueItem): String = item.uri + "\n" + item.name + "\n" + item.rel

    private fun addItem(ctx: Context, item: QueueItem) {
        val items = load(ctx)
        if (items.none { key(it) == key(item) }) {
            items.add(item)
            save(ctx, items)
        }
    }

    /** Adds a whole folder in one load/save pass; returns how many new files were queued. */
    fun addFiles(ctx: Context, files: List<Pair<File, String>>): Int {
        val items = load(ctx)
        val known = HashSet<String>()
        for (it in items) known.add(key(it))
        var added = 0
        for ((file, rel) in files) {
            if (!file.isFile) continue
            val item = QueueItem(Uri.fromFile(file).toString(), file.name, file.length(), file.lastModified(), rel = rel)
            if (known.add(key(item))) {
                items.add(item)
                added++
            }
        }
        if (added > 0) save(ctx, items)
        return added
    }

    fun describe(cr: ContentResolver, uri: Uri): QueueItem? {
        var name = uri.lastPathSegment ?: "phone-file"
        var size = -1L
        if (uri.scheme == "file") {
            val f = File(uri.path ?: "")
            name = f.name
            size = f.length()
            val mtime = f.lastModified()
            return QueueItem(uri.toString(), name, maxOf(0, size), mtime)
        }
        try {
            cr.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
                if (c.moveToFirst()) {
                    val ni = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    val si = c.getColumnIndex(OpenableColumns.SIZE)
                    if (ni >= 0 && !c.isNull(ni)) name = c.getString(ni)
                    if (si >= 0 && !c.isNull(si)) size = c.getLong(si)
                }
            }
        } catch (_: Exception) {
        }
        if (size < 0) {
            try {
                cr.openAssetFileDescriptor(uri, "r")?.use { size = it.length }
            } catch (_: Exception) {
            }
        }
        if (size < 0) size = 0
        val mtime = try {
            cr.query(uri, arrayOf("date_modified"), null, null, null)?.use { c -> if (c.moveToFirst() && !c.isNull(0)) c.getLong(0) * 1000 else 0L } ?: 0L
        } catch (_: Exception) {
            0L
        }
        return QueueItem(uri.toString(), name, size, mtime)
    }
}
