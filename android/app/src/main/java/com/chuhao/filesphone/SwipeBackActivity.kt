package com.chuhao.filesphone

import android.app.Activity
import android.view.GestureDetector
import android.view.MotionEvent

/**
 * The one gesture layer for the whole app: every screen extends this, so a swipe means the same thing everywhere
 * and a new screen gets it for free instead of each page wiring its own detector.
 *
 * Both the swipe and the system back gesture call [onBackStep], which says whether it consumed the step:
 * - `true`: the screen went up one level (closed the settings page, left a folder) and stays open
 * - `false`: nothing above this screen, so the activity finishes as usual
 *
 * A right swipe is the step and a left swipe is ignored, so a stray horizontal drag can never throw a page away.
 */
open class SwipeBackActivity : Activity() {
    private val swipe by lazy {
        GestureDetector(this, object : GestureDetector.SimpleOnGestureListener() {
            override fun onFling(e1: MotionEvent?, e2: MotionEvent, velocityX: Float, velocityY: Float): Boolean {
                if (e1 == null) return false
                val dx = e2.x - e1.x
                val dy = e2.y - e1.y
                if (dx < swipeDp(90) || kotlin.math.abs(dx) < kotlin.math.abs(dy)) return false
                return onBackStep()
            }
        })
    }

    override fun dispatchTouchEvent(ev: MotionEvent): Boolean {
        swipe.onTouchEvent(ev)
        return super.dispatchTouchEvent(ev)
    }

    override fun onBackPressed() {
        if (!onBackStep()) super.onBackPressed()
    }

    /** One level up inside this screen; `false` when this screen has nothing above it. */
    open fun onBackStep(): Boolean = false

    protected fun swipeDp(v: Int): Int = (v * resources.displayMetrics.density).toInt()
}
