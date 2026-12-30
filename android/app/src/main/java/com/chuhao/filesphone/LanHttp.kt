package com.chuhao.filesphone

import java.io.BufferedInputStream
import java.io.BufferedOutputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.net.InetSocketAddress
import java.net.Socket
import java.net.URL
import java.nio.charset.StandardCharsets

/**
 * Minimal HTTP/1.1 client on a plain TCP socket, used for all PC communication.
 *
 * It always writes an exact Content-Length and never sends `Expect: 100-continue`, chunked encoding or implicit retries, so
 * the request on the wire is exactly what the PC server expects. (Android's HttpURLConnection in fixed-length streaming
 * mode closed the upload with "Broken pipe" on the NX712J / Android 15 test device.)
 */
object LanHttp {
    class Response(val code: Int, val body: String)

    @Throws(IOException::class)
    fun request(urlText: String, method: String, token: String?, contentType: String?, body: ByteArray?): Response {
        val url = URL(urlText)
        if (!url.protocol.equals("http", ignoreCase = true)) throw IOException("只支持局域网 http 地址")
        val host = url.host
        val port = if (url.port > 0) url.port else 80
        val path = (url.path.ifEmpty { "/" }) + (if (url.query != null) "?" + url.query else "")
        val payload = body ?: ByteArray(0)
        val socket = Socket()
        try {
            socket.connect(InetSocketAddress(host, port), 12000)
            socket.soTimeout = 120000
            socket.tcpNoDelay = true
            val out = BufferedOutputStream(socket.getOutputStream())
            val head = StringBuilder()
            head.append(method).append(' ').append(path).append(" HTTP/1.1\r\n")
            head.append("Host: ").append(host).append(':').append(port).append("\r\n")
            head.append("Connection: close\r\n")
            head.append("Accept: application/json, text/plain, */*\r\n")
            if (!token.isNullOrEmpty()) head.append("Authorization: Bearer ").append(token).append("\r\n")
            if (!contentType.isNullOrEmpty()) head.append("Content-Type: ").append(contentType).append("\r\n")
            if (method == "POST" || method == "PUT" || payload.isNotEmpty()) head.append("Content-Length: ").append(payload.size).append("\r\n")
            head.append("\r\n")
            out.write(head.toString().toByteArray(StandardCharsets.US_ASCII))
            if (payload.isNotEmpty()) {
                // Write in blocks so a close is attributed to the write stage rather than buffering a huge array at once.
                var offset = 0
                while (offset < payload.size) {
                    val n = minOf(64 * 1024, payload.size - offset)
                    out.write(payload, offset, n)
                    offset += n
                }
            }
            out.flush()

            val input = BufferedInputStream(socket.getInputStream())
            var code: Int
            var headers = HashMap<String, String>()
            while (true) {
                val status = readLine(input) ?: throw IOException("电脑没有返回 HTTP 状态行")
                val parts = status.split(' ', limit = 3)
                code = parts.getOrNull(1)?.toIntOrNull() ?: throw IOException("电脑返回了无效状态行：$status")
                headers = HashMap()
                while (true) {
                    val line = readLine(input) ?: break
                    if (line.isEmpty()) break
                    val ix = line.indexOf(':')
                    if (ix > 0) headers[line.substring(0, ix).trim().lowercase()] = line.substring(ix + 1).trim()
                }
                if (code in 100..199) continue
                break
            }
            val text = if (headers.containsKey("transfer-encoding") && headers["transfer-encoding"]!!.lowercase().contains("chunked")) {
                readChunked(input)
            } else {
                val len = headers["content-length"]?.toIntOrNull()
                if (len != null && len >= 0) {
                    val buf = ByteArray(len)
                    var got = 0
                    while (got < len) {
                        val n = input.read(buf, got, len - got)
                        if (n < 0) break
                        got += n
                    }
                    String(buf, 0, got, StandardCharsets.UTF_8)
                } else {
                    val bo = ByteArrayOutputStream()
                    val buf = ByteArray(8192)
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        bo.write(buf, 0, n)
                    }
                    String(bo.toByteArray(), StandardCharsets.UTF_8)
                }
            }
            return Response(code, text)
        } finally {
            try {
                socket.close()
            } catch (_: Exception) {
            }
        }
    }

    /**
     * Downloads a binary response straight to [dest] (used by "下载到手机"); returns the bytes written.
     * With [from] > 0 it asks the PC for the rest of the file (`Range`); when the PC ignores it and sends the whole
     * file, the target is rewritten from the start. [onProgress] receives (written, total) and [shouldStop] is
     * polled between blocks so the UI can cancel.
     */
    @Throws(IOException::class)
    fun download(
        urlText: String,
        token: String?,
        dest: File,
        from: Long = 0L,
        onProgress: ((Long, Long) -> Unit)? = null,
        shouldStop: (() -> Boolean)? = null,
    ): Long {
        val url = URL(urlText)
        if (!url.protocol.equals("http", ignoreCase = true)) throw IOException("只支持局域网 http 地址")
        val host = url.host
        val port = if (url.port > 0) url.port else 80
        val path = (url.path.ifEmpty { "/" }) + (if (url.query != null) "?" + url.query else "")
        val socket = Socket()
        try {
            socket.connect(InetSocketAddress(host, port), 12000)
            socket.soTimeout = 300000
            val out = BufferedOutputStream(socket.getOutputStream())
            val head = StringBuilder()
            head.append("GET ").append(path).append(" HTTP/1.1\r\n")
            head.append("Host: ").append(host).append(':').append(port).append("\r\n")
            head.append("Connection: close\r\n")
            if (!token.isNullOrEmpty()) head.append("Authorization: Bearer ").append(token).append("\r\n")
            if (from > 0) head.append("Range: bytes=").append(from).append("-\r\n")
            head.append("\r\n")
            out.write(head.toString().toByteArray(StandardCharsets.US_ASCII))
            out.flush()
            val input = BufferedInputStream(socket.getInputStream())
            var code = 0
            while (true) {
                val status = readLine(input) ?: throw IOException("电脑没有返回 HTTP 状态行")
                val parts = status.split(' ', limit = 3)
                code = parts.getOrNull(1)?.toIntOrNull() ?: throw IOException("电脑返回了无效状态行：$status")
                while (true) {
                    val line = readLine(input) ?: break
                    if (line.isEmpty()) break
                }
                if (code in 100..199) continue
                break
            }
            if (code == 401) throw IOException("电脑已取消信任，请重新配对")
            if (code != 200 && code != 206) throw IOException("下载失败（HTTP $code）")
            dest.parentFile?.mkdirs()
            val resuming = code == 206 && from > 0
            var total = if (resuming) from else 0L
            FileOutputStream(dest, resuming).use { f ->
                val buf = ByteArray(64 * 1024)
                while (true) {
                    if (shouldStop?.invoke() == true) throw IOException("已取消")
                    val n = input.read(buf)
                    if (n < 0) break
                    f.write(buf, 0, n)
                    total += n
                    onProgress?.invoke(total, -1L)
                }
            }
            return total
        } finally {
            try { socket.close() } catch (_: Exception) {}
        }
    }

    private fun readLine(input: BufferedInputStream): String? {
        val out = ByteArrayOutputStream()
        while (true) {
            val b = input.read()
            if (b < 0) return if (out.size() == 0) null else String(out.toByteArray(), StandardCharsets.ISO_8859_1)
            if (b == '\n'.code) break
            out.write(b)
        }
        val bytes = out.toByteArray()
        val len = if (bytes.isNotEmpty() && bytes[bytes.size - 1] == '\r'.code.toByte()) bytes.size - 1 else bytes.size
        return String(bytes, 0, len, StandardCharsets.ISO_8859_1)
    }

    private fun readChunked(input: BufferedInputStream): String {
        val bo = ByteArrayOutputStream()
        while (true) {
            val line = readLine(input) ?: break
            val size = line.substringBefore(';').trim().toIntOrNull(16) ?: 0
            if (size == 0) {
                while (true) {
                    val trailer = readLine(input) ?: break
                    if (trailer.isEmpty()) break
                }
                break
            }
            var left = size
            val buf = ByteArray(8192)
            while (left > 0) {
                val n = input.read(buf, 0, minOf(left, buf.size))
                if (n < 0) break
                bo.write(buf, 0, n)
                left -= n
            }
            readLine(input)
        }
        return String(bo.toByteArray(), StandardCharsets.UTF_8)
    }
}
