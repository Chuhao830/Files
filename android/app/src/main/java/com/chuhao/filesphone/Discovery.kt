package com.chuhao.filesphone

import android.content.Context
import android.net.wifi.WifiManager
import org.json.JSONObject
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.NetworkInterface
import java.net.SocketTimeoutException

/** Finds the PC running Files on the same Wi-Fi through a UDP broadcast answered by the PC's discovery responder. */
object Discovery {
    data class Found(val server: String, val name: String)

    private const val DISCOVERY_PORT = 53370
    private const val PROBE = "FILES_DISCOVER_V1"

    fun find(ctx: Context, timeoutMs: Long = 2800): Found? {
        val wifi = ctx.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
        val lock = try {
            wifi?.createMulticastLock("files-phone-discovery")?.apply {
                setReferenceCounted(false)
                acquire()
            }
        } catch (_: Exception) {
            null
        }
        try {
            DatagramSocket().use { socket ->
                socket.broadcast = true
                val targets = LinkedHashSet<InetAddress>()
                try {
                    targets.add(InetAddress.getByName("255.255.255.255"))
                } catch (_: Exception) {
                }
                try {
                    val interfaces = java.util.Collections.list(NetworkInterface.getNetworkInterfaces())
                    for (ni in interfaces) {
                        if (!ni.isUp || ni.isLoopback) continue
                        for (ia in ni.interfaceAddresses) {
                            val addr = ia.address
                            val bcast = ia.broadcast
                            if (addr is Inet4Address && bcast != null) targets.add(bcast)
                        }
                    }
                } catch (_: Exception) {
                }
                val payload = PROBE.toByteArray(Charsets.UTF_8)
                for (target in targets) {
                    try {
                        socket.send(DatagramPacket(payload, payload.size, target, DISCOVERY_PORT))
                    } catch (_: Exception) {
                    }
                }
                val deadline = System.currentTimeMillis() + timeoutMs
                while (System.currentTimeMillis() < deadline) {
                    val left = (deadline - System.currentTimeMillis()).toInt()
                    if (left <= 0) break
                    socket.soTimeout = left
                    val buf = ByteArray(1024)
                    val packet = DatagramPacket(buf, buf.size)
                    try {
                        socket.receive(packet)
                    } catch (_: SocketTimeoutException) {
                        break
                    } catch (_: Exception) {
                        continue
                    }
                    val text = String(packet.data, 0, packet.length, Charsets.UTF_8)
                    try {
                        val j = JSONObject(text)
                        if (j.optString("service") != "files-phone") continue
                        val port = j.optInt("port", 0)
                        if (port <= 0) continue
                        val host = packet.address.hostAddress ?: continue
                        if (host.contains(':')) continue // IPv4 LAN only
                        val name = j.optString("name", "电脑")
                        return Found("http://$host:$port/", name)
                    } catch (_: Exception) {
                    }
                }
            }
        } catch (_: Exception) {
        } finally {
            try {
                lock?.release()
            } catch (_: Exception) {
            }
        }
        return null
    }
}
