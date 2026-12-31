package com.chuhao.filesphone

import android.app.Activity
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.os.Environment
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.Button
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.io.File
import java.util.Locale

/**
 * Built-in file/folder browser used instead of the system DocumentsUI picker, which crashes on some ROMs (NX712J /
 * Android 15, where WeChat's "choose file" also closes). Needs "all files access" to list shared storage. Lets the user
 * select several files or send the current folder; folders keep their relative directory structure on the PC.
 */
class FileBrowserActivity : SwipeBackActivity() {
    companion object {
        const val EXTRA_MODE = "mode"
        const val EXTRA_PATHS = "paths"
        const val EXTRA_TARGET = "target"
        const val MODE_FILES = "files"
        const val MODE_FOLDER = "folder"
    }

    private lateinit var pathLabel: TextView
    private lateinit var listBox: LinearLayout
    private lateinit var sendSelectedBtn: Button
    private lateinit var sendFolderBtn: Button
    private lateinit var selectAllBtn: Button
    private var visibleFiles: List<File> = emptyList()
    private var current: File = Environment.getExternalStorageDirectory()
    private var target = "电脑"
    private val selected = linkedMapOf<String, File>()

    /** A directory is one level above the current one: back and swipe go up, and only the storage root finishes. */
    override fun onBackStep(): Boolean {
        val parent = current.parentFile ?: return false
        if (parent.absolutePath.length < current.absolutePath.length) {
            open(parent)
            return true
        }
        return false
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Theme.apply(this)
        target = intent?.getStringExtra(EXTRA_TARGET)?.takeIf { it.isNotBlank() } ?: "电脑"
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Theme.bg)
            setPadding(dp(12), dp(12), dp(12), dp(12))
            fitsSystemWindows = true
        }
        val title = TextView(this).apply {
            text = "选择要上传到$target 的文件"
            textSize = 20f
            setTextColor(Theme.textPrimary)
            setTypeface(Typeface.DEFAULT_BOLD)
        }
        root.addView(title)
        pathLabel = TextView(this).apply {
            textSize = 12f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(4), 0, dp(8))
            maxLines = 2
            ellipsize = TextUtils.TruncateAt.MIDDLE
        }
        root.addView(pathLabel)

        val bar = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val up = smallButton("上一级")
        up.setOnClickListener { val parent = current.parentFile; if (parent != null) open(parent) }
        bar.addView(up, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(6) })
        sendFolderBtn = smallButton("上传当前文件夹")
        sendFolderBtn.setOnClickListener { sendFolder() }
        bar.addView(sendFolderBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1.4f).apply { rightMargin = dp(6) })
        sendSelectedBtn = smallButton("上传选中 (0)")
        sendSelectedBtn.setOnClickListener { sendSelected() }
        bar.addView(sendSelectedBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1.4f))
        root.addView(bar)

        val selectBar = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        selectAllBtn = smallButton("全选 (0)")
        selectAllBtn.setOnClickListener { toggleSelectAll() }
        selectBar.addView(selectAllBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        root.addView(selectBar, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) })

        val hint = TextView(this).apply {
            text = "点文件夹进入；点文件勾选，可一次勾多个。发送文件夹会连同子文件夹一起发送，并在电脑上保留原目录名。"
            textSize = 11f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(8), 0, dp(6))
        }
        root.addView(hint)

        val scroll = ScrollView(this).apply {
            background = rounded(Theme.card, 12)
            isFillViewport = true
        }
        listBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(10), dp(8), dp(10), dp(8))
        }
        scroll.addView(listBox)
        root.addView(scroll, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f))
        setContentView(root)

        val start = Environment.getExternalStorageDirectory()
        val ok = if (android.os.Build.VERSION.SDK_INT >= 30) {
            Environment.isExternalStorageManager()
        } else {
            checkSelfPermission(android.Manifest.permission.READ_EXTERNAL_STORAGE) == android.content.pm.PackageManager.PERMISSION_GRANTED
        }
        if (!ok) {
            pathLabel.text = "尚未授权「所有文件访问权限」，无法浏览共享存储。请回到 Files App 点「授权所有文件访问」。"
            return
        }
        current = start
        open(start)
    }

    private fun dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()

    private fun rounded(color: Int, radiusDp: Int): GradientDrawable = GradientDrawable().apply {
        shape = GradientDrawable.RECTANGLE
        cornerRadius = dp(radiusDp).toFloat()
        setColor(color)
    }

    private fun smallButton(label: String): Button = Button(this).apply {
        text = label
        isAllCaps = false
        textSize = 13f
        stateListAnimator = null
        background = rounded(Theme.accent, 9)
        setTextColor(Theme.onAccent)
        setPadding(dp(6), dp(9), dp(6), dp(9))
        minHeight = 0
        minimumHeight = 0
    }

    private fun open(dir: File) {
        current = dir
        pathLabel.text = dir.absolutePath
        listBox.removeAllViews()
        val entries = try {
            dir.listFiles()?.sortedWith(compareBy<File>({ !it.isDirectory }, { it.name.lowercase(Locale.getDefault()) })) ?: emptyList()
        } catch (_: Exception) {
            emptyList()
        }
        visibleFiles = entries.filter { it.isFile && !it.name.startsWith(".") }
        if (entries.isEmpty()) {
            listBox.addView(TextView(this).apply {
                text = "这个文件夹是空的，或者没有读取权限。"
                textSize = 13f
                setTextColor(Theme.textSecondary)
                setPadding(dp(6), dp(12), dp(6), dp(12))
            })
        }
        for (f in entries) {
            if (f.name.startsWith(".")) continue
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(dp(4), dp(8), dp(4), dp(8))
                isClickable = true
            }
            if (f.isDirectory) {
                row.addView(TextView(this).apply {
                    text = "📁"
                    textSize = 18f
                    setPadding(0, 0, dp(8), 0)
                })
                row.addView(TextView(this).apply {
                    text = f.name
                    textSize = 15f
                    setTextColor(Theme.textPrimary)
                    setTypeface(Typeface.DEFAULT_BOLD)
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                row.setOnClickListener { open(f) }
            } else {
                val check = CheckBox(this).apply {
                    isChecked = selected.containsKey(f.absolutePath)
                    setOnCheckedChangeListener { _, checked ->
                        if (checked) selected[f.absolutePath] = f else selected.remove(f.absolutePath)
                        updateSelectedLabel()
                    }
                }
                row.addView(check)
                val col = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
                col.addView(TextView(this).apply {
                    text = f.name
                    textSize = 14f
                    setTextColor(Theme.textPrimary)
                    maxLines = 2
                    ellipsize = TextUtils.TruncateAt.MIDDLE
                })
                col.addView(TextView(this).apply {
                    text = sizeText(f.length())
                    textSize = 11f
                    setTextColor(Theme.textMuted)
                })
                row.addView(col, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                row.setOnClickListener { check.toggle() }
            }
            listBox.addView(row)
            listBox.addView(View(this).apply { setBackgroundColor(Theme.divider) }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(1)))
        }
        updateSelectedLabel()
    }

    private fun updateSelectedLabel() {
        sendSelectedBtn.text = if (target == "电脑") "发送选中 (${selected.size})" else "上传选中 (${selected.size})"
        sendSelectedBtn.alpha = if (selected.isEmpty()) 0.5f else 1f
        sendFolderBtn.alpha = 1f
        val allSelected = visibleFiles.isNotEmpty() && visibleFiles.all { selected.containsKey(it.absolutePath) }
        selectAllBtn.text = if (allSelected) "取消全选 (${visibleFiles.size})" else "全选 (${visibleFiles.size})"
        selectAllBtn.alpha = if (visibleFiles.isEmpty()) 0.4f else 1f
    }

    private fun toggleSelectAll() {
        if (visibleFiles.isEmpty()) return
        val allSelected = visibleFiles.all { selected.containsKey(it.absolutePath) }
        if (allSelected) {
            for (f in visibleFiles) selected.remove(f.absolutePath)
        } else {
            for (f in visibleFiles) selected[f.absolutePath] = f
        }
        open(current)
    }

    private fun sizeText(bytes: Long): String {
        if (bytes < 1024) return "$bytes B"
        val kb = bytes / 1024.0
        if (kb < 1024) return String.format(Locale.US, "%.1f KB", kb)
        val mb = kb / 1024.0
        if (mb < 1024) return String.format(Locale.US, "%.1f MB", mb)
        return String.format(Locale.US, "%.2f GB", mb / 1024.0)
    }

    private fun sendSelected() {
        if (selected.isEmpty()) return
        val out = Intent()
        out.putStringArrayListExtra(EXTRA_PATHS, ArrayList(selected.keys))
        out.putExtra(EXTRA_MODE, MODE_FILES)
        setResult(RESULT_OK, out)
        finish()
    }

    private fun sendFolder() {
        val out = Intent()
        out.putStringArrayListExtra(EXTRA_PATHS, arrayListOf(current.absolutePath))
        out.putExtra(EXTRA_MODE, MODE_FOLDER)
        setResult(RESULT_OK, out)
        finish()
    }
}
