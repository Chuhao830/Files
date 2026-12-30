package com.chuhao.filesphone

import android.content.Context
import android.os.Build

/** The name this phone shows on the PC: the user-set name, otherwise the model. */
object DeviceInfo {
    fun name(ctx: Context): String {
        val custom = ctx.getSharedPreferences("files_phone", Context.MODE_PRIVATE).getString("device_name", "") ?: ""
        return if (custom.isBlank()) (Build.MODEL ?: "Android 手机") else custom.trim()
    }

    fun set(ctx: Context, value: String) {
        ctx.getSharedPreferences("files_phone", Context.MODE_PRIVATE).edit().putString("device_name", value.trim()).apply()
    }
}
