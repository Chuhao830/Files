package com.chuhao.filesphone

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Environment
import android.os.IBinder
import android.os.PowerManager
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.File
import java.io.FileOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.io.RandomAccessFile
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.URL
import java.nio.charset.StandardCharsets
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import kotlin.concurrent.thread

/**
 * Keeps the phone reachable for PC → phone transfers. A foreground service (connectedDevice) runs a tiny HTTP server on
 * the local Wi-Fi, announces its port to the paired PC, and accepts resumable 4 MiB chunks. Received files are saved to
 * Download/Files闪传 (or the app's Downloads folder when "all files access" has not been granted), keeping any relative
 * folder path the PC sent. Runs across screen lock with a Wi-Fi lock and a partial wake lock.
 */
class ReceiveService : Service() {
    companion object {
        const val ACTION_STATE = "com.chuhao.filesphone.RECEIVE_STATE"
        const val EXTRA_TEXT = "text"
        private const val CHANNEL = "files_phone_receive"
        private const val MAX_BODY = 64 * 1024 * 1024

        fun start(ctx: Context) {
            val prefs = ctx.getSharedPreferences("files_phone", Context.MODE_PRIVATE)
            if ((prefs.getString("server", "") ?: "").isEmpty() || (prefs.getString("token", "") ?: "").isEmpty()) return
            val i = Intent(ctx, ReceiveService::class.java)
            if (Build.VERSION.SDK_INT >= 26) ctx.startForegroundService(i) else ctx.startService(i)
        }

        fun stop(ctx: Context) {
            ctx.stopService(Intent(ctx, ReceiveService::class.java))
        }
    }

    private data class Pending(val name: String, val rel: String, val size: Long, val mtime: Long, val temp: File, var received: Long)

