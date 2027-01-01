package com.chuhao.filesphone

import android.app.Activity
import android.content.Context
import android.content.res.Configuration
import android.graphics.Color

/**
 * One palette for the whole app: light and dark values of the same tokens, so every screen
 * reads its colours from here instead of writing `Color.rgb(...)` of its own. The mode is a
 * setting (`theme_mode`): "system" follows the phone, "light"/"dark" pin one palette.
 */
object Theme {
    const val MODE_SYSTEM = "system"
    const val MODE_LIGHT = "light"
    const val MODE_DARK = "dark"

    @Volatile
    var dark: Boolean = false

    fun mode(ctx: Context): String = ctx.getSharedPreferences("files_phone", Context.MODE_PRIVATE).getString("theme_mode", MODE_SYSTEM) ?: MODE_SYSTEM

    fun apply(ctx: Context) {
        dark = when (mode(ctx)) {
            MODE_DARK -> true
            MODE_LIGHT -> false
            else -> (ctx.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
        }
        // The manifest has to declare one static theme, so platform widgets (AlertDialog, the
        // spinner, the text selection handles) would stay light in dark mode. Applying the matching
        // platform theme here makes the whole activity follow the same mode as our own palette.
        if (ctx is Activity) {
            ctx.setTheme(if (dark) android.R.style.Theme_Material_NoActionBar else android.R.style.Theme_Material_Light_NoActionBar)
        }
    }

    fun setMode(ctx: Context, value: String) {
        ctx.getSharedPreferences("files_phone", Context.MODE_PRIVATE).edit().putString("theme_mode", value).apply()
        apply(ctx)
    }

    private fun pick(light: Int, night: Int): Int = if (dark) night else light

    val bg get() = pick(Color.rgb(243, 245, 249), Color.rgb(20, 22, 26))
    val card get() = pick(Color.rgb(250, 251, 253), Color.rgb(32, 35, 42))
    val cardAlt get() = pick(Color.rgb(246, 248, 252), Color.rgb(38, 42, 50))
    val textPrimary get() = pick(Color.rgb(27, 31, 39), Color.rgb(236, 238, 242))
    val textSecondary get() = pick(Color.rgb(100, 110, 126), Color.rgb(170, 178, 190))
    val textBody get() = pick(Color.rgb(60, 72, 90), Color.rgb(206, 214, 226))
    val textMuted get() = pick(Color.rgb(110, 120, 135), Color.rgb(150, 158, 172))
    val textFieldHint get() = pick(Color.rgb(130, 140, 155), Color.rgb(132, 140, 154))
    val accent get() = pick(Color.rgb(37, 99, 235), Color.rgb(96, 145, 255))
    val onAccent get() = pick(Color.WHITE, Color.rgb(12, 18, 30))
    val chip get() = pick(Color.rgb(232, 237, 247), Color.rgb(44, 48, 56))
    val chipText get() = pick(Color.rgb(36, 48, 68), Color.rgb(222, 228, 238))
    val divider get() = pick(Color.rgb(236, 240, 246), Color.rgb(54, 58, 66))
    val infoBg get() = pick(Color.rgb(232, 240, 255), Color.rgb(28, 38, 58))
    val infoText get() = pick(Color.rgb(30, 58, 138), Color.rgb(150, 180, 255))
    val green get() = pick(Color.rgb(21, 128, 61), Color.rgb(74, 222, 128))
    val red get() = pick(Color.rgb(185, 28, 28), Color.rgb(248, 113, 113))
    val warn get() = pick(Color.rgb(245, 158, 11), Color.rgb(251, 191, 36))
    val selectedChip get() = pick(Color.rgb(219, 234, 254), Color.rgb(40, 56, 88))
}
