package com.chuhao.filesphone

import android.app.Activity
import android.app.AlertDialog
import android.content.BroadcastReceiver
import android.content.IntentFilter
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.text.InputType
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.net.URLEncoder
import java.nio.charset.StandardCharsets
import java.util.zip.ZipInputStream

/** Browses the PC's shared folders like a file manager, in the toolbar layout: one breadcrumb row with
 *  sort / multi-select / more as icons, a plain list, and a bottom action bar that only appears with a
 *  selection. The phone never deletes files on the PC. */
class RemoteFilesActivity : Activity() {
    private data class Entry(val name: String, val path: String, val isDir: Boolean, val size: Long, val mtime: Long = 0L)

    companion object {
        private const val REQ_UPLOAD = 301
        private var clipPaths: MutableList<String> = mutableListOf()
        private var clipCut = false
    }

    private lateinit var base: String
    private lateinit var token: String
    private lateinit var statusView: TextView
    private lateinit var listBox: LinearLayout
    private lateinit var multiBtn: android.widget.ImageButton
    private lateinit var sortBtn: android.widget.ImageButton
    private lateinit var breadcrumbBox: LinearLayout
    private lateinit var retryBtn: TextView
    private lateinit var bottomBar: LinearLayout
    private lateinit var uploadBtn: TextView
    private lateinit var opsRow: LinearLayout
    private lateinit var selectAllBtn: TextView
    private lateinit var topDivider: View
    private var sortMode = 0
    private var currentPath = ""
    private var lastQuery = ""
    private var showHidden = false
    private var multiSelect = false
    private var entries: List<Entry> = emptyList()
    // (lazy: the order names are read once the activity has its resources, not while it is being constructed)
    private val sortNames by lazy {
        listOf(getString(R.string.s0001), getString(R.string.s0002), getString(R.string.s0003), getString(R.string.s0004))
    }
    private var lastError = ""
    private var reconnects = 0
    private var downloadRunning = false
    private val dlReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent?.action != DownloadService.ACTION_STATE) return
            val text = intent.getStringExtra(DownloadService.EXTRA_TEXT) ?: return
            val stillRunning = intent.getBooleanExtra(DownloadService.EXTRA_RUNNING, false)
            val index = intent.getIntExtra(DownloadService.EXTRA_INDEX, 0)
            val count = intent.getIntExtra(DownloadService.EXTRA_COUNT, 0)
            setStatus(if (stillRunning && count > 0) getString(R.string.s0118, count, index + 1, text) else text)
            downloadRunning = stillRunning
            if (!stillRunning) {
                Toast.makeText(this@RemoteFilesActivity, text, Toast.LENGTH_LONG).show()
                renderList()
            }
        }
    }
    private val selected = linkedSetOf<String>()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Theme.apply(this)
        val prefs = getSharedPreferences("files_phone", Context.MODE_PRIVATE)
        base = (prefs.getString("server", "") ?: "").trimEnd('/')
        token = prefs.getString("token", "") ?: ""
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Theme.bg)
        }

        // 顶栏：返回箭头 + 可横滑的面包屑 + 排序 / 多选 / 更多 三个图标。全屏只占这一行。
        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(4), dp(6), dp(6), dp(6))
        }
        topBar.addView(iconButton(R.drawable.ic_back) { goUp() })
        val crumbScroll = android.widget.HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
        }
        breadcrumbBox = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        crumbScroll.addView(breadcrumbBox)
        topBar.addView(crumbScroll, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        sortBtn = iconButton(R.drawable.ic_sort) { showSortMenu() }
        multiBtn = iconButton(R.drawable.ic_select) { toggleMulti() }
        topBar.addView(sortBtn)
        topBar.addView(multiBtn)
        topBar.addView(iconButton(R.drawable.ic_more) { showMoreMenu() })
        root.addView(topBar)

        topDivider = View(this).apply { setBackgroundColor(Theme.divider) }
        root.addView(topDivider, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(1)))

        // 状态行：一句小字（共 N 项 / 进度 / 错误），出错时右侧出现「重试」。
        val statusRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(16), dp(6), dp(14), dp(6))
        }
        statusView = TextView(this).apply {
            text = getString(R.string.s0005)
            textSize = 12f
            setTextColor(Theme.textSecondary)
            maxLines = 2
            ellipsize = TextUtils.TruncateAt.END
        }
        statusRow.addView(statusView, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        retryBtn = TextView(this).apply {
            text = getString(R.string.s0006)
            textSize = 12f
            setTextColor(Theme.accent)
            setPadding(dp(10), dp(4), dp(2), dp(4))
            visibility = View.GONE
            setOnClickListener { retryLast() }
        }
        statusRow.addView(retryBtn)
        root.addView(statusRow)

        val scroll = ScrollView(this).apply { setBackgroundColor(Theme.bg) }
        listBox = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        scroll.addView(listBox)
        root.addView(scroll, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f))

        // 底部操作栏：平时只有「上传」；一旦勾选就换成整条操作。
        bottomBar = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Theme.card)
            setPadding(dp(14), dp(8), dp(14), dp(10))
        }
        uploadBtn = chipButton(getString(R.string.s0007), true, false) { pickUpload() }
        bottomBar.addView(uploadBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(40)))
        val opsScroll = android.widget.HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
            visibility = View.GONE
        }
        opsRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        selectAllBtn = chipButton(getString(R.string.s0008), false, false) { toggleSelectAll() }
        opsRow.addView(selectAllBtn)
        opsRow.addView(chipButton(getString(R.string.s0009), true, false) { downloadSelection() })
        opsRow.addView(chipButton(getString(R.string.s0010), false, false) { copySelection(false) })
        opsRow.addView(chipButton(getString(R.string.s0011), false, false) { copySelection(true) })
        opsRow.addView(chipButton(getString(R.string.s0012), false, false) { pasteHere() })
        opsRow.addView(chipButton(getString(R.string.s0013), false, false) { renameSelected() })
        opsRow.addView(chipButton(getString(R.string.s0014), false, false) { copySelectedPath() })
        opsRow.addView(chipButton(getString(R.string.s0007), false, false) { pickUpload() })
        opsScroll.addView(opsRow)
        bottomBar.addView(opsScroll, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(40)))
        root.addView(bottomBar)

        setContentView(root)
        load("")
    }

    private fun iconButton(icon: Int, click: () -> Unit): android.widget.ImageButton =
        android.widget.ImageButton(this).apply {
            setImageResource(icon)
            imageTintList = ColorStateList.valueOf(Theme.chipText)
            background = null
            setPadding(dp(10), dp(10), dp(10), dp(10))
            layoutParams = LinearLayout.LayoutParams(dp(40), dp(40))
            setOnClickListener { click() }
        }

    private fun chipButton(text: String, primary: Boolean, weighted: Boolean, click: () -> Unit): TextView =
        TextView(this).apply {
            this.text = text
            textSize = 13f
            gravity = Gravity.CENTER
            isClickable = true
            isFocusable = true
            setTextColor(if (primary) Theme.onAccent else Theme.chipText)
            background = rounded(if (primary) Theme.accent else Theme.chip, 10)
            setPadding(dp(14), dp(9), dp(14), dp(9))
            layoutParams = LinearLayout.LayoutParams(
                if (weighted) 0 else LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.MATCH_PARENT,
                if (weighted) 1f else 0f
            ).apply { leftMargin = dp(3); rightMargin = dp(3) }
            setOnClickListener { click() }
        }

    /** Sort is a menu now instead of a button that cycled through the four orders. */
    private fun showSortMenu() {
        val checked = sortMode
        AlertDialog.Builder(this).setTitle(getString(R.string.s0015))
            .setSingleChoiceItems(sortNames.toTypedArray(), checked) { d, which ->
                sortMode = which
                d.dismiss()
                renderList()
                updateSelectionStatus()
            }
            .setNegativeButton(getString(R.string.s0016), null)
            .show()
    }

    /** Everything that used to sit in two rows of buttons: new folder, search, hidden files, refresh. */
    private fun showMoreMenu() {
        val items = arrayOf(
            getString(R.string.s0017),
            getString(R.string.s0018),
            (if (showHidden) getString(R.string.s0019) else getString(R.string.s0020)),
            getString(R.string.s0021),
            getString(R.string.s0022)
        )
        AlertDialog.Builder(this).setTitle(getString(R.string.s0023))
            .setItems(items) { _, which ->
                when (which) {
                    0 -> newFolder()
                    1 -> searchHere()
                    2 -> {
                        showHidden = !showHidden
                        load(currentPath)
                    }
                    3 -> reload()
                    else -> load("")
                }
            }
            .setNegativeButton(getString(R.string.s0024), null)
            .show()
    }

    /** Copies the single selected item's PC path, so it can be pasted into the desktop app. */
    private fun copySelectedPath() {
        if (selected.size != 1) {
            Toast.makeText(this, getString(R.string.s0025), Toast.LENGTH_SHORT).show()
            return
        }
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        cm.setPrimaryClip(android.content.ClipData.newPlainText(getString(R.string.s0026), selected.first()))
        Toast.makeText(this, getString(R.string.s0102, selected.first()), Toast.LENGTH_LONG).show()
    }


    override fun onStart() {
        super.onStart()
        val f = IntentFilter().apply { addAction(DownloadService.ACTION_STATE) }
        if (android.os.Build.VERSION.SDK_INT >= 33) registerReceiver(dlReceiver, f, Context.RECEIVER_NOT_EXPORTED) else registerReceiver(dlReceiver, f)
    }

    override fun onStop() {
        super.onStop()
        try {
            unregisterReceiver(dlReceiver)
        } catch (_: Exception) {
        }
    }

    private fun dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()

    private fun rounded(color: Int, radiusDp: Int): GradientDrawable = GradientDrawable().apply {
        shape = GradientDrawable.RECTANGLE
        cornerRadius = dp(radiusDp).toFloat()
        setColor(color)
    }

    private fun row(): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.HORIZONTAL
        layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(4) }
    }

    private fun button(text: String, primary: Boolean, click: () -> Unit): Button = Button(this).apply {
        this.text = text
        isAllCaps = false
        textSize = 13f
        stateListAnimator = null
        background = rounded(if (primary) Theme.accent else Theme.chip, 8)
        setTextColor(if (primary) Theme.onAccent else Theme.chipText)
        setPadding(dp(6), dp(9), dp(6), dp(9))
        minHeight = 0
        minimumHeight = 0
        layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
            leftMargin = dp(2); rightMargin = dp(2)
        }
        setOnClickListener { click() }
    }

    private fun enc(s: String): String = URLEncoder.encode(s, "UTF-8")

    private fun hasAllFiles(): Boolean = if (android.os.Build.VERSION.SDK_INT >= 30) {
        android.os.Environment.isExternalStorageManager()
    } else {
        checkSelfPermission(android.Manifest.permission.READ_EXTERNAL_STORAGE) == android.content.pm.PackageManager.PERMISSION_GRANTED
    }

    /** GET with up to three reconnect attempts, so a Wi‑Fi hiccup shows getString(R.string.s0027) instead of failing outright. */
    private fun getWithRetry(url: String): LanHttp.Response {
        var attempt = 0
        while (true) {
            try {
                val r = LanHttp.request(url, "GET", token, null, null)
                if (attempt > 0) {
                    runOnUiThread {
                        Toast.makeText(this, getString(R.string.s0028), Toast.LENGTH_SHORT).show()
                    }
                }
                return r
            } catch (e: Exception) {
                attempt++
                if (attempt >= 3) throw e
                runOnUiThread { setStatus(getString(R.string.s0119, attempt), true) }
                try {
                    Thread.sleep(1200L * attempt)
                } catch (_: InterruptedException) {
                }
            }
        }
    }

    private fun hiddenQuery(): String = if (showHidden) "&show_hidden=1" else "&show_hidden=0"

    /** Folder contents as shown: hidden filter, folders first, then the chosen order. */
    private fun visibleEntries(): List<Entry> {
        val shown = if (showHidden) entries else entries.filter { !it.name.startsWith(".") }
        val byName: Comparator<Entry> = Comparator { a, b -> a.name.compareTo(b.name, ignoreCase = true) }
        val inner: List<Entry> = when (sortMode) {
            1 -> shown.sortedWith(byName.reversed())
            2 -> shown.sortedByDescending { it.size }
            3 -> shown.sortedByDescending { it.mtime }
            else -> shown.sortedWith(byName)
        }
        return inner.sortedByDescending { it.isDir }
    }

    private fun updateBreadcrumb() {
        if (!::breadcrumbBox.isInitialized) return
        breadcrumbBox.removeAllViews()
        fun crumb(label: String, target: String, last: Boolean) {
            val t = TextView(this).apply {
                text = label
                textSize = 12f
                setTextColor(if (last) Theme.textPrimary else Theme.accent)
                setTypeface(if (last) Typeface.DEFAULT_BOLD else Typeface.DEFAULT)
                setPadding(dp(2), dp(4), dp(2), dp(4))
            }
            if (!last) t.setOnClickListener { load(target) }
            breadcrumbBox.addView(t)
            if (!last) breadcrumbBox.addView(TextView(this).apply {
                text = "›"
                textSize = 12f
                setTextColor(Theme.textMuted)
                setPadding(dp(3), dp(4), dp(3), dp(4))
            })
        }
        when {
            lastQuery.isNotEmpty() -> {
                crumb(getString(R.string.s0029), "", false)
                crumb(lastQuery, "", true)
            }
            currentPath.isEmpty() -> crumb(getString(R.string.s0030), "", true)
            else -> {
                crumb(getString(R.string.s0031), "", false)
                val parts = currentPath.split('/', '\\').filter { it.isNotEmpty() }
                var acc = ""
                for ((i, part) in parts.withIndex()) {
                    acc = if (acc.isEmpty()) part else "$acc\\$part"
                    crumb(part, acc, i == parts.size - 1)
                }
            }
        }
    }

    private fun setStatus(text: String, error: Boolean = false) {
        statusView.text = text
        lastError = if (error) text else ""
        if (::retryBtn.isInitialized) retryBtn.visibility = if (error) View.VISIBLE else View.GONE
    }

    private fun retryLast() {
        if (lastQuery.isNotEmpty()) runSearch(lastQuery) else load(currentPath)
    }

    private fun reload() {
        if (lastQuery.isNotEmpty()) runSearch(lastQuery) else load(currentPath)
    }

    private fun load(path: String) {
        lastQuery = ""
        val url = if (path.isEmpty()) "$base/api/fs/list?show_hidden=${if (showHidden) 1 else 0}"
        else "$base/api/fs/list?path=${enc(path)}${hiddenQuery()}"
        statusView.text = getString(R.string.s0032)
        Thread {
            try {
                val r = getWithRetry(url)
                if (r.code == 401) {
                    runOnUiThread { setStatus(getString(R.string.s0033), true) }
                    return@Thread
                }
                if (r.code != 200) {
                    runOnUiThread { setStatus(getString(R.string.s0103, r.code), true) }
                    return@Thread
                }
                val j = JSONObject(r.body)
                val arr = j.optJSONArray("entries") ?: JSONArray()
                val out = ArrayList<Entry>()
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    out.add(Entry(o.optString("name", ""), o.optString("path", ""), o.optBoolean("is_dir", false), o.optLong("size", 0), o.optLong("mtime", 0)))
                }
                val actual = j.optString("path", path)
                runOnUiThread {
                    currentPath = actual
                    entries = out
                    selected.clear()
                    updateBreadcrumb()
                    setStatus(if (actual.isEmpty()) getString(R.string.s0030) else getString(R.string.s0101, visibleEntries().size))
                    renderList()
                }
            } catch (e: Exception) {
                runOnUiThread { setStatus(getString(R.string.s0112, e.message ?: getString(R.string.s0034)), true) }
            }
        }.start()
    }

    private fun toggleMulti() {
        multiSelect = !multiSelect
        if (!multiSelect) selected.clear()
        multiBtn.imageTintList = ColorStateList.valueOf(if (multiSelect) Theme.accent else Theme.chipText)
        multiBtn.background = if (multiSelect) rounded(Theme.selectedChip, 10) else null
        renderList()
        updateSelectionStatus()
    }

    private fun toggleSelectAll() {
        val all = visibleEntries()
        if (all.isNotEmpty() && all.all { selected.contains(it.path) }) {
            clearSelection()
        } else {
            for (e in all) selected.add(e.path)
            renderList()
            updateSelectionStatus()
        }
    }

    private fun selectAllVisible() {
        for (e in visibleEntries()) selected.add(e.path)
        renderList()
        updateSelectionStatus()
    }

    private fun clearSelection() {
        selected.clear()
        renderList()
        updateSelectionStatus()
    }

    /** Bottom bar swaps between the single Upload button and the full action row. */
    private fun updateBottomBar() {
        if (!::bottomBar.isInitialized) return
        val showOps = multiSelect || selected.isNotEmpty()
        uploadBtn.visibility = if (showOps) View.GONE else View.VISIBLE
        opsRow.parent?.let { (it as View).visibility = if (showOps) View.VISIBLE else View.GONE }
        if (showOps && ::selectAllBtn.isInitialized) {
            val all = visibleEntries()
            selectAllBtn.text = if (all.isNotEmpty() && all.all { selected.contains(it.path) }) getString(R.string.s0035) else getString(R.string.s0008)
        }
    }

    private fun toggleSelection(path: String) {
        if (selected.contains(path)) selected.remove(path) else selected.add(path)
        renderList()
        updateSelectionStatus()
    }

    /** Folder / typed file icon, so the list reads like a file manager instead of two generic shapes. */
    private fun iconFor(e: Entry): Int {
        if (e.isDir) return R.drawable.ic_folder
        return when (e.name.substringAfterLast('.', "").lowercase()) {
            "png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "svg", "ico" -> R.drawable.ic_image
            "mp4", "mkv", "avi", "mov", "wmv", "flv", "webm", "ts", "m4v" -> R.drawable.ic_video
            "mp3", "wav", "flac", "aac", "ogg", "m4a", "wma", "ape" -> R.drawable.ic_audio
            "zip", "rar", "7z", "tar", "gz", "bz2", "xz" -> R.drawable.ic_archive
            "pdf" -> R.drawable.ic_pdf
            "doc", "docx", "rtf", "odt", "txt", "md", "xls", "xlsx", "csv", "ppt", "pptx" -> R.drawable.ic_doc
            "kt", "java", "rs", "py", "js", "ts", "c", "cpp", "h", "json", "xml", "html", "css", "sh", "bat", "ps1", "toml", "yml", "yaml" -> R.drawable.ic_code
            "exe", "msi", "apk", "dll" -> R.drawable.ic_archive
            else -> R.drawable.ic_file
        }
    }

    /** Long-press actions for one row; there is deliberately no delete: the phone never removes PC files. */
    private fun showItemMenu(e: Entry) {
        val actions = mutableListOf<String>()
        val run = mutableListOf<() -> Unit>()
        if (e.isDir) {
            actions.add(getString(R.string.s0036)); run.add { load(e.path) }
            actions.add(getString(R.string.s0037)); run.add { downloadEntries(listOf(e)) }
        } else {
            actions.add(getString(R.string.s0009)); run.add { downloadEntries(listOf(e)) }
            actions.add(getString(R.string.s0010)); run.add {
                clipPaths = mutableListOf(e.path); clipCut = false
                setStatus(getString(R.string.s0038))
            }
            actions.add(getString(R.string.s0011)); run.add {
                clipPaths = mutableListOf(e.path); clipCut = true
                setStatus(getString(R.string.s0039))
            }
        }
        if (currentPath.isNotEmpty() && clipPaths.isNotEmpty()) {
            actions.add(getString(R.string.s0040)); run.add { pasteHere() }
        }
        actions.add(getString(R.string.s0041)); run.add {
            selected.clear(); selected.add(e.path); renameSelected()
        }
        actions.add(getString(R.string.s0042)); run.add {
            val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            cm.setPrimaryClip(android.content.ClipData.newPlainText(getString(R.string.s0026), e.path))
            Toast.makeText(this, getString(R.string.s0102, e.path), Toast.LENGTH_LONG).show()
        }
        AlertDialog.Builder(this).setTitle(e.name)
            .setItems(actions.toTypedArray()) { _, which -> run[which]() }
            .setNegativeButton(getString(R.string.s0024), null)
            .show()
    }

    private fun renderList() {
        listBox.removeAllViews()
        val visible = visibleEntries()
        if (visible.isEmpty()) {
            listBox.addView(TextView(this).apply {
                text = if (currentPath.isEmpty()) getString(R.string.s0043) else if (showHidden) getString(R.string.s0044) else getString(R.string.s0045)
                textSize = 13f
                setTextColor(Theme.textMuted)
                setPadding(dp(16), dp(20), dp(16), dp(20))
            })
            updateBottomBar()
            return
        }
        for (e in visible) {
            val checked = selected.contains(e.path)
            val rowBox = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setBackgroundColor(if (checked) Theme.selectedChip else Color.TRANSPARENT)
                setPadding(dp(if (multiSelect) 6 else 16), 0, dp(14), 0)
                minimumHeight = dp(56)
            }
            if (multiSelect) {
                val cb = CheckBox(this).apply {
                    isChecked = checked
                    minimumWidth = 0
                    minimumHeight = 0
                    setPadding(0, 0, 0, 0)
                    buttonTintList = ColorStateList.valueOf(Theme.accent)
                    layoutParams = LinearLayout.LayoutParams(dp(38), dp(38))
                }
                cb.setOnClickListener { toggleSelection(e.path) }
                rowBox.addView(cb)
            }
            val icon = android.widget.ImageView(this).apply {
                setImageResource(iconFor(e))
                imageTintList = ColorStateList.valueOf(if (e.isDir) Theme.accent else Theme.textMuted)
                layoutParams = LinearLayout.LayoutParams(dp(22), dp(22)).apply {
                    leftMargin = dp(4); rightMargin = dp(12)
                }
            }
            rowBox.addView(icon)
            val column = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER_VERTICAL
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            }
            val name = TextView(this).apply {
                text = e.name
                textSize = 14f
                setTextColor(Theme.textPrimary)
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.MIDDLE
            }
            column.addView(name)
            val sub = TextView(this).apply {
                text = subText(e)
                textSize = 11f
                setTextColor(Theme.textMuted)
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
            }
            column.addView(sub)
            rowBox.addView(column)
            val click = View.OnClickListener {
                if (multiSelect) toggleSelection(e.path) else if (e.isDir) load(e.path) else toggleSelection(e.path)
            }
            rowBox.setOnClickListener(click)
            val longPress = View.OnLongClickListener { showItemMenu(e); true }
            rowBox.setOnLongClickListener(longPress)
            listBox.addView(rowBox, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
            listBox.addView(View(this).apply { setBackgroundColor(Theme.divider) },
                LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(1)).apply {
                    leftMargin = dp(if (multiSelect) 6 else 54)
                })
        }
        updateBottomBar()
    }

    /** Right-hand second line: size and modified time, like the desktop list's detail column. */
    private fun subText(e: Entry): String {
        val size = if (e.isDir) getString(R.string.s0046) else sizeText(e.size)
        val when_ = if (e.mtime > 0) timeText(e.mtime) else ""
        return if (when_.isEmpty()) size else "$size · $when_"
    }

    private fun timeText(ms: Long): String {
        val cal = java.util.Calendar.getInstance().apply { timeInMillis = ms }
        val now = java.util.Calendar.getInstance()
        val sameYear = cal.get(java.util.Calendar.YEAR) == now.get(java.util.Calendar.YEAR)
        val fmt = java.text.SimpleDateFormat(if (sameYear) "MM-dd HH:mm" else "yyyy-MM-dd", java.util.Locale.CHINA)
        return fmt.format(cal.time)
    }

    private fun updateSelectionStatus() {
        val count = visibleEntries().size
        setStatus(if (selected.isEmpty()) getString(R.string.s0101, count) else getString(R.string.s0109, selected.size, count))
        updateBottomBar()
    }

    private fun prompt(title: String, initial: String, onOk: (String) -> Unit) {
        val input = EditText(this).apply {
            setSingleLine(true)
            inputType = InputType.TYPE_CLASS_TEXT
            if (initial.isNotEmpty()) setText(initial)
            setTextColor(Theme.textPrimary)
            setPadding(dp(8), dp(8), dp(8), dp(8))
        }
        AlertDialog.Builder(this).setTitle(title).setView(input)
            .setPositiveButton(getString(R.string.s0047)) { _, _ -> onOk(input.text.toString().trim()) }
            .setNegativeButton(getString(R.string.s0016), null)
            .show()
    }

    private fun newFolder() {
        prompt(getString(R.string.s0017), "") { name ->
            if (name.isEmpty()) return@prompt
            Thread {
                try {
                    val body = JSONObject().put("dir", currentPath).put("name", name).toString().toByteArray(StandardCharsets.UTF_8)
                    val r = LanHttp.request("$base/api/fs/mkdir", "POST", token, "application/json", body)
                    runOnUiThread {
                        if (r.code == 200) {
                            Toast.makeText(this, getString(R.string.s0120, name), Toast.LENGTH_SHORT).show()
                            load(currentPath)
                        } else {
                            Toast.makeText(this, if (r.code == 409) getString(R.string.s0048) else getString(R.string.s0104, r.code), Toast.LENGTH_LONG).show()
                        }
                    }
                } catch (e: Exception) {
                    runOnUiThread { Toast.makeText(this, getString(R.string.s0114, e.message ?: getString(R.string.s0034)), Toast.LENGTH_LONG).show() }
                }
            }.start()
        }
    }

    private fun renameSelected() {
        if (selected.size != 1) {
            Toast.makeText(this, getString(R.string.s0049), Toast.LENGTH_SHORT).show()
            return
        }
        val path = selected.first()
        val old = entries.firstOrNull { it.path == path }?.name ?: File(path).name
        prompt(getString(R.string.s0050), old) { name ->
            if (name.isEmpty() || name == old) return@prompt
            Thread {
                try {
                    val body = JSONObject().put("path", path).put("name", name).toString().toByteArray(StandardCharsets.UTF_8)
                    val r = LanHttp.request("$base/api/fs/rename", "POST", token, "application/json", body)
                    runOnUiThread {
                        if (r.code == 200) {
                            Toast.makeText(this, getString(R.string.s0051), Toast.LENGTH_SHORT).show()
                            reload()
                        } else {
                            Toast.makeText(this, if (r.code == 409) getString(R.string.s0052) else getString(R.string.s0105, r.code), Toast.LENGTH_LONG).show()
                        }
                    }
                } catch (e: Exception) {
                    runOnUiThread { Toast.makeText(this, getString(R.string.s0115, e.message ?: getString(R.string.s0034)), Toast.LENGTH_LONG).show() }
                }
            }.start()
        }
    }

    private fun searchHere() {
        prompt(getString(R.string.s0053), lastQuery) { q ->
            if (q.isEmpty()) {
                load(currentPath)
                return@prompt
            }
            runSearch(q)
        }
    }

    private fun runSearch(q: String) {
        lastQuery = q
        statusView.text = getString(R.string.s0054)
        Thread {
            try {
                val url = "$base/api/fs/search?path=${enc(currentPath)}&q=${enc(q)}${hiddenQuery()}"
                val r = getWithRetry(url)
                if (r.code != 200) {
                    runOnUiThread { setStatus(getString(R.string.s0106, r.code), true) }
                    return@Thread
                }
                val j = JSONObject(r.body)
                val arr = j.optJSONArray("entries") ?: JSONArray()
                val out = ArrayList<Entry>()
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    out.add(Entry(o.optString("name", ""), o.optString("path", ""), o.optBoolean("is_dir", false), o.optLong("size", 0), o.optLong("mtime", 0)))
                }
                runOnUiThread {
                    entries = out
                    selected.clear()
                    updateBreadcrumb()
                    setStatus(if (out.isEmpty()) getString(R.string.s0055) else getString(R.string.s0110, visibleEntries().size))
                    renderList()
                }
            } catch (e: Exception) {
                runOnUiThread { setStatus(getString(R.string.s0113, e.message ?: getString(R.string.s0034)), true) }
            }
        }.start()
    }

    private fun goUp() {
        if (currentPath.isEmpty()) return
        val parent = File(currentPath).parent
        load(parent ?: "")
    }

    private fun copySelection(cut: Boolean) {
        if (selected.isEmpty()) {
            Toast.makeText(this, getString(R.string.s0056), Toast.LENGTH_SHORT).show()
            return
        }
        clipPaths = selected.toMutableList()
        clipCut = cut
        statusView.text = getString(R.string.s0111, if (cut) getString(R.string.s0011) else getString(R.string.s0010), clipPaths.size)
    }

    private fun pasteHere() {
        if (clipPaths.isEmpty()) {
            Toast.makeText(this, getString(R.string.s0057), Toast.LENGTH_SHORT).show()
            return
        }
        if (currentPath.isEmpty()) {
            Toast.makeText(this, getString(R.string.s0058), Toast.LENGTH_SHORT).show()
            return
        }
        val paths = JSONArray().apply { for (p in clipPaths) put(p) }
        val body = JSONObject().put("paths", paths).put("to_dir", currentPath).put("cut", clipCut).toString().toByteArray(StandardCharsets.UTF_8)
        statusView.text = getString(R.string.s0059)
        Thread {
            try {
                val r = LanHttp.request("$base/api/fs/transfer", "POST", token, "application/json", body)
                runOnUiThread {
                    if (r.code == 200 && JSONObject(r.body).optBoolean("ok", false)) {
                        statusView.text = getString(R.string.s0108, clipPaths.size)
                        clipPaths.clear()
                        clipCut = false
                        load(currentPath)
                    } else {
                        statusView.text = getString(R.string.s0107, r.code)
                    }
                }
            } catch (e: Exception) {
                runOnUiThread { statusView.text = getString(R.string.s0116, e.message ?: getString(R.string.s0034)) }
            }
        }.start()
    }

    /** Receive folder used by both PC pushes and getString(R.string.s0009): custom folder first, else 下载/Files闪传. */
    private fun recvRoot(): File {
        val custom = (getSharedPreferences("files_phone", Context.MODE_PRIVATE).getString("recv_dir", "") ?: "").trim()
        if (custom.isNotEmpty()) {
            val f = File(custom)
            if (f.isDirectory && f.canWrite()) return f
        }
        val dir = ReceiveService.defaultRecvDir(this)
        if (!dir.exists()) dir.mkdirs()
        return dir
    }

    /** Writes getString(R.string.s0060) into the status line while a download runs. */
    private fun downloadProgress(name: String, got: Long, total: Long, startedAt: Long, prefix: String = getString(R.string.s0061)) {
        val now = System.currentTimeMillis()
        val elapsed = ((now - startedAt).coerceAtLeast(1)) / 1000.0
        val speed = (got / elapsed).toLong()
        val pct = if (total > 0) "${got * 100 / total}% · " else ""
        val head = "$prefix ${name}：$pct${sizeText(got)}" + (if (total > 0) " / ${sizeText(total)}" else "") + " · ${sizeText(speed)}/s"
        runOnUiThread { statusView.text = head }
    }

    private fun downloadSelection() {
        val targets = visibleEntries().filter { selected.contains(it.path) }
        if (targets.isEmpty()) {
            Toast.makeText(this, getString(R.string.s0062), Toast.LENGTH_SHORT).show()
            return
        }
        downloadEntries(targets)
    }

    /** Hands the selection to DownloadService so it keeps going after the user leaves this screen. */
    private fun downloadEntries(targets: List<Entry>) {
        if (NetGuard.blocked(this)) {
            Toast.makeText(this, NetGuard.MESSAGE, Toast.LENGTH_LONG).show()
            setStatus(NetGuard.MESSAGE, true)
            return
        }
        if (DownloadService.running) {
            Toast.makeText(this, getString(R.string.s0063), Toast.LENGTH_LONG).show()
            return
        }
        if (!hasAllFiles()) {
            Toast.makeText(this, getString(R.string.s0064), Toast.LENGTH_LONG).show()
        }
        val arr = JSONArray()
        for (t in targets) {
            arr.put(JSONObject().put("name", t.name).put("path", t.path).put("size", t.size).put("is_dir", t.isDir))
        }
        DownloadService.start(this, arr.toString())
        setStatus(getString(R.string.s0121, targets.size))
    }

    /** Upload goes through the built-in browser: the system DocumentsUI crashes on some phones. */
    private fun pickUpload() {
        if (currentPath.isEmpty()) {
            Toast.makeText(this, getString(R.string.s0065), Toast.LENGTH_SHORT).show()
            return
        }
        if (NetGuard.blocked(this)) {
            Toast.makeText(this, NetGuard.MESSAGE, Toast.LENGTH_LONG).show()
            return
        }
        try {
            startActivityForResult(Intent(this, FileBrowserActivity::class.java).putExtra(FileBrowserActivity.EXTRA_TARGET, getString(R.string.s0031)), REQ_UPLOAD)
        } catch (e: Exception) {
            Toast.makeText(this, getString(R.string.s0117, e.message), Toast.LENGTH_SHORT).show()
        }
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != REQ_UPLOAD || resultCode != RESULT_OK || data == null) return
        val paths = data.getStringArrayListExtra(FileBrowserActivity.EXTRA_PATHS) ?: return
        if (paths.isEmpty()) return
        val jobs = ArrayList<Pair<File, String>>()
        for (pa in paths) {
            val f = File(pa)
            if (f.isDirectory) {
                f.walkTopDown().forEach { child -> if (child.isFile) jobs.add(child to f.name) }
            } else if (f.isFile) {
                jobs.add(f to "")
            }
        }
        if (jobs.isEmpty()) {
            Toast.makeText(this, getString(R.string.s0066), Toast.LENGTH_SHORT).show()
            return
        }
        val destDir = currentPath
        setStatus(getString(R.string.s0122, jobs.size))
        Thread {
            var ok = 0
            var lastErr = ""
            for ((file, topRel) in jobs) {
                val startedAt = System.currentTimeMillis()
                val rel = if (topRel.isEmpty()) "" else "$topRel/${file.name}"
                try {
                    uploadOneFile(file, rel, destDir, startedAt)
                    ok++
                    val elapsed = (System.currentTimeMillis() - startedAt).coerceAtLeast(1)
                    TransferHistory.record(
                        this,
                        HistoryItem("send", file.name, file.length(), true, getString(R.string.s0123, destDir.ifEmpty { getString(R.string.s0067) }), "",
                            rel, System.currentTimeMillis(), elapsed, file.length() * 1000L / elapsed)
                    )
                } catch (e: Exception) {
                    lastErr = e.message ?: getString(R.string.s0068)
                    TransferHistory.record(
                        this,
                        HistoryItem("send", file.name, file.length(), false, getString(R.string.s0124, lastErr), "", rel, System.currentTimeMillis(), 0, 0)
                    )
                }
                runOnUiThread { statusView.text = getString(R.string.s0125, ok, jobs.size) }
            }
            runOnUiThread {
                setStatus(if (ok == jobs.size) "已上传 $ok 个文件到当前电脑文件夹" else getString(R.string.s0126, ok, jobs.size, lastErr), ok != jobs.size)
                load(currentPath)
            }
        }.start()
    }

    /** Streams one file in 4 MiB chunks so big files never sit in memory, updating the status line as it goes. */
    private fun uploadOneFile(file: File, rel: String, destDir: String, startedAt: Long) {
        val total = file.length()
        val startBody = JSONObject().put("name", file.name).put("size", total).put("dest_dir", destDir)
            .put("rel", rel).put("mtime", file.lastModified()).toString().toByteArray(StandardCharsets.UTF_8)
        val st = LanHttp.request("$base/api/upload/start", "POST", token, "application/json", startBody)
        if (st.code == 401) throw RuntimeException(getString(R.string.s0033))
        if (st.code != 200) throw RuntimeException("开始上传失败（HTTP ${st.code}）")
        val id = JSONObject(st.body).getString("id")
        val chunk = 4 * 1024 * 1024
        var offset = 0L
        FileInputStream(file).use { input ->
            while (offset < total) {
                val want = minOf(chunk.toLong(), total - offset).toInt()
                val buf = ByteArray(want)
                var got = 0
                while (got < want) {
                    val n = input.read(buf, got, want - got)
                    if (n < 0) break
                    got += n
                }
                if (got <= 0) break
                val pr = LanHttp.request("$base/api/upload/$id?offset=$offset", "PUT", token, "application/octet-stream", if (got == want) buf else buf.copyOf(got))
                if (pr.code == 401) throw RuntimeException(getString(R.string.s0033))
                if (pr.code != 200) throw RuntimeException("上传分片失败（HTTP ${pr.code}）")
                offset += got
                val elapsed = ((System.currentTimeMillis() - startedAt).coerceAtLeast(1)) / 1000.0
                val speed = (offset / elapsed).toLong()
                val pct = if (total > 0) offset * 100 / total else 0
                runOnUiThread { statusView.text = "正在上传 ${file.name}：$pct% · ${sizeText(offset)} / ${sizeText(total)} · ${sizeText(speed)}/s" }
            }
        }
        val fin = LanHttp.request("$base/api/upload/$id/finish", "POST", token, null, null)
        if (fin.code != 200) throw RuntimeException("完成上传失败（HTTP ${fin.code}）")
    }

    private fun sizeText(n: Long): String {
        val units = arrayOf("B", "KB", "MB", "GB", "TB")
        var v = n.toDouble()
        var i = 0
        while (v >= 1024 && i < units.size - 1) { v /= 1024; i++ }
        return if (i == 0) "${v.toLong()} ${units[i]}" else String.format(java.util.Locale.US, "%.1f %s", v, units[i])
    }
}
