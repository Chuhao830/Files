package com.chuhao.filesphone

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView

/**
 * Settings row with a switch drawn by us. The platform Switch was showing broken thumb/track artwork on some ROMs
 * under the themed palette, so the switch is two rounded shapes in Theme colours and cannot be mis-rendered.
 */
class ToggleRow(context: Context, label: String, initial: Boolean = false, private val onChange: (Boolean) -> Unit) : LinearLayout(context) {
    private val labelView = TextView(context)
    private val switchView = SwitchView(context, initial)

    init {
        orientation = HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        setPadding(0, dp(10), 0, dp(2))
        labelView.text = label
        labelView.textSize = 13f
        labelView.setTextColor(Theme.textPrimary)
        addView(labelView, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        addView(switchView, LayoutParams(dp(46), dp(26)))
        setOnClickListener { switchView.toggle() }
        switchView.onChange = { checked -> onChange(checked) }
    }

    fun setChecked(value: Boolean) {
        switchView.setChecked(value, notify = false)
    }

    fun isChecked(): Boolean = switchView.checked

    private fun dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()

    private class SwitchView(context: Context, initial: Boolean) : View(context) {
        var checked = initial
            private set
        var onChange: ((Boolean) -> Unit)? = null
        private val track = Paint(Paint.ANTI_ALIAS_FLAG)
        private val thumb = Paint(Paint.ANTI_ALIAS_FLAG)

        fun toggle() = setChecked(!checked, notify = true)

        fun setChecked(value: Boolean, notify: Boolean) {
            if (checked == value) return
            checked = value
            invalidate()
            if (notify) onChange?.invoke(value)
        }

        override fun onDraw(canvas: Canvas) {
            val h = height.toFloat()
            val w = width.toFloat()
            val pad = h * 0.08f
            track.color = if (checked) Theme.accent else Theme.chip
            val rect = RectF(pad, pad, w - pad, h - pad)
            canvas.drawRoundRect(rect, rect.height() / 2f, rect.height() / 2f, track)
            val r = (h - pad * 2) / 2f - h * 0.06f
            val cx = if (checked) w - pad - r - h * 0.06f else pad + r + h * 0.06f
            thumb.color = if (checked) Theme.onAccent else Theme.card
            canvas.drawCircle(cx, h / 2f, r, thumb)
            if (!checked) {
                thumb.style = Paint.Style.STROKE
                thumb.strokeWidth = h * 0.04f
                thumb.color = Theme.divider
                canvas.drawCircle(cx, h / 2f, r, thumb)
                thumb.style = Paint.Style.FILL
            }
        }
    }
}
