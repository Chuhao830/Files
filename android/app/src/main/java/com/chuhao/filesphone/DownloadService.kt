package com.chuhao.filesphone

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Environment
import android.os.IBinder
import android.os.PowerManager
import android.os.StatFs
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.net.URLEncoder
import java.nio.charset.StandardCharsets
import java.util.Locale
import java.util.zip.ZipInputStream

/**
 * Downloads files and folders from the PC in the background: a foreground service with progress and a cancel action, so
 * leaving the browse screen (or locking the phone) does not drop the transfer. Files resume from a `.part` file when the
 * PC supports `Range`, and the free space is checked before anything starts.
 */
class DownloadService : Service() {
    companion object {
        const val ACTION_START = "com.chuhao.filesphone.DL_START"
        const val ACTION_CANCEL = "com.chuhao.filesphone.DL_CANCEL"
        const val ACTION_STATE = "com.chuhao.filesphone.DL_STATE"
        const val EXTRA_ITEMS = "items"
        const val EXTRA_TEXT = "text"
        const val EXTRA_NAME = "name"
        const val EXTRA_DONE = "done"
        const val EXTRA_TOTAL = "total"
        const val EXTRA_INDEX = "index"
        const val EXTRA_COUNT = "count"
        const val EXTRA_RUNNING = "running"
        private const val CHANNEL = "files_phone_download"
        private const val NOTIF_ID = 2

        @Volatile
        var running = false
        private var cancelRequested = false

        fun requestCancel() {
            cancelRequested = true
        }

        fun start(ctx: Context, itemsJson: String) {
            cancelRequested = false
            val i = Intent(ctx, DownloadService::class.java).setAction(ACTION_START).putExtra(EXTRA_ITEMS, itemsJson)
            if (Build.VERSION.SDK_INT >= 26) ctx.startForegroundService(i) else ctx.startService(i)
        }
    }

    private lateinit var base: String
    private lateinit var token: String
    private var wifiLock: WifiManager.WifiLock? = null
    private var wakeLock: PowerManager.WakeLock? = null
    private var lastBroadcast = 0L

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        nm.createNotificationChannel(NotificationChannel(CHANNEL, "正在加入文件…", NotificationManager.IMPORTANCE_LOW))
        val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        wifiLock = wifi.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "files-phone-download").also { it.acquire() }
        val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
        wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "files-phone:download").also { it.acquire(3 * 60 * 60 * 1000L) }
        val prefs = getSharedPreferences("files_phone", Context.MODE_PRIVATE)
        base = (prefs.getString("server", "") ?: "").trimEnd('/')
        token = prefs.getString("token", "") ?: ""
        try {
            if (Build.VERSION.SDK_INT >= 29) startForeground(NOTIF_ID, notification("文件夹", null), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
            else startForeground(NOTIF_ID, notification("文件夹", null))
        } catch (_: Exception) {
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_CANCEL -> {
                cancelRequested = true
                broadcast("正在读取相册…", running = true)
            }
            ACTION_START -> {
                val items = intent.getStringExtra(EXTRA_ITEMS) ?: ""
                if (items.isNotEmpty() && !running) {
                    running = true
                    Thread({ work(items) }, "files-phone-download").start()
                }
            }
        }
        return START_STICKY
    }

    override fun onDestroy() {
        running = false
        try {
            wifiLock?.release()
        } catch (_: Exception) {
        }
        try {
            wakeLock?.release()
        } catch (_: Exception) {
        }
        super.onDestroy()
    }

    private fun notification(text: String, progress: Pair<Long, Long>?): Notification {
        val open = PendingIntent.getActivity(this, 0, Intent(this, RemoteFilesActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val cancel = PendingIntent.getService(
            this, 1,
            Intent(this, DownloadService::class.java).setAction(ACTION_CANCEL),
            PendingIntent.FLAG_IMMUTABLE
        )
        val b = Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle("Files 闪传 · 下载")
            .setContentText(text)
            .setContentIntent(open)
            .addAction(
                Notification.Action.Builder(
                    android.graphics.drawable.Icon.createWithResource(this, android.R.drawable.ic_menu_close_clear_cancel),
                    "取消", cancel
                ).build()
            )
            .setOngoing(true)
        if (progress != null && progress.second > 0) b.setProgress(1000, (progress.first * 1000 / progress.second).toInt(), false)
        return b.build()
    }

    private fun broadcast(text: String, name: String = "", done: Long = 0, total: Long = 0, index: Int = 0, count: Int = 0, running: Boolean = false) {
        sendBroadcast(
            Intent(ACTION_STATE).setPackage(packageName)
                .putExtra(EXTRA_TEXT, text)
                .putExtra(EXTRA_NAME, name)
                .putExtra(EXTRA_DONE, done)
                .putExtra(EXTRA_TOTAL, total)
                .putExtra(EXTRA_INDEX, index)
                .putExtra(EXTRA_COUNT, count)
                .putExtra(EXTRA_RUNNING, running)
        )
    }

    private fun updateNotification(text: String, progress: Pair<Long, Long>?, name: String, done: Long, total: Long, index: Int, count: Int) {
        try {
            (getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).notify(NOTIF_ID, notification(text, progress))
        } catch (_: Exception) {
        }
        val now = System.currentTimeMillis()
        if (now - lastBroadcast >= 250 || total <= 0) {
            lastBroadcast = now
            broadcast(text, name, done, total, index, count, running = true)
        }
    }

    private fun work(itemsJson: String) {
        val targets = ArrayList<Item>()
        try {
            val arr = JSONArray(itemsJson)
            for (i in 0 until arr.length()) {
                val o = arr.getJSONObject(i)
                targets.add(Item(o.optString("name", "file"), o.optString("path", ""), o.optLong("size", 0), o.optBoolean("is_dir", false)))
            }
        } catch (_: Exception) {
        }
        if (targets.isEmpty() || base.isEmpty() || token.isEmpty()) {
            finish("（当前）")
            return
        }
        val root = recvRoot()
        val need = targets.filter { !it.isDir }.sumOf { it.size }
        if (need > 0 && freeBytes(root) < need + 8L * 1024 * 1024) {
            finish("手机剩余空间不足：需要 ${sizeText(need)}，可用 ${sizeText(freeBytes(root))}")
            return
        }
        var ok = 0
        var lastErr = ""
        for ((index, t) in targets.withIndex()) {
            if (cancelRequested) break
            val startedAt = System.currentTimeMillis()
            val label = "${index + 1}/${targets.size}"
            try {
                if (t.isDir) {
                    val dest = uniqueFile(root, t.name)
                    // New PCs answer /api/fs/tree: each file comes down on its own, with the same progress,
                    // speed, cancel and .part resume as a single-file download. Older PCs only zip.
                    val tree = fetchTree(t.path)
                    if (tree != null) {
                        dest.mkdirs()
                        val totalBytes = tree.sumOf { it.second }
                        var doneBytes = 0L
                        for ((rel, size) in tree) {
                            if (cancelRequested) break
                            val out = File(dest, rel)
                            out.parentFile?.mkdirs()
                            val part = File(out.parentFile, out.name + ".part")
                            val already = if (part.isFile) part.length() else 0L
                            var last = already
                            LanHttp.download(
                                "$base/api/fs/download?path=${enc(t.path.trimEnd('\\', '/') + "/" + rel)}", token, part, already,
                                onProgress = { got, _ ->
                                    val shown = doneBytes + got
                                    updateNotification("$label 正在下载 ${t.name}/$rel：${sizeText(shown)} / ${sizeText(totalBytes)}", shown to totalBytes, "$t.name/$rel", shown, totalBytes, index, targets.size)
                                    last = got
                                },
                                shouldStop = { cancelRequested }
                            )
                            if (out.exists()) out.delete()
                            if (!part.renameTo(out)) {
                                part.copyTo(out, overwrite = true)
                                part.delete()
                            }
                            doneBytes += if (last > 0) last else size
                        }
                        ok++
                        val elapsed = (System.currentTimeMillis() - startedAt).coerceAtLeast(1)
                        TransferHistory.record(this, HistoryItem("receive", t.name, doneBytes, true, "已下载 ${tree.size} 个文件到 ${dest.absolutePath}", "", t.name, System.currentTimeMillis(), elapsed, doneBytes * 1000L / elapsed))
                    } else {
                        val zip = File(cacheDir, "remote_${System.currentTimeMillis()}.zip")
                        try {
                            LanHttp.download(
                                "$base/api/fs/download_zip?path=${enc(t.path)}&show_hidden=0", token, zip, 0L,
                                onProgress = { got, total ->
                                    updateNotification("$label 电脑不支持逐文件下载，正在打包 ${t.name}：${sizeText(got)}", got to total, t.name, got, total, index, targets.size)
                                },
                                shouldStop = { cancelRequested }
                            )
                            extractZip(zip, dest)
                            ok++
                            val elapsed = (System.currentTimeMillis() - startedAt).coerceAtLeast(1)
                            TransferHistory.record(this, HistoryItem("receive", t.name, zip.length(), true, "已解压到 ${dest.absolutePath}", "", t.name, System.currentTimeMillis(), elapsed, zip.length() * 1000L / elapsed))
                        } finally {
                            zip.delete()
                        }
                    }
                } else {
                    val dest = uniqueFile(root, t.name)
                    val part = File(dest.parentFile, dest.name + ".part")
                    val already = if (part.isFile) part.length() else 0L
                    val written = LanHttp.download(
                        "$base/api/fs/download?path=${enc(t.path)}", token, part, already,
                        onProgress = { got, total ->
                            updateNotification("$label 正在下载 ${t.name}：${if (total > 0) "${got * 100 / total}% · " else ""}${sizeText(got)}", got to (if (total > 0) total else t.size), t.name, got, if (total > 0) total else t.size, index, targets.size)
                        },
                        shouldStop = { cancelRequested }
                    )
                    if (dest.exists()) dest.delete()
                    if (!part.renameTo(dest)) {
                        part.copyTo(dest, overwrite = true)
                        part.delete()
                    }
                    ok++
                    val elapsed = (System.currentTimeMillis() - startedAt).coerceAtLeast(1)
                    TransferHistory.record(this, HistoryItem("receive", t.name, written, true, "已下载到 ${dest.absolutePath}", "", t.name, System.currentTimeMillis(), elapsed, written * 1000L / elapsed))
                }
            } catch (e: Exception) {
                lastErr = e.message ?: "下载失败"
                TransferHistory.record(this, HistoryItem("receive", t.name, t.size, false, "下载失败：$lastErr", "", t.name, System.currentTimeMillis(), 0, 0))
                if (lastErr.contains("已取消")) break
            }
        }
        val text = when {
            cancelRequested -> "已取消下载（已完成 $ok/${targets.size}）"
            ok == targets.size -> "已下载 $ok 项到 ${root.absolutePath}"
            else -> "已下载 $ok/${targets.size} 项" + (if (lastErr.isEmpty()) "" else "：$lastErr")
        }
        finish(text)
    }

    private fun finish(text: String) {
        broadcast(text, running = false)
        try {
            (getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).notify(
                NOTIF_ID,
                Notification.Builder(this, CHANNEL)
                    .setSmallIcon(android.R.drawable.stat_sys_download_done)
                    .setContentTitle("Files 闪传 · 下载")
                    .setContentText(text)
                    .setAutoCancel(true)
                    .build()
            )
        } catch (_: Exception) {
        }
        running = false
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    private data class Item(val name: String, val path: String, val size: Long, val isDir: Boolean)

    /** Files under a folder, as (relative path, size); null when this PC is too old to list them. */
    private fun fetchTree(path: String): List<Pair<String, Long>>? {
        return try {
            val r = LanHttp.request("$base/api/fs/tree?path=${enc(path)}&show_hidden=0", "GET", token, null, null)
            if (r.code != 200) return null
            val arr = JSONObject(r.body).optJSONArray("entries") ?: return emptyList()
            val out = ArrayList<Pair<String, Long>>()
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                val rel = o.optString("rel", "")
                if (rel.isEmpty()) continue
                out.add(rel to o.optLong("size", 0))
            }
            out
        } catch (_: Exception) {
            null
        }
    }

    private fun enc(s: String): String = URLEncoder.encode(s, "UTF-8")

    private fun recvRoot(): File {
        val custom = (getSharedPreferences("files_phone", Context.MODE_PRIVATE).getString("recv_dir", "") ?: "").trim()
        if (custom.isNotEmpty()) {
            val f = File(custom)
            if (f.isDirectory && f.canWrite()) return f
        }
        val dir = ReceiveService.defaultRecvDir(this)
        if (!dir.exists()) dir.mkdirs()
        return dir
    }

    private fun freeBytes(dir: File): Long {
        return try {
            val st = StatFs(dir.absolutePath)
            st.availableBlocksLong * st.blockSizeLong
        } catch (_: Exception) {
            Long.MAX_VALUE
        }
    }

    private fun uniqueFile(dir: File, name: String): File {
        var dest = File(dir, name)
        if (!dest.exists()) return dest
        val dot = name.lastIndexOf('.')
        val stem = if (dot > 0) name.substring(0, dot) else name
        val ext = if (dot > 0) name.substring(dot) else ""
        var i = 1
        while (true) {
            dest = File(dir, "$stem ($i)$ext")
            if (!dest.exists()) return dest
            i++
        }
    }

    private fun extractZip(zipFile: File, destDir: File) {
        val root = destDir.canonicalFile
        root.mkdirs()
        ZipInputStream(FileInputStream(zipFile)).use { zis ->
            while (true) {
                val entry = zis.nextEntry ?: break
                val out = File(root, entry.name)
                val canonical = out.canonicalFile
                if (canonical == root || canonical.path.startsWith(root.path + File.separator)) {
                    if (entry.isDirectory) {
                        canonical.mkdirs()
                    } else {
                        canonical.parentFile?.mkdirs()
                        FileOutputStream(canonical).use { fos -> zis.copyTo(fos, 64 * 1024) }
                    }
                }
                zis.closeEntry()
            }
        }
    }

    private fun sizeText(bytes: Long): String {
        if (bytes < 1024) return "$bytes B"
        val kb = bytes / 1024.0
        if (kb < 1024) return String.format(Locale.US, "%.1f KB", kb)
        val mb = kb / 1024.0
        if (mb < 1024) return String.format(Locale.US, "%.1f MB", mb)
        return String.format(Locale.US, "%.2f GB", mb / 1024.0)
    }
}
