package com.chuhao.filesphone

import android.app.Activity
import android.content.BroadcastReceiver
import android.content.ContentResolver
import android.content.ContentUris
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.text.InputType
import android.view.View
import android.widget.Button
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStreamReader
import java.net.HttpURLConnection
import java.net.URL
import java.nio.charset.StandardCharsets
import java.util.UUID

/**
 * Files phone companion: pair once with the address and 6-digit code shown on the PC, then send any file or folder through the
 * system file picker (SAF) or the photo/video library. Pairing keeps a token on the phone and a trusted-device entry on the PC,
 * so later sends need no code or QR scan. Transfers run in [UploadService] (foreground service) and survive screen lock.
 */
class MainActivity : Activity() {
    companion object {
        private const val REQ_PICK_FILES = 101
        private const val REQ_PICK_FOLDER = 102
    }

    private lateinit var status: TextView
    private lateinit var serverEdit: EditText
    private lateinit var codeEdit: EditText
    private lateinit var pairBtn: Button
    private lateinit var filesBtn: Button
    private lateinit var folderBtn: Button
    private lateinit var albumBtn: Button
    private lateinit var logView: TextView
    private var trusted = false

    private val prefs by lazy { getSharedPreferences("files_phone", Context.MODE_PRIVATE) }

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            val text = intent?.getStringExtra(UploadService.EXTRA_TEXT) ?: return
            appendLog(text)
            status.text = text
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= 33) requestPermissions(arrayOf("android.permission.POST_NOTIFICATIONS"), 1)
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.rgb(243, 245, 249))
            setPadding(dp(16), dp(16), dp(16), dp(16))
            fitsSystemWindows = true
        }

        // Header: the Files logo and the app name.
        val header = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = android.view.Gravity.CENTER_VERTICAL }
        header.addView(ImageView(this).apply {
            setImageResource(R.mipmap.ic_launcher)
            layoutParams = LinearLayout.LayoutParams(dp(46), dp(46)).apply { rightMargin = dp(12) }
        })
        val heading = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        heading.addView(TextView(this).apply {
            text = "Files 手机传输"
            textSize = 21f
            setTextColor(Color.rgb(27, 31, 39))
            setTypeface(Typeface.DEFAULT_BOLD)
        })
        heading.addView(TextView(this).apply {
            text = "仅 Wi‑Fi 局域网 · 锁屏不断传 · 信任设备免重复配对"
            textSize = 12f
            setTextColor(Color.rgb(100, 110, 126))
            setPadding(0, dp(2), 0, 0)
        })
        header.addView(heading)
        root.addView(header, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(12) })

        // Connection state
        status = TextView(this).apply {
            text = "尚未连接电脑"
            textSize = 13f
            setTextColor(Color.rgb(30, 58, 138))
            background = rounded(Color.rgb(232, 240, 255), 10)
            setPadding(dp(12), dp(10), dp(12), dp(10))
        }
        root.addView(status, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(12) })

        // Pairing card
        val connectCard = card()
        connectCard.addView(cardTitle("连接电脑"))
        connectCard.addView(TextView(this).apply {
            text = "首次输入电脑设置页显示的地址和 6 位配对码；配对后本机会被记住为信任设备。"
            textSize = 12f
            setTextColor(Color.rgb(100, 110, 126))
            setPadding(0, dp(2), 0, dp(8))
        })
        serverEdit = EditText(this).apply {
            hint = "电脑地址，例如 http://192.168.1.20:51234/"
            textSize = 14f
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            setText(prefs.getString("server", "") ?: "")
            setSingleLine()
        }
        connectCard.addView(serverEdit)
        codeEdit = EditText(this).apply {
            hint = "首次配对码（6 位数字）"
            textSize = 14f
            inputType = InputType.TYPE_CLASS_NUMBER
            setSingleLine()
        }
        connectCard.addView(codeEdit)
        pairBtn = styledButton("配对并信任这台手机", true)
        connectCard.addView(pairBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(8) })
        root.addView(connectCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(12) })

        // Actions card
        val actionsCard = card()
        actionsCard.addView(cardTitle("发送文件到电脑"))
        filesBtn = styledButton("选择任意文件发送", true)
        folderBtn = styledButton("选择任意文件夹发送", false)
        albumBtn = styledButton("导入相册照片和视频", false)
        actionsCard.addView(filesBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(10) })
        actionsCard.addView(folderBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(8) })
        actionsCard.addView(albumBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(8) })
        actionsCard.addView(TextView(this).apply {
            text = "支持任意文件/文件夹（系统文件选择器），传输中锁屏或切到后台也会继续，断线后自动续传。"
            textSize = 12f
            setTextColor(Color.rgb(100, 110, 126))
            setPadding(0, dp(10), 0, 0)
        })
        root.addView(actionsCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(12) })

        // Transfer log card
        val logCard = card()
        logCard.addView(cardTitle("传输记录"))
        logView = TextView(this).apply {
            text = "暂无传输记录"
            textSize = 13f
            setTextColor(Color.rgb(70, 80, 95))
            setTextIsSelectable(true)
            setLineSpacing(dp(2).toFloat(), 1f)
        }
        val scroll = ScrollView(this).apply { isFillViewport = true; addView(logView) }
        logCard.addView(scroll, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f).apply { topMargin = dp(8) })
        root.addView(logCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f))
        setContentView(root)

        pairBtn.setOnClickListener { pair() }
        filesBtn.setOnClickListener { pickFiles() }
        folderBtn.setOnClickListener { pickFolder() }
        albumBtn.setOnClickListener { importAlbum() }
        setTrustedUi(false)
        if ((prefs.getString("server", "") ?: "").isNotEmpty() && (prefs.getString("token", "") ?: "").isNotEmpty()) checkTrusted()
    }

    private fun dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()

    private fun rounded(color: Int, radiusDp: Int): GradientDrawable = GradientDrawable().apply {
        shape = GradientDrawable.RECTANGLE
        cornerRadius = dp(radiusDp).toFloat()
        setColor(color)
    }

    private fun card(): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        background = rounded(Color.WHITE, 14)
        setPadding(dp(14), dp(14), dp(14), dp(14))
        elevation = dp(1).toFloat()
    }

    private fun cardTitle(text: String): TextView = TextView(this).apply {
        this.text = text
        textSize = 15f
        setTextColor(Color.rgb(27, 31, 39))
        setTypeface(Typeface.DEFAULT_BOLD)
    }

    private fun styledButton(text: String, primary: Boolean): Button = Button(this).apply {
        this.text = text
        isAllCaps = false
        textSize = 15f
        stateListAnimator = null
        background = rounded(if (primary) Color.rgb(37, 99, 235) else Color.rgb(232, 237, 247), 10)
        setTextColor(if (primary) Color.WHITE else Color.rgb(36, 48, 68))
        setPadding(dp(12), dp(11), dp(12), dp(11))
        minHeight = 0
        minimumHeight = 0
    }

    override fun onStart() {
        super.onStart()
        val f = IntentFilter(UploadService.ACTION_STATE)
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(receiver, f, Context.RECEIVER_NOT_EXPORTED) else registerReceiver(receiver, f)
    }

    override fun onStop() {
        super.onStop()
        try {
            unregisterReceiver(receiver)
        } catch (_: Exception) {
        }
    }

    private fun setTrustedUi(on: Boolean) {
        trusted = on
        status.text = if (on) "已信任此电脑，下次直接选择文件发送，无需再扫码或输入配对码。" else "首次使用：输入电脑设置页显示的地址和配对码。"
        codeEdit.visibility = if (on) View.GONE else View.VISIBLE
        pairBtn.visibility = if (on) View.GONE else View.VISIBLE
        serverEdit.isEnabled = !on
        filesBtn.isEnabled = on; folderBtn.isEnabled = on; albumBtn.isEnabled = on
        filesBtn.alpha = if (on) 1f else 0.45f; folderBtn.alpha = filesBtn.alpha; albumBtn.alpha = filesBtn.alpha
    }

    private fun appendLog(s: String) {
        runOnUiThread {
            var cur = logView.text.toString()
            if (cur == "暂无传输记录") cur = ""
            logView.text = ((s + "\n" + cur).take(6000)).trimEnd()
        }
    }

    private fun base(): String {
        var b = serverEdit.text.toString().trim()
        if (b.isNotEmpty() && !b.startsWith("http://") && !b.startsWith("https://")) b = "http://$b"
        return b.trimEnd('/')
    }

    private fun checkTrusted() {
        val base = base(); val token = prefs.getString("token", "") ?: ""
        if (base.isEmpty() || token.isEmpty()) { setTrustedUi(false); return }
        Thread {
            try {
                val (code, text) = request("GET", "$base/api/me", token, null, ByteArray(0))
                runOnUiThread {
                    if (code == 200) {
                        val j = JSONObject(text)
                        setTrustedUi(true)
                        status.text = "已连接 ${j.optString("name", "电脑")}（信任设备：${j.optString("device", Build.MODEL)}）"
                    } else {
                        prefs.edit().remove("token").apply()
                        setTrustedUi(false)
                        status.text = "需要重新配对：电脑已移除这台手机的信任。"
                    }
                }
            } catch (e: Exception) {
                runOnUiThread { setTrustedUi(false); status.text = "连接不到电脑：${e.message ?: "请确认同一 Wi‑Fi 且电脑已开启手机传输"}" }
            }
        }.start()
    }

    private var deviceId: String
        get() {
            var id = prefs.getString("device_id", "") ?: ""
            if (id.isEmpty()) {
                id = UUID.randomUUID().toString()
                prefs.edit().putString("device_id", id).apply()
            }
            return id
        }
        set(v) {
            prefs.edit().putString("device_id", v).apply()
        }

    private fun pair() {
        val base = base(); val code = codeEdit.text.toString().trim()
        if (base.isEmpty() || code.isEmpty()) { status.text = "请填写地址和配对码"; return }
        status.text = "正在配对…"
        Thread {
            try {
                val body = JSONObject().put("code", code).put("name", Build.MODEL ?: "Android 手机").put("device_id", deviceId).toString().toByteArray(StandardCharsets.UTF_8)
                val (rc, text) = request("POST", "$base/api/pair", null, "application/json", body)
                runOnUiThread {
                    if (rc == 200) {
                        val j = JSONObject(text)
                        prefs.edit().putString("server", base + "/").putString("token", j.getString("token")).putString("device_name", j.optString("name", Build.MODEL)).putString("device_id", j.optString("device_id", deviceId)).apply()
                        setTrustedUi(true)
                        status.text = "配对成功，已加入信任设备；以后不用再扫码或输入配对码。"
                    } else {
                        status.text = if (rc == 403) "配对码不对，请核对电脑上显示的 6 位数字" else "配对失败（$rc）"
                    }
                }
            } catch (e: Exception) {
                runOnUiThread { status.text = "配对失败：${e.message ?: "网络错误"}" }
            }
        }.start()
    }

    // ---------------------------------------------------------------- SAF pickers

    private fun pickFiles() {
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
        }
        startActivityForResult(i, REQ_PICK_FILES)
    }

    private fun pickFolder() {
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
        }
        startActivityForResult(i, REQ_PICK_FOLDER)
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (resultCode != RESULT_OK || data == null) return
        when (requestCode) {
            REQ_PICK_FILES -> {
                val uris = mutableListOf<Uri>()
                val clip = data.clipData
                if (clip != null) {
                    for (i in 0 until clip.itemCount) clip.getItemAt(i).uri?.let { uris.add(it) }
                } else data.data?.let { uris.add(it) }
                Thread {
                    for (u in uris) {
                        keep(u)
                        UploadQueue.add(applicationContext, u)
                    }
                    runOnUiThread {
                        appendLog("已加入 ${uris.size} 个文件到传输队列")
                        if (uris.isNotEmpty()) UploadService.start(applicationContext)
                    }
                }.start()
            }
            REQ_PICK_FOLDER -> {
                val tree = data.data ?: return
                try {
                    contentResolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                } catch (_: Exception) {
                }
                status.text = "正在读取文件夹…"
                Thread {
                    var count = 0
                    fun walk(docUri: Uri) {
                        val docId = DocumentsContract.getDocumentId(docUri)
                        val children = DocumentsContract.buildChildDocumentsUriUsingTree(docUri, docId)
                        contentResolver.query(children, arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_MIME_TYPE), null, null, null)?.use { c ->
                            while (c.moveToNext()) {
                                val id = c.getString(0)
                                val mime = c.getString(1) ?: ""
                                val child = DocumentsContract.buildDocumentUriUsingTree(docUri, id)
                                if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                                    walk(child)
                                } else {
                                    try {
                                        contentResolver.takePersistableUriPermission(child, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                                    } catch (_: Exception) {
                                    }
                                    UploadQueue.add(applicationContext, child)
                                    count++
                                }
                            }
                        }
                    }
                    walk(DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree)))
                    runOnUiThread {
                        status.text = "文件夹里 $count 个文件已加入队列"
                        appendLog("已加入文件夹的 $count 个文件")
                        if (count > 0) UploadService.start(applicationContext)
                    }
                }.start()
            }
        }
    }

    private fun keep(u: Uri) {
        try {
            contentResolver.takePersistableUriPermission(u, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        } catch (_: Exception) {
        }
    }

    private fun importAlbum() {
        status.text = "正在读取相册…"
        Thread {
            var count = 0
            try {
                val cr: ContentResolver = contentResolver
                val col = MediaStore.Files.getContentUri("external")
                val sel = "${MediaStore.Files.FileColumns.MEDIA_TYPE} IN (?, ?)"
                val args = arrayOf(MediaStore.Files.FileColumns.MEDIA_TYPE_IMAGE.toString(), MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO.toString())
                cr.query(col, arrayOf(MediaStore.Files.FileColumns._ID), sel, args, "${MediaStore.Files.FileColumns.DATE_MODIFIED} DESC")?.use { c ->
                    while (c.moveToNext() && count < 2000) {
                        val uri = ContentUris.withAppendedId(col, c.getLong(0))
                        val item = UploadQueue.describe(cr, uri)
                        if (item != null) {
                            val items = UploadQueue.load(applicationContext)
                            if (items.none { it.uri == item.uri }) {
                                items.add(item)
                                UploadQueue.save(applicationContext, items)
                                count++
                            }
                        }
                    }
                }
            } catch (e: Exception) {
                appendLog("读取相册失败：${e.message}")
            }
            val n = count
            runOnUiThread {
                status.text = "已把 $n 张照片/视频加入传输队列"
                appendLog("已加入相册里的 $n 个文件（每次最多 2000 个）")
                if (n > 0) UploadService.start(applicationContext)
            }
        }.start()
    }

    private fun request(method: String, url: String, token: String?, contentType: String?, body: ByteArray): Pair<Int, String> {
        val c = (URL(url).openConnection() as HttpURLConnection).apply {
            requestMethod = method
            connectTimeout = 10000
            readTimeout = 30000
            useCaches = false
            if (token != null) setRequestProperty("Authorization", "Bearer $token")
            if (contentType != null) setRequestProperty("Content-Type", contentType)
            if (method == "POST" || method == "PUT") {
                doOutput = true
                setFixedLengthStreamingMode(body.size)
            }
        }
        try {
            if (c.doOutput) c.outputStream.use { it.write(body) }
            val code = c.responseCode
            val s = if (code in 200..299) c.inputStream else c.errorStream
            val text = s?.use { BufferedReader(InputStreamReader(it, StandardCharsets.UTF_8)).readText() } ?: ""
            return Pair(code, text)
        } finally {
            c.disconnect()
        }
    }
}