package com.chuhao.filesphone

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

/** One finished/failed transfer, kept so the user can see what happened and retry a failed send. */
data class HistoryItem(
    val direction: String, // "send" | "receive"
    val name: String,
    val size: Long,
    val ok: Boolean,
    val detail: String,
    val uri: String = "",
    val rel: String = "",
    val time: Long = System.currentTimeMillis(),
    val elapsedMs: Long = 0,
    val avgBps: Long = 0,
)

object TransferHistory {
    private const val PREFS = "files_phone"
    private const val KEY = "history"

    fun load(ctx: Context): MutableList<HistoryItem> {
        val raw = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, "[]") ?: "[]"
        val out = mutableListOf<HistoryItem>()
        try {
            val arr = JSONArray(raw)
            for (i in 0 until arr.length()) {
                val o = arr.getJSONObject(i)
                out.add(
                    HistoryItem(
                        o.optString("direction", "send"),
                        o.optString("name", ""),
                        o.optLong("size", 0),
                        o.optBoolean("ok", false),
                        o.optString("detail", ""),
                        o.optString("uri", ""),
                        o.optString("rel", ""),
                        o.optLong("time", 0),
                        o.optLong("elapsedMs", 0),
                        o.optLong("avgBps", 0),
                    )
                )
            }
        } catch (_: Exception) {
        }
        return out
    }

    @Synchronized
    fun record(ctx: Context, item: HistoryItem) {
        val list = load(ctx)
        list.add(0, item)
        while (list.size > 100) list.removeAt(list.size - 1)
        val arr = JSONArray()
        for (h in list) {
            arr.put(
                JSONObject()
                    .put("direction", h.direction).put("name", h.name).put("size", h.size).put("ok", h.ok)
                    .put("detail", h.detail).put("uri", h.uri).put("rel", h.rel).put("time", h.time)
                    .put("elapsedMs", h.elapsedMs).put("avgBps", h.avgBps)
            )
        }
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(KEY, arr.toString()).commit()
    }

    fun clear(ctx: Context) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(KEY, "[]").commit()
    }
}