    @Volatile private var running = false
    @Volatile private var port = 0
    @Volatile private var connectedText = ""
    private var server: ServerSocket? = null
    private var wifiLock: WifiManager.WifiLock? = null
    private var wakeLock: PowerManager.WakeLock? = null
    private val pending = ConcurrentHashMap<String, Pending>()
    private var serverThread: Thread? = null
    private var heartbeatThread: Thread? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        nm.createNotificationChannel(NotificationChannel(CHANNEL, "Files 闪传接收入口", NotificationManager.IMPORTANCE_LOW))
        val n = buildNotification("正在启动闪传接收…")
        if (Build.VERSION.SDK_INT >= 29) startForeground(2, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE) else startForeground(2, n)
        val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        wifiLock = wifi.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "files-phone-receive").also {
            try { it.acquire() } catch (_: Exception) {}
        }
        val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
        wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "files-phone:receive").also {
            try { it.acquire(30 * 60 * 1000L) } catch (_: Exception) {}
        }
        running = true
        serverThread = thread(name = "files-phone-recv-server", isDaemon = true) { serverLoop() }
        heartbeatThread = thread(name = "files-phone-recv-heartbeat", isDaemon = true) { heartbeatLoop() }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (!running) {
            running = true
            serverThread = thread(name = "files-phone-recv-server", isDaemon = true) { serverLoop() }
            heartbeatThread = thread(name = "files-phone-recv-heartbeat", isDaemon = true) { heartbeatLoop() }
        }
        return START_STICKY
    }

    override fun onDestroy() {
        running = false
        try { server?.close() } catch (_: Exception) {}
        server = null
        try { wifiLock?.release() } catch (_: Exception) {}
        try { wakeLock?.release() } catch (_: Exception) {}
        super.onDestroy()
    }

    private fun buildNotification(text: String): Notification =
        Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_upload)
            .setContentTitle("Files 闪传")
            .setContentText(text)
            .setOngoing(true)
            .build()

    private fun showState(text: String) {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        nm.notify(2, buildNotification(text))
        if (text != connectedText) {
            connectedText = text
            sendBroadcast(Intent(ACTION_STATE).setPackage(packageName).putExtra(EXTRA_TEXT, text))
        }
    }

    private fun serverLoop() {
        try {
            val sock = ServerSocket(0, 32, InetAddress.getByName("0.0.0.0"))
            server = sock
            port = sock.localPort
            while (running) {
                val client = try {
                    sock.accept()
                } catch (e: Exception) {
                    if (!running) break
                    continue
                }
                thread(name = "files-phone-recv-conn", isDaemon = true) { handleClient(client) }
            }
        } catch (e: Exception) {
            if (running) showState("手机接收入口启动失败：${e.message ?: "端口不可用"}")
        }
    }

    private fun heartbeatLoop() {
        var tick = 0
        while (running) {
            try {
                if (tick % 12 == 0) {
                    try { wakeLock?.acquire(30 * 60 * 1000L) } catch (_: Exception) {}
                }
                tick++
                val prefs = getSharedPreferences("files_phone", Context.MODE_PRIVATE)
                val base = (prefs.getString("server", "") ?: "").trimEnd('/')
                val token = prefs.getString("token", "") ?: ""
                if (base.isEmpty() || token.isEmpty()) {
                    showState("未配对，接收入口已停止")
                    stopSelf()
                    return
                }
                if (port > 0) {
                    try {
                        val body = JSONObject().put("recv_port", port).put("name", Build.MODEL ?: "Android 手机").toString().toByteArray(StandardCharsets.UTF_8)
                        val (code, text) = request("POST", "$base/api/device", token, body)
                        if (code == 200) {
                            val pc = prefs.getString("pc_name", "") ?: "电脑"
                            showState("已连接 $pc · 等待电脑发送文件")
                        } else if (code == 401) {
                            showState("电脑已移除这台手机的信任，请重新配对")
                            prefs.edit().remove("token").apply()
                            uploadState("电脑已移除信任，请重新配对")
                            stopSelf()
                            return
                        } else {
                            showState("等待电脑连接（同一 Wi‑Fi）")
                        }
                    } catch (e: Exception) {
                        showState("等待电脑连接（同一 Wi‑Fi）")
                    }
                }
            } catch (_: InterruptedException) {
                break
            } catch (_: Exception) {
            }
            try { Thread.sleep(5000) } catch (_: InterruptedException) { break }
        }
    }

    private fun uploadState(text: String) {
        sendBroadcast(Intent(UploadService.ACTION_STATE).setPackage(packageName).putExtra(UploadService.EXTRA_TEXT, text))
    }

    private fun request(method: String, url: String, token: String, body: ByteArray): Pair<Int, String> {
        val c = (URL(url).openConnection() as HttpURLConnection).apply {
            requestMethod = method
            connectTimeout = 5000
            readTimeout = 10000
            useCaches = false
            setRequestProperty("Authorization", "Bearer $token")
            setRequestProperty("Content-Type", "application/json")
            doOutput = method == "POST"
            if (method == "POST") setFixedLengthStreamingMode(body.size)
        }
        try {
            if (c.doOutput) c.outputStream.use { it.write(body) }
            val code = c.responseCode
            val stream = if (code in 200..299) c.inputStream else c.errorStream
            val text = stream?.bufferedReader(StandardCharsets.UTF_8)?.use { it.readText() } ?: ""
            return Pair(code, text)
        } finally {
            c.disconnect()
        }
    }

    private fun handleClient(sock: Socket) {
        try {
            sock.soTimeout = 120000
            val input = BufferedInputStream(sock.getInputStream())
            val out = sock.getOutputStream()
            val requestLine = readLine(input) ?: return
            val parts = requestLine.split(" ")
            if (parts.size < 2) return respond(out, 400, JSONObject().put("error", "bad request").toString())
            val method = parts[0].toUpperCase()
            val target = parts[1]
            val headers = mutableMapOf<String, String>()
            while (true) {
                val line = readLine(input) ?: break
                if (line.isEmpty()) break
                val i = line.indexOf(':')
                if (i > 0) headers[line.substring(0, i).trim().lowercase()] = line.substring(i + 1).trim()
            }
            val len = headers["content-length"]?.toIntOrNull() ?: 0
            if (len < 0 || len > MAX_BODY) return respond(out, 413, JSONObject().put("error", "body too large").toString())
            val body = ByteArray(len)
            var got = 0
            while (got < len) {
                val n = input.read(body, got, len - got)
                if (n < 0) break
                got += n
            }
            val prefs = getSharedPreferences("files_phone", Context.MODE_PRIVATE)
            val token = prefs.getString("token", "") ?: ""
            val auth = headers["authorization"] ?: ""
            val supplied = if (auth.startsWith("Bearer ", true)) auth.substring(7).trim() else auth.trim()
            val (path, query) = target.split("?", limit = 2).let { if (it.size == 2) Pair(it[0], it[1]) else Pair(it[0], "") }
            if (method == "GET" && path == "/api/ping") {
                if (token.isEmpty() || supplied != token) return respond(out, 401, JSONObject().put("error", "pair first").toString())
                return respond(out, 200, JSONObject().put("ok", true).put("name", Build.MODEL ?: "Android 手机").toString())
            }
            if (!path.startsWith("/api/recv/")) return respond(out, 404, JSONObject().put("error", "not found").toString())
            if (token.isEmpty() || supplied != token) return respond(out, 401, JSONObject().put("error", "pair first").toString())
            when {
                method == "POST" && path == "/api/recv/start" -> startReceive(out, String(body, StandardCharsets.UTF_8))
                path.startsWith("/api/recv/") -> {
                    val rest = path.substring("/api/recv/".length)
                    val slash = rest.indexOf('/')
                    val id = if (slash >= 0) rest.substring(0, slash) else rest
                    val action = if (slash >= 0) rest.substring(slash + 1) else ""
                    when {
                        method == "PUT" && action.isEmpty() -> putChunk(out, id, query, body)
                        method == "POST" && action == "finish" -> finishReceive(out, id)
                        method == "POST" && action == "abort" -> {
                            pending.remove(id)?.temp?.delete()
                            respond(out, 200, JSONObject().put("ok", true).toString())
                        }
                        else -> respond(out, 404, JSONObject().put("error", "not found").toString())
                    }
                }
                else -> respond(out, 404, JSONObject().put("error", "not found").toString())
            }
        } catch (_: Exception) {
            try { sock.close() } catch (_: Exception) {}
        } finally {
            try { sock.close() } catch (_: Exception) {}
        }
    }

    private fun startReceive(out: OutputStream, text: String) {
        try {
            val j = JSONObject(text)
            val name = sanitizeName(j.optString("name", "phone-file"))
            val rel = sanitizeRel(j.optString("rel", ""))
            val size = j.optLong("size", 0)
            val mtime = j.optLong("mtime", 0)
            val id = UUID.randomUUID().toString().replace("-", "").take(16)
            val dir = File(cacheDir, "incoming").apply { mkdirs() }
            val temp = File(dir, "$id.part")
            FileOutputStream(temp).use { }
            pending[id] = Pending(name, rel, size, mtime, temp, 0)
            respond(out, 200, JSONObject().put("id", id).put("received", 0).toString())
        } catch (e: Exception) {
            respond(out, 400, JSONObject().put("error", e.message ?: "bad request").toString())
        }
    }

    private fun putChunk(out: OutputStream, id: String, query: String, body: ByteArray) {
        val p = pending[id] ?: return respond(out, 404, JSONObject().put("error", "unknown receive").toString())
        val offset = query.split("&").firstOrNull { it.startsWith("offset=") }?.substringAfter("=")?.toLongOrNull() ?: 0L
        val have = p.temp.length()
        if (offset != have) {
            p.received = have
            return respond(out, 409, JSONObject().put("received", have).put("total", p.size).toString())
        }
        if (p.size > 0 && offset + body.size > p.size) {
            return respond(out, 413, JSONObject().put("error", "chunk exceeds size").put("received", have).toString())
        }
        try {
            RandomAccessFile(p.temp, "rw").use { raf ->
                raf.seek(offset)
                raf.write(body)
            }
            p.received = offset + body.size
            respond(out, 200, JSONObject().put("received", p.received).toString())
        } catch (e: Exception) {
            respond(out, 500, JSONObject().put("error", e.message ?: "write failed").put("received", p.temp.length()).toString())
        }
    }

    private fun finishReceive(out: OutputStream, id: String) {
        val p = pending.remove(id) ?: return respond(out, 404, JSONObject().put("error", "unknown receive").toString())
        try {
            val root = saveRoot()
            val dir = if (p.rel.isEmpty()) root else File(root, p.rel)
            if (!dir.exists() && !dir.mkdirs()) throw RuntimeException("无法创建保存目录")
            val dest = uniqueFile(dir, p.name)
            if (!p.temp.renameTo(dest)) {
                p.temp.inputStream().use { inp -> dest.outputStream().use { o -> inp.copyTo(o) } }
                p.temp.delete()
            }
            if (p.mtime > 0) dest.setLastModified(p.mtime)
            TransferHistory.record(applicationContext, HistoryItem("receive", dest.name, dest.length(), true, dest.absolutePath, "", p.rel, System.currentTimeMillis()))
            showState("已收到：${dest.name}")
            uploadState("已收到：${dest.name}")
            respond(out, 200, JSONObject().put("path", dest.absolutePath).put("name", dest.name).toString())
        } catch (e: Exception) {
            respond(out, 500, JSONObject().put("error", e.message ?: "save failed").toString())
        }
    }

    private fun saveRoot(): File {
        val base = if (Build.VERSION.SDK_INT >= 30) {
            if (Environment.isExternalStorageManager()) Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
            else getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: filesDir
        } else {
            val canWrite = checkSelfPermission(android.Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED
            if (canWrite) Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS) else (getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: filesDir)
        }
        val dir = File(base, "Files闪传")
        if (!dir.exists()) dir.mkdirs()
        return dir
    }

    private fun sanitizeName(raw: String): String {
        val base = raw.substringAfterLast('/').substringAfterLast('\\')
        val cleaned = base.map { c -> if (c.isISOControl() || c in "\\/:*?\"<>|") '_' else c }.joinToString("").trim().trimEnd('.', ' ')
        return if (cleaned.isEmpty() || cleaned == "." || cleaned == "..") "phone-file" else cleaned
    }

    private fun sanitizeRel(raw: String): String {
        return raw.split('/', '\\').map { it.trim() }.filter { it.isNotEmpty() && it != "." && it != ".." }.take(32).joinToString(File.separator) { sanitizeName(it) }
    }

    private fun uniqueFile(dir: File, name: String): File {
        val first = File(dir, name)
        if (!first.exists()) return first
        val dot = name.lastIndexOf('.')
        val stem = if (dot > 0) name.substring(0, dot) else name
        val ext = if (dot > 0) name.substring(dot) else ""
        for (i in 1..9999) {
            val f = File(dir, "$stem ($i)$ext")
            if (!f.exists()) return f
        }
        return File(dir, "$stem-${System.currentTimeMillis()}$ext")
    }

    private fun readLine(input: InputStream): String? {
        val sb = StringBuilder()
        while (true) {
            val b = input.read()
            if (b < 0) return if (sb.isEmpty()) null else sb.toString()
            if (b == '\n'.code) return sb.toString().trimEnd('\r')
            if (b == '\r'.code) continue
            if (sb.length > 16384) return null
            sb.append(b.toChar())
        }
    }

    private fun respond(out: OutputStream, status: Int, json: String) {
        val reason = when (status) { 200 -> "OK"; 400 -> "Bad Request"; 401 -> "Unauthorized"; 404 -> "Not Found"; 409 -> "Conflict"; 413 -> "Payload Too Large"; 500 -> "Internal Server Error"; else -> "OK" }
        val bytes = json.toByteArray(StandardCharsets.UTF_8)
        val head = "HTTP/1.1 $status $reason\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: ${bytes.size}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
        out.write(head.toByteArray(StandardCharsets.UTF_8))
        out.write(bytes)
        out.flush()
    }
}
