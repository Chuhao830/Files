package com.chuhao.filesphone

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.hardware.Camera
import android.os.Bundle
import android.os.SystemClock
import android.util.TypedValue
import android.view.Gravity
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.widget.FrameLayout
import android.widget.TextView
import android.widget.Toast
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import java.util.concurrent.atomic.AtomicBoolean

/** Camera preview that scans the PC's pairing QR code and returns its text. Uses the platform camera API plus ZXing core. */
class QrScanActivity : Activity(), SurfaceHolder.Callback {
    companion object {
        const val EXTRA_TEXT = "text"
        private const val REQ_CAMERA = 301
    }

    private var surfaceView: SurfaceView? = null
    private var camera: Camera? = null
    private val decoding = AtomicBoolean(false)
    private val reader = MultiFormatReader().apply {
        val hints = mapOf(
            DecodeHintType.TRY_HARDER to true,
            DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
        )
        setHints(hints)
    }
    @Volatile private var finished = false
    private var lastFrameAt = 0L

    override fun onCreate(savedInstanceState: Bundle?) {
        Theme.apply(this)
        super.onCreate(savedInstanceState)
        val root = FrameLayout(this).apply { setBackgroundColor(Color.BLACK) }
        surfaceView = SurfaceView(this).also {
            it.holder.addCallback(this)
            root.addView(it, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT))
        }
        val hint = TextView(this).apply {
            text = getString(R.string.s0127)
            setTextColor(Theme.textPrimary)
            textSize = 15f
            gravity = Gravity.CENTER
            setShadowLayer(4f, 0f, 1f, Color.BLACK)
            setPadding(dp(16), dp(18), dp(16), dp(18))
        }
        root.addView(hint, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM))
        setContentView(root)
        if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(arrayOf(Manifest.permission.CAMERA), REQ_CAMERA)
        }
    }

    private fun dp(v: Int): Int = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v.toFloat(), resources.displayMetrics).toInt()

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQ_CAMERA) {
            if (grantResults.isNotEmpty() && grantResults[0] == PackageManager.PERMISSION_GRANTED) {
                openCamera()
            } else {
                Toast.makeText(this, "没有相机权限，无法扫码；可以改用「自动查找电脑」或手填地址", Toast.LENGTH_LONG).show()
                finish()
            }
        }
    }

    private fun openCamera() {
        if (camera != null || finished) return
        try {
            val c = Camera.open()
            val params = c.parameters
            params.previewFormat = android.graphics.ImageFormat.NV21
            val sizes = params.supportedPreviewSizes ?: emptyList()
            val chosen = sizes.filter { it.width <= 1280 && it.height <= 960 && it.width >= 640 }
                .maxByOrNull { it.width * it.height } ?: sizes.minByOrNull { it.width * it.height }
            if (chosen != null) params.setPreviewSize(chosen.width, chosen.height)
            val focusModes = params.supportedFocusModes ?: emptyList()
            if (focusModes.contains(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE)) params.focusMode = Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE
            else if (focusModes.contains(Camera.Parameters.FOCUS_MODE_CONTINUOUS_VIDEO)) params.focusMode = Camera.Parameters.FOCUS_MODE_CONTINUOUS_VIDEO
            c.parameters = params
            c.setPreviewDisplay(surfaceView?.holder)
            val info = Camera.CameraInfo()
            Camera.getCameraInfo(0, info)
            val rotation = if (info.facing == Camera.CameraInfo.CAMERA_FACING_FRONT) (360 - info.orientation) % 360 else info.orientation
            c.setDisplayOrientation(rotation)
            c.setPreviewCallback { data, cam -> onFrame(data, cam) }
            c.startPreview()
            camera = c
        } catch (e: Exception) {
            Toast.makeText(this, "无法打开相机：${e.message ?: "相机不可用"}", Toast.LENGTH_LONG).show()
            finish()
        }
    }

    private fun onFrame(data: ByteArray, cam: Camera) {
        if (finished || decoding.get()) return
        val now = SystemClock.elapsedRealtime()
        if (now - lastFrameAt < 180) return
        lastFrameAt = now
        if (!decoding.compareAndSet(false, true)) return
        try {
            val size = cam.parameters.previewSize ?: return
            val w = size.width
            val h = size.height
            if (data.size < w * h) return
            val source = PlanarYUVLuminanceSource(data, w, h, 0, 0, w, h, false)
            val bitmap = BinaryBitmap(HybridBinarizer(source))
            val result = reader.decodeWithState(bitmap)
            val text = result.text
            if (!text.isNullOrBlank()) {
                finished = true
                runOnUiThread {
                    val out = Intent().putExtra(EXTRA_TEXT, text)
                    setResult(RESULT_OK, out)
                    finish()
                }
            }
        } catch (_: Exception) {
            try {
                reader.reset()
            } catch (_: Exception) {
            }
        } finally {
            decoding.set(false)
        }
    }

    private fun releaseCamera() {
        val c = camera
        camera = null
        if (c != null) {
            try {
                c.setPreviewCallback(null)
            } catch (_: Exception) {
            }
            try {
                c.stopPreview()
            } catch (_: Exception) {
            }
            try {
                c.release()
            } catch (_: Exception) {
            }
        }
    }

    override fun onPause() {
        super.onPause()
        releaseCamera()
        if (!finished) finish()
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        if (checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) openCamera()
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {}
    override fun surfaceDestroyed(holder: SurfaceHolder) { releaseCamera() }
}
