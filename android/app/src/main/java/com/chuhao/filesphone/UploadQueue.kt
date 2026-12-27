package com.chuhao.filesphone

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import org.json.JSONArray
import org.json.JSONObject

/** One file waiting to be sent. `id` and `offset` make a transfer resumable after the process was killed or the screen locked. */
data class QueueItem(
    var uri: String,
    var name: String,
    var size: Long,
    var mtime: Long,
    var id: String = "",
    var offset: Long = 0,
)

object UploadQueue {
    private const val PREFS = "files_phone"
    private const val KEY = "queue"

    fun load(ctx: Context): MutableList<QueueItem> {
        val raw = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, "[]") ?: "[]"
        val out = mutableListOf<QueueItem>()
        try {
            val arr = JSONArray(raw)
            for (i in 0 until arr.length()) {
                val o = arr.getJSONObject(i)
                out.add(QueueItem(o.getString("uri"), o.getString("name"), o.getLong("size"), o.optLong("mtime", 0), o.optString("id", ""), o.optLong("offset", 0)))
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
                    .put("id", it.id).put("offset", it.offset)
            )
        }
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(KEY, arr.toString()).commit()
    }

    fun add(ctx: Context, uri: Uri) {
        val item = describe(ctx.contentResolver, uri) ?: return
        val items = load(ctx)
        if (items.none { it.uri == item.uri && it.name == item.name }) {
            items.add(item)
            save(ctx, items)
        }
    }

    fun describe(cr: ContentResolver, uri: Uri): QueueItem? {
        var name = uri.lastPathSegment ?: "phone-file"
        var size = -1L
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