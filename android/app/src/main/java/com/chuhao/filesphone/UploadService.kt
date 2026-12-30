package com.chuhao.filesphone

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import org.json.JSONObject
import java.nio.charset.StandardCharsets
import java.util.Locale

/**
 * Sends queued files while the screen is locked: a foreground service with a Wi-Fi lock and a partial wake lock, one file at a
 * time, chunks of 4 MiB, with the upload id and byte offset saved after every chunk so a dropped connection resumes where it
 * stopped. Uses only the platform SDK (no AndroidX).
 */
class UploadService : Service() {
    companion object {
        const val ACTION_RUN = "com.chuhao.filesphone.RUN"
        const val ACTION_STATE = "com.chuhao.filesphone.STATE"
        const val ACTION_PROGRESS = "com.chuhao.filesphone.PROGRESS"
        const val EXTRA_TEXT = "text"
        const val EXTRA_NAME = "name"
        const val EXTRA_OFFSET = "offset"
        const val EXTRA_SIZE = "size"
        const val EXTRA_SPEED = "speed"
        private const val CHANNEL = "files_phone_transfer"
        private const val CHUNK = 4 * 1024 * 1024

        /** Set by the queue UI to stop one running file; the saved offset keeps it resumable. */
        @Volatile
        var cancelUri: String? = null

        fun requestCancel(uri: String) {
            cancelUri = uri
        }

        fun start(ctx: Context) {
            val i = Intent(ctx, UploadService::class.java).setAction(ACTION_RUN)
            if (Build.VERSION.SDK_INT >= 26) ctx.startForegroundService(i) else ctx.startService(i)
        }
    }

    @Volatile
    private var working = false
    private var wifiLock: WifiManager.WifiLock? = null
    private var wakeLock: PowerManager.WakeLock? = null
    private var lastNotify = 0L
    private var speedSampleAt = 0L
    private var speedSampleOffset = 0L
    private var speedBps = 0L
    private var lastProgressNotify = 0L

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        nm.createNotificationChannel(NotificationChannel(CHANNEL, getString(R.string.s0156), NotificationManager.IMPORTANCE_LOW))
        val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        wifiLock = wifi.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "files-phone-upload").also { it.acquire() }
        val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
        wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "files-phone:upload").also { it.acquire(6 * 60 * 60 * 1000L) }
        val n = Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_upload)
            .setContentTitle(getString(R.string.s0014))
            .setContentText(getString(R.string.s0157))
            .setOngoing(true)
            .build()
        if (Build.VERSION.SDK_INT >= 29) startForeground(1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC) else startForeground(1, n)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (!working) {
            working = true
            Thread({ work() }, "files-phone-upload").start()
        }
        return START_STICKY
    }

    override fun onDestroy() {
        working = false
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

    private fun notifyText(text: String, share: Boolean = false) {
        val n = Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_upload)
            .setContentTitle(getString(R.string.s0014))
            .setContentText(text)
            .setOngoing(true)
            .build()
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        nm.notify(1, n)
        if (share) sendBroadcast(Intent(ACTION_STATE).setPackage(packageName).putExtra(EXTRA_TEXT, text))
    }

    private fun work() {
        val prefs = getSharedPreferences("files_phone", Context.MODE_PRIVATE)
        try {
            val skipped = HashSet<String>()
            while (working) {
                if (UploadQueue.isPaused(applicationContext)) {
                    notifyText(getString(R.string.s0158), true)
                    break
                }
                val items = UploadQueue.load(applicationContext)
                if (items.isEmpty()) break
                val item = items.firstOrNull { !it.paused && !skipped.contains(it.uri) }
                if (item == null) break
                cancelUri = null
                val base = prefs.getString("server", "") ?: ""
                val token = prefs.getString("token", "") ?: ""
                if (base.isEmpty() || token.isEmpty()) {
                    notifyText(getString(R.string.s0159), true)
                    break
                }
                var done = false
                var unauthorized = false
                var lastError = ""
                var attempt = 0
                val startedAt = android.os.SystemClock.elapsedRealtime()
                speedSampleAt = startedAt
                speedSampleOffset = item.offset
                speedBps = 0L
                lastProgressNotify = 0L
                while (working && !done && !unauthorized && attempt < 3) {
                    attempt++
                    try {
                        uploadOne(base, token, item)
                        done = true
                    } catch (e: Unauthorized) {
                        unauthorized = true
                        lastError = getString(R.string.s0116)
                    } catch (e: Cancelled) {
                        skipped.add(item.uri)
                        notifyText("已停止 ${item.name}，已传部分保留，可继续", true)
                        break
                    } catch (e: Exception) {
                        lastError = e.message ?: getString(R.string.s0144)
                        if (attempt < 3) {
                            notifyText("${item.name} 传输中断，正在第 ${attempt + 1} 次尝试…", true)
                            try { Thread.sleep(2000L * attempt) } catch (_: InterruptedException) {}
                        }
                    }
                }
                val elapsed = (android.os.SystemClock.elapsedRealtime() - startedAt).coerceAtLeast(1)
                val avg = (item.size * 1000L / elapsed).coerceAtLeast(0)
                if (done) {
                    removeItem(item)
                    TransferHistory.record(applicationContext, HistoryItem("send", item.name, item.size, true, getString(R.string.s0160), item.uri, item.rel, System.currentTimeMillis(), elapsed, avg))
                    notifyText("已保存：${item.name} · 还剩 ${UploadQueue.load(applicationContext).size} 个", true)
                } else if (cancelUri == item.uri) {
                    // Stopped on purpose: keep the item and its offset for a later resume.
                } else if (unauthorized) {
                    notifyText("${item.name}：电脑已取消信任，请重新配对", true)
                    break
                } else {
                    removeItem(item)
                    TransferHistory.record(applicationContext, HistoryItem("send", item.name, item.size, false, "重试 3 次失败：$lastError", item.uri, item.rel, System.currentTimeMillis(), elapsed, avg))
                    notifyText("${item.name} 发送失败，可在传输记录里点重试", true)
                }
            }
        } catch (_: InterruptedException) {
        } finally {
            working = false
            val left = UploadQueue.load(applicationContext).size
            notifyText(if (left == 0) getString(R.string.s0005) else "还有 $left 个文件等待传输", true)
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
        }
    }

    private fun removeItem(item: QueueItem) {
        val fresh = UploadQueue.load(applicationContext)
        val ix = fresh.indexOfFirst { it.uri == item.uri && it.name == item.name && it.rel == item.rel }
        if (ix >= 0) {
            fresh.removeAt(ix)
            UploadQueue.save(applicationContext, fresh)
        }
    }

    private class Unauthorized : Exception("unauthorized")

    private class Cancelled : Exception("cancelled")

    private fun uploadOne(base: String, token: String, item: QueueItem) {
        val cr = contentResolver
        val uri = Uri.parse(item.uri)
        val root = base.trimEnd('/')
        if (item.id.isEmpty()) {
            val body = JSONObject().put("name", item.name).put("size", item.size).put("mtime", item.mtime).put("rel", item.rel).toString().toByteArray(StandardCharsets.UTF_8)
            val (code, text) = call(getString(R.string.s0161), "POST", "$root/api/upload/start", token, "application/json", body)
            if (code == 401) throw Unauthorized()
            if (code != 200) throw RuntimeException("开始上传被电脑拒绝：HTTP $code ${detail(text)}")
            item.id = JSONObject(text).getString("id")
            item.offset = 0
            updateTop(item)
        }
        var stall = 0
        val totalChunks = maxOf(1, ((item.size + CHUNK - 1) / CHUNK).toInt())
        while (item.offset < item.size) {
            if (cancelUri == item.uri) throw Cancelled()
            val end = minOf(item.size, item.offset + CHUNK)
            val want = (end - item.offset).toInt()
            val buf = ByteArray(want)
            var got = 0
            cr.openInputStream(uri)?.use { input ->
                var skip = item.offset
                while (skip > 0) {
                    val s = input.skip(skip)
                    if (s <= 0) {
                        if (input.read() < 0) break
                        skip--
                    } else skip -= s
                }
                while (got < want) {
                    val n = input.read(buf, got, want - got)
                    if (n < 0) break
                    got += n
                }
            } ?: throw RuntimeException(getString(R.string.s0162))
            if (got <= 0) {
                stall++
                if (stall > 2) throw RuntimeException(getString(R.string.s0163))
                Thread.sleep(1000)
                continue
            }
            val chunk = if (got == buf.size) buf else buf.copyOf(got)
            val chunkNo = (item.offset / CHUNK + 1).toInt()
            val stage = "分片 $chunkNo/$totalChunks（offset=${item.offset}）"
            val (code, text) = call(stage, "PUT", "$root/api/upload/${item.id}?offset=${item.offset}", token, "application/octet-stream", chunk)
            if (code == 401) throw Unauthorized()
            if (code == 409) {
                val received = JSONObject(text).optLong("received", item.offset)
                item.offset = received
                updateTop(item)
                continue
            }
            if (code != 200) throw RuntimeException("$stage 被电脑拒绝：HTTP $code ${detail(text)}")
            item.offset = JSONObject(text).getLong("received")
            updateTop(item)
            val now = android.os.SystemClock.elapsedRealtime()
            val dt = now - speedSampleAt
            if (dt >= 400) {
                val inst = (item.offset - speedSampleOffset).coerceAtLeast(0) * 1000L / dt
                speedBps = if (speedBps == 0L) inst else (speedBps * 2 + inst) / 3
                speedSampleAt = now
                speedSampleOffset = item.offset
            }
            if (now - lastProgressNotify >= 400 || item.offset >= item.size) {
                lastProgressNotify = now
                val pct = item.offset * 100 / maxOf(1L, item.size)
                notifyText("正在传 ${item.name}：${pct}% · ${speedText(speedBps)}/s", true)
                sendBroadcast(
                    Intent(ACTION_PROGRESS).setPackage(packageName)
                        .putExtra(EXTRA_NAME, item.name)
                        .putExtra(EXTRA_OFFSET, item.offset)
                        .putExtra(EXTRA_SIZE, item.size)
                        .putExtra(EXTRA_SPEED, speedBps)
                )
            }
        }
        val (code, text) = call(getString(R.string.s0164), "POST", "$root/api/upload/${item.id}/finish", token, null, ByteArray(0))
        if (code == 401) throw Unauthorized()
        if (code != 200) throw RuntimeException("完成上传被电脑拒绝：HTTP $code ${detail(text)}")
    }

    private fun detail(text: String): String = text.trim().take(120)

    private fun speedText(bytesPerSec: Long): String {
        if (bytesPerSec < 1024) return "$bytesPerSec B"
        val kb = bytesPerSec / 1024.0
        if (kb < 1024) return String.format(Locale.US, "%.1f KB", kb)
        val mb = kb / 1024.0
        return String.format(Locale.US, "%.2f MB", mb)
    }

    /** Saves the current upload id and offset so the next run resumes instead of starting over. */
    private fun updateTop(item: QueueItem) {
        val items = UploadQueue.load(applicationContext)
        val ix = items.indexOfFirst { it.uri == item.uri && it.name == item.name && it.rel == item.rel }
        if (ix >= 0) {
            items[ix] = item
            UploadQueue.save(applicationContext, items)
        }
    }

    /** Runs one request with the raw-socket client and reports the upload stage in any network error. */
    private fun call(stage: String, method: String, url: String, token: String, contentType: String?, body: ByteArray?): Pair<Int, String> {
        try {
            val r = LanHttp.request(url, method, token, contentType, body)
            return Pair(r.code, r.body)
        } catch (e: Exception) {
            throw RuntimeException("$stage：${e.message ?: e.javaClass.simpleName}")
        }
    }
}
