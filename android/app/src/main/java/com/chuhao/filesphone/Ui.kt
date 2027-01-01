package com.chuhao.filesphone

import android.content.Context
import android.graphics.drawable.GradientDrawable
import java.util.Locale

/**
 * The one place for the small UI helpers every screen used to copy: dp conversion, a rounded
 * background, the corner radii and the byte-size text. Keeping them here stops the same kind of
 * row / button / card from being drawn with a different radius or a different "1.50 GB / 1.5 GB"
 * on each screen.
 */
fun Context.dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()

fun Context.rounded(color: Int, radiusDp: Int): GradientDrawable = GradientDrawable().apply {
    shape = GradientDrawable.RECTANGLE
    cornerRadius = dp(radiusDp).toFloat()
    setColor(color)
}

object Ui {
    /** Buttons, chips and their selected states. */
    const val BUTTON_RADIUS_DP = 8

    /** Cards, panels and list rows. */
    const val CARD_RADIUS_DP = 10

    /** Dots and pills (far past half the height on purpose). */
    const val PILL_RADIUS_DP = 99

    /** All buttons use this one text size. */
    const val BUTTON_TEXT_SP = 13f
}

object Format {
    /** "512 B", "1.2 KB", "1.5 GB", "2.0 TB": one rule for the whole app, including services. */
    fun size(bytes: Long): String {
        val units = arrayOf("B", "KB", "MB", "GB", "TB")
        var v = bytes.toDouble()
        var i = 0
        while (v >= 1024 && i < units.size - 1) {
            v /= 1024
            i++
        }
        return if (i == 0) "${v.toLong()} ${units[i]}" else String.format(Locale.US, "%.1f %s", v, units[i])
    }
}
