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
import android.os.SystemClock
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.File
import java.io.FileOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.io.RandomAccessFile
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.URLDecoder
import java.nio.charset.StandardCharsets
import java.util.Locale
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

        /** Default receive folder: public 下载/Files闪传, or the app-specific folder without storage permission. */
        fun defaultRecvDir(ctx: Context): File {
            val base = if (Build.VERSION.SDK_INT >= 30) {
                if (Environment.isExternalStorageManager()) Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
                else ctx.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: ctx.filesDir
            } else {
                val canWrite = ctx.checkSelfPermission(android.Manifest.permission.WRITE_EXTERNAL_STORAGE) == android.content.pm.PackageManager.PERMISSION_GRANTED
                if (canWrite) Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS) else (ctx.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: ctx.filesDir)
            }
            return File(base, getString(R.string.s0165))
        }
    }

    private data class Pending(val name: String, val rel: String, val size: Long, val mtime: Long, val temp: File, var received: Long, val dest: File? = null, val startedAt: Long = SystemClock.elapsedRealtime()) {
        var speedSampleAt: Long = startedAt
        var speedSampleBytes: Long = 0L
        var speedBps: Long = 0L
        var lastProgressAt: Long = 0L
    }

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
        nm.createNotificationChannel(NotificationChannel(CHANNEL, getString(R.string.s0166), NotificationManager.IMPORTANCE_LOW))
        val n = buildNotification(getString(R.string.s0167))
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
            .setContentTitle(getString(R.string.s0014))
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
                        val body = JSONObject().put("recv_port", port).put("name", DeviceInfo.name(applicationContext)).toString().toByteArray(StandardCharsets.UTF_8)
                        getSharedPreferences("files_phone", Context.MODE_PRIVATE).edit().putInt("recv_port", port).apply()
                        val resp = LanHttp.request("$base/api/device", "POST", token, "application/json", body)
                        val code = resp.code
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
            if (token.isEmpty() || supplied != token) return respond(out, 401, JSONObject().put("error", "pair first").toString())
            if (path == "/api/board") {
                if (method == "GET") return respond(out, 200, loadBoard().toString())
                if (method == "PUT" || method == "POST") {
                    return try {
                        val text = JSONObject(String(body, StandardCharsets.UTF_8)).optString("text", "")
                        val b = saveBoard(text, "手机")
                        respond(out, 200, b.toString())
                    } catch (e: Exception) {
                        respond(out, 400, JSONObject().put("error", "bad json").toString())
                    }
                }
                return respond(out, 405, JSONObject().put("error", "method not allowed").toString())
            }
            if (path.startsWith("/api/fs/")) {
                handleFs(method, path, query, body, out)
                return
            }
            if (!path.startsWith("/api/recv/")) return respond(out, 404, JSONObject().put("error", "not found").toString())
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

    private fun loadBoard(): JSONObject {
        val p = getSharedPreferences("files_phone", Context.MODE_PRIVATE)
        return JSONObject()
            .put("text", p.getString("board_text", "") ?: "")
            .put("updated_ms", p.getLong("board_updated_ms", 0))
            .put("updated_by", p.getString("board_by", "") ?: "")
            .put("version", p.getLong("board_version", 0))
    }

    private fun saveBoard(text: String, by: String): JSONObject {
        val p = getSharedPreferences("files_phone", Context.MODE_PRIVATE)
        val version = p.getLong("board_version", 0) + 1
        val now = System.currentTimeMillis()
        p.edit().putString("board_text", text).putLong("board_updated_ms", now).putString("board_by", by).putLong("board_version", version).commit()
        return JSONObject().put("text", text).put("updated_ms", now).put("updated_by", by).put("version", version)
    }

    // ------------------------------------------------------------ remote file browser (PC browses the phone)

    private fun fsRoot(): File {
        val root = if (Build.VERSION.SDK_INT >= 30 && Environment.isExternalStorageManager()) Environment.getExternalStorageDirectory()
        else (getExternalFilesDir(null) ?: filesDir)
        if (!root.exists()) root.mkdirs()
        return root
    }

    private fun fsRootEntry(): JSONObject = JSONObject()
        .put("name", "手机存储").put("path", fsRoot().canonicalPath).put("is_dir", true).put("size", 0).put("modified_ms", 0)

    private fun fsResolve(raw: String): File? {
        if (raw.isBlank()) return null
        return try {
            val root = fsRoot().canonicalFile
            val f = File(raw).canonicalFile
            if (f == root || f.path.startsWith(root.path + File.separator)) f else null
        } catch (_: Exception) { null }
    }

    private fun fsEntry(f: File): JSONObject? {
        return try {
            JSONObject().put("name", f.name).put("path", f.canonicalPath).put("is_dir", f.isDirectory)
                .put("size", if (f.isDirectory) 0 else f.length()).put("modified_ms", f.lastModified())
        } catch (_: Exception) { null }
    }

    private fun isHiddenEntry(f: File): Boolean = f.name.startsWith(".")

    private fun fsListing(raw: String, showHidden: Boolean = false): JSONObject? {
        val root = fsRoot().canonicalFile
        if (raw.isBlank()) {
            val arr = org.json.JSONArray().put(fsRootEntry())
            return JSONObject().put("path", "").put("parent", JSONObject.NULL).put("entries", arr)
        }
        val dir = fsResolve(raw) ?: return null
        if (!dir.isDirectory) return null
        val files = (dir.listFiles() ?: emptyArray()).filter { it.exists() && it.name != "." && it.name != ".." && (showHidden || !isHiddenEntry(it)) }
        val sorted = files.sortedWith(compareBy<File> { if (it.isDirectory) 0 else 1 }.thenBy { it.name.lowercase() })
        val arr = org.json.JSONArray()
        for (f in sorted) fsEntry(f)?.let { arr.put(it) }
        val parent: Any = if (dir == root) JSONObject.NULL else (dir.parentFile?.canonicalPath ?: JSONObject.NULL)
        return JSONObject().put("path", dir.canonicalPath).put("parent", parent).put("entries", arr)
    }

    private fun queryParam(query: String, key: String): String {
        for (kv in query.split('&')) {
            val ix = kv.indexOf('=')
            if (ix <= 0) continue
            if (kv.substring(0, ix) == key) {
                return try { URLDecoder.decode(kv.substring(ix + 1), "UTF-8") } catch (_: Exception) { "" }
            }
        }
        return ""
    }

    private fun safeName(name: String): String? {
        val t = name.trim()
        if (t.isEmpty() || t == "." || t == ".." || t.contains('/') || t.contains('\\') || t.contains(':')) return null
        return t
    }

    private fun deleteAny(f: File): Boolean = try { if (f.isDirectory) f.deleteRecursively() else f.delete() } catch (_: Exception) { false }

    private fun copyTree(from: File, to: File): Boolean {
        return try {
            if (from.isDirectory) {
                if (!to.exists() && !to.mkdirs()) return false
                (from.listFiles() ?: emptyArray()).all { copyTree(it, File(to, it.name)) }
            } else {
                from.inputStream().use { inp -> to.outputStream().use { o -> inp.copyTo(o) } }
                to.setLastModified(from.lastModified())
                true
            }
        } catch (_: Exception) { false }
    }

    private fun handleFs(method: String, path: String, query: String, body: ByteArray, out: OutputStream) {
        val root = fsRoot().canonicalFile
        when {
            method == "GET" && path == "/api/fs/roots" -> respond(out, 200, JSONObject().put("roots", org.json.JSONArray().put(fsRootEntry())).toString())
            method == "GET" && path == "/api/fs/list" -> {
                val showHidden = queryParam(query, "show_hidden").let { it == "1" || it == "true" || it == "yes" }
                val list = fsListing(queryParam(query, "path"), showHidden)
                if (list == null) respond(out, 403, JSONObject().put("error", "folder is outside shared storage").toString())
                else respond(out, 200, list.toString())
            }
            method == "GET" && path == "/api/fs/download" -> {
                val f = fsResolve(queryParam(query, "path"))
                if (f == null || !f.isFile) return respond(out, 404, JSONObject().put("error", "file not found").toString())
                try {
                    val head = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: ${f.length()}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
                    out.write(head.toByteArray(StandardCharsets.UTF_8))
                    f.inputStream().use { inp -> inp.copyTo(out, 64 * 1024) }
                    out.flush()
                } catch (_: Exception) {}
            }
            method == "POST" && path == "/api/fs/mkdir" -> {
                try {
                    val j = JSONObject(String(body, StandardCharsets.UTF_8))
                    val dir = fsResolve(j.optString("dir", ""))
                    val name = safeName(j.optString("name", ""))
                    if (dir == null || !dir.isDirectory) return respond(out, 403, JSONObject().put("error", "outside shared storage").toString())
                    if (name == null) return respond(out, 400, JSONObject().put("error", "invalid name").toString())
                    val target = File(dir, name)
                    if (target.exists()) return respond(out, 409, JSONObject().put("error", "already exists").toString())
                    if (target.mkdir()) respond(out, 200, JSONObject().put("entry", fsEntry(target)).toString())
                    else respond(out, 500, JSONObject().put("error", "cannot create folder").toString())
                } catch (e: Exception) {
                    respond(out, 400, JSONObject().put("error", e.message ?: "bad json").toString())
                }
            }
            method == "POST" && path == "/api/fs/rename" -> {
                try {
                    val j = JSONObject(String(body, StandardCharsets.UTF_8))
                    val from = fsResolve(j.optString("path", ""))
                    val name = safeName(j.optString("name", ""))
                    if (from == null || from == root) return respond(out, 403, JSONObject().put("error", "outside shared storage").toString())
                    if (name == null) return respond(out, 400, JSONObject().put("error", "invalid name").toString())
                    val dest = File(from.parentFile, name)
                    if (dest.canonicalPath != from.canonicalPath && dest.exists()) return respond(out, 409, JSONObject().put("error", "already exists").toString())
                    if (dest.canonicalPath == from.canonicalPath || from.renameTo(dest)) respond(out, 200, JSONObject().put("entry", fsEntry(dest)).toString())
                    else respond(out, 500, JSONObject().put("error", "cannot rename").toString())
                } catch (e: Exception) {
                    respond(out, 400, JSONObject().put("error", e.message ?: "bad json").toString())
                }
            }
            method == "GET" && path == "/api/fs/search" -> {
                val raw = queryParam(query, "path").trim()
                val q = queryParam(query, "q").trim().lowercase()
                val showHidden = queryParam(query, "show_hidden").let { it == "1" || it == "true" || it == "yes" }
                val dirs = if (raw.isEmpty()) listOf(root) else listOfNotNull(fsResolve(raw)?.takeIf { it.isDirectory })
                if (dirs.isEmpty()) return respond(out, 403, JSONObject().put("error", "folder is outside shared storage").toString())
                val arr = org.json.JSONArray()
                fun walk(d: File, depth: Int) {
                    if (depth > 8 || arr.length() >= 200) return
                    val kids = d.listFiles() ?: return
                    for (f in kids) {
                        if (arr.length() >= 200) return
                        if (!showHidden && isHiddenEntry(f)) continue
                        if (q.isNotEmpty() && f.name.lowercase().contains(q)) fsEntry(f)?.let { arr.put(it) }
                        if (f.isDirectory) walk(f, depth + 1)
                    }
                }
                if (q.isNotEmpty()) dirs.forEach { walk(it, 0) }
                val path = if (raw.isEmpty()) "" else dirs[0].canonicalPath
                respond(out, 200, JSONObject().put("path", path).put("parent", JSONObject.NULL).put("entries", arr).toString())
            }
            method == "POST" && path == "/api/fs/delete" -> {
                try {
                    val arr = JSONObject(String(body, StandardCharsets.UTF_8)).optJSONArray("paths") ?: org.json.JSONArray()
                    val failed = org.json.JSONArray()
                    var deleted = 0
                    for (i in 0 until arr.length()) {
                        val raw = arr.optString(i, "")
                        val f = fsResolve(raw)
                        if (f == null || f == root || !deleteAny(f)) failed.put(raw) else deleted++
                    }
                    respond(out, 200, JSONObject().put("deleted", deleted).put("failed", failed).toString())
                } catch (e: Exception) {
                    respond(out, 400, JSONObject().put("error", e.message ?: "bad json").toString())
                }
            }
            method == "POST" && path == "/api/fs/transfer" -> {
                try {
                    val j = JSONObject(String(body, StandardCharsets.UTF_8))
                    val toDir = fsResolve(j.optString("to_dir", ""))
                    if (toDir == null || !toDir.isDirectory) return respond(out, 403, JSONObject().put("error", "outside shared storage").toString())
                    val cut = j.optBoolean("cut", false)
                    val arr = j.optJSONArray("paths") ?: org.json.JSONArray()
                    val done = org.json.JSONArray()
                    val failed = org.json.JSONArray()
                    for (i in 0 until arr.length()) {
                        val raw = arr.optString(i, "")
                        val from = fsResolve(raw)
                        if (from == null || from == root || (from.isDirectory && (toDir == from || toDir.path.startsWith(from.path + File.separator)))) {
                            failed.put(raw)
                            continue
                        }
                        val dest = uniqueFile(toDir, from.name)
                        var ok = if (cut) {
                            if (from.renameTo(dest)) true else copyTree(from, dest) && deleteAny(from)
                        } else copyTree(from, dest)
                        if (ok) done.put(dest.canonicalPath) else failed.put(raw)
                    }
                    respond(out, 200, JSONObject().put("ok", failed.length() == 0).put("done", done).put("failed", failed).toString())
                } catch (e: Exception) {
                    respond(out, 400, JSONObject().put("error", e.message ?: "bad json").toString())
                }
            }
            else -> respond(out, 404, JSONObject().put("error", "not found").toString())
        }
    }

    private fun startReceive(out: OutputStream, text: String) {
        try {
            val j = JSONObject(text)
            val name = sanitizeName(j.optString("name", "phone-file"))
            val rel = sanitizeRel(j.optString("rel", ""))
            val size = j.optLong("size", 0)
            val mtime = j.optLong("mtime", 0)
            val destRaw = j.optString("dest_dir", "").trim()
            var dest: File? = null
            if (destRaw.isNotEmpty()) {
                val resolved = fsResolve(destRaw)
                if (resolved == null || !resolved.isDirectory) {
                    return respond(out, 403, JSONObject().put("error", "folder is outside the shared storage").toString())
                }
                dest = resolved
            }
            val id = UUID.randomUUID().toString().replace("-", "").take(16)
            val dir = File(cacheDir, "incoming").apply { mkdirs() }
            val temp = File(dir, "$id.part")
            FileOutputStream(temp).use { }
            pending[id] = Pending(name, rel, size, mtime, temp, 0, dest)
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
            val now = SystemClock.elapsedRealtime()
            val dt = now - p.speedSampleAt
            if (dt >= 400) {
                val inst = (p.received - p.speedSampleBytes).coerceAtLeast(0) * 1000L / dt
                p.speedBps = if (p.speedBps == 0L) inst else (p.speedBps * 2 + inst) / 3
                p.speedSampleAt = now
                p.speedSampleBytes = p.received
            }
            if (now - p.lastProgressAt >= 400 || (p.size > 0 && p.received >= p.size)) {
                p.lastProgressAt = now
                val pct = p.received * 100 / maxOf(1L, p.size)
                uploadState("正在接收 ${p.name}：${pct}% · ${speedText(p.speedBps)}/s")
            }
            respond(out, 200, JSONObject().put("received", p.received).toString())
        } catch (e: Exception) {
            respond(out, 500, JSONObject().put("error", e.message ?: "write failed").put("received", p.temp.length()).toString())
        }
    }

    private fun finishReceive(out: OutputStream, id: String) {
        val p = pending.remove(id) ?: return respond(out, 404, JSONObject().put("error", "unknown receive").toString())
        try {
            // User picked a receive folder: save directly in it, no extra date / sender subfolders.
            val custom = customRecvDir()
            val root = custom ?: saveRoot()
            val dir = p.dest ?: (if (custom != null || p.rel.isEmpty()) root else File(root, p.rel))
            if (!dir.exists() && !dir.mkdirs()) throw RuntimeException("无法创建保存目录")
            val dest = uniqueFile(dir, p.name)
            if (!p.temp.renameTo(dest)) {
                p.temp.inputStream().use { inp -> dest.outputStream().use { o -> inp.copyTo(o) } }
                p.temp.delete()
            }
            if (p.mtime > 0) dest.setLastModified(p.mtime)
            val elapsed = (SystemClock.elapsedRealtime() - p.startedAt).coerceAtLeast(1)
            val avg = (dest.length() * 1000L / elapsed).coerceAtLeast(0)
            TransferHistory.record(applicationContext, HistoryItem("receive", dest.name, dest.length(), true, dest.absolutePath, "", p.rel, System.currentTimeMillis(), elapsed, avg))
            showState("已收到：${dest.name}")
            uploadState("已收到：${dest.name}")
            respond(out, 200, JSONObject().put("path", dest.absolutePath).put("name", dest.name).toString())
        } catch (e: Exception) {
            try { p.temp.delete() } catch (_: Exception) {}
            respond(out, 500, JSONObject().put("error", e.message ?: "save failed").toString())
        }
    }

    private fun speedText(bytesPerSec: Long): String {
        if (bytesPerSec < 1024) return "$bytesPerSec B"
        val kb = bytesPerSec / 1024.0
        if (kb < 1024) return String.format(Locale.US, "%.1f KB", kb)
        val mb = kb / 1024.0
        return String.format(Locale.US, "%.2f MB", mb)
    }

    private fun customRecvDir(): File? {
        val custom = getSharedPreferences("files_phone", Context.MODE_PRIVATE).getString("recv_dir", "")?.trim() ?: ""
        if (custom.isEmpty()) return null
        val chosen = File(custom)
        return if (chosen.isDirectory && chosen.canWrite()) chosen else null
    }

    private fun saveRoot(): File {
        customRecvDir()?.let { return it }
        val dir = defaultRecvDir(applicationContext)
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
