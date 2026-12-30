package com.chuhao.filesphone

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities

/** "只在 Wi‑Fi 下传输": when enabled, transfers refuse to start on mobile data or without Wi‑Fi. */
object NetGuard {
    fun onWifi(ctx: Context): Boolean {
        return try {
            val cm = ctx.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
            val net = cm.activeNetwork ?: return false
            val caps = cm.getNetworkCapabilities(net) ?: return false
            caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) || caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
        } catch (_: Exception) {
            true
        }
    }

    fun blocked(ctx: Context): Boolean {
        val wifiOnly = ctx.getSharedPreferences("files_phone", Context.MODE_PRIVATE).getBoolean("wifi_only", false)
        return wifiOnly && !onWifi(ctx)
    }

    const val MESSAGE = "已开启「只在 Wi‑Fi 下传输」：当前不在 Wi‑Fi，传输不会开始"
}
