package com.chuhao.filesphone

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/** Restarts the receive side after a reboot when the user enabled it in settings and a PC is still paired. */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent?) {
        if (intent?.action != Intent.ACTION_BOOT_COMPLETED) return
        val prefs = context.getSharedPreferences("files_phone", Context.MODE_PRIVATE)
        if (!prefs.getBoolean("boot_autostart", false)) return
        val server = prefs.getString("server", "") ?: ""
        val token = prefs.getString("token", "") ?: ""
        if (server.isEmpty() || token.isEmpty()) return
        try {
            ReceiveService.start(context)
        } catch (_: Exception) {
        }
        if (UploadQueue.load(context).isNotEmpty()) {
            try {
                UploadService.start(context)
            } catch (_: Exception) {
            }
        }
    }
}
