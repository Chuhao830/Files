package com.chuhao.filesphone

import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import java.io.File
import java.util.Locale

/**
 * The one place for the small UI helpers every screen used to copy: dp conversion, a rounded
 * background, the corner radii, the byte-size text and the button styling. Keeping them here stops
 * the same kind of row / button / card from being drawn with a different radius, text size or
 * "1.50 GB / 1.5 GB" on each screen.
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

    /** Smaller buttons inside dialogs and list rows still share the palette and radius. */
    const val COMPACT_TEXT_SP = 12f

    /**
     * The single button look: every screen (Button or TextView used as a button) goes through here,
     * so primary/secondary colours, radius, text size and padding cannot drift apart.
     */
    fun styleButton(v: TextView, ctx: Context, primary: Boolean, compact: Boolean = false): TextView {
        if (v is Button) {
            v.isAllCaps = false
            v.stateListAnimator = null
            v.minHeight = 0
            v.minimumHeight = 0
            v.minWidth = 0
            v.minimumWidth = 0
        }
        v.textSize = if (compact) COMPACT_TEXT_SP else BUTTON_TEXT_SP
        v.setTextColor(if (primary) Theme.onAccent else Theme.chipText)
        v.background = ctx.rounded(if (primary) Theme.accent else Theme.chip, BUTTON_RADIUS_DP)
        val h = if (compact) 8 else 12
        val vert = if (compact) 6 else 10
        v.setPadding(ctx.dp(h), ctx.dp(vert), ctx.dp(h), ctx.dp(vert))
        return v
    }
}

/** Normal button. */
fun Context.button(text: String, primary: Boolean = false): Button =
    Ui.styleButton(Button(this).apply { this.text = text }, this, primary) as Button

/** Smaller button for dialogs and dense rows. */
fun Context.compactButton(text: String, primary: Boolean = false): Button =
    Ui.styleButton(Button(this).apply { this.text = text }, this, primary, compact = true) as Button

/**
 * A TextView used as a button in the bottom bar. It needs MATCH_PARENT height and an optional
 * weight, which is why it is a TextView rather than a Button; the look is still Ui.styleButton.
 */
fun Context.chipButton(text: String, primary: Boolean, weighted: Boolean, click: () -> Unit): TextView =
    TextView(this).apply {
        this.text = text
        gravity = Gravity.CENTER
        isClickable = true
        isFocusable = true
        Ui.styleButton(this, this@chipButton, primary)
        layoutParams = LinearLayout.LayoutParams(
            if (weighted) 0 else LinearLayout.LayoutParams.WRAP_CONTENT,
            LinearLayout.LayoutParams.MATCH_PARENT,
            if (weighted) 1f else 0f
        ).apply { leftMargin = dp(3); rightMargin = dp(3) }
        setOnClickListener { click() }
    }

/** One hidden-file rule for every screen and the HTTP file API: dot-prefixed names are hidden. */
object Hidden {
    fun of(name: String): Boolean = name.startsWith(".")
    fun of(f: File): Boolean = of(f.name)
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
