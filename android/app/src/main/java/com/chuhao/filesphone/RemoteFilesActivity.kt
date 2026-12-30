package com.chuhao.filesphone

import android.app.Activity
import android.app.AlertDialog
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

/** Browses the PC's shared folders (home folder) like a file manager: open folders, multi-select files and folders,
 *  copy/cut/paste, download files and folders (zip), upload phone files, and delete. */
class RemoteFilesActivity : Activity() {
    private data class Entry(val name: String, val path: String, val isDir: Boolean, val size: Long, val mtime: Long = 0L)

    companion object {
        private const val REQ_UPLOAD = 301
        private var clipPaths: MutableList<String> = mutableListOf()
        private var clipCut = false
    }

    private lateinit var base: String
    private lateinit var token: String
    private lateinit var titleView: TextView
    private lateinit var statusView: TextView
    private lateinit var listBox: LinearLayout
    private lateinit var multiBtn: Button
    private lateinit var selectRow: LinearLayout
    private lateinit var hiddenCheck: CheckBox
    private lateinit var breadcrumbBox: LinearLayout
    private lateinit var retryBtn: Button
    private lateinit var sortBtn: Button
    private var sortMode = 0
    private var currentPath = ""
    private var lastQuery = ""
    private var showHidden = false
    private var multiSelect = false
    private var entries: List<Entry> = emptyList()
    private val sortNames = listOf(getString(R.string.s0104), getString(R.string.s0105), getString(R.string.s0106), getString(R.string.s0107))
    private var lastError = ""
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
            setPadding(dp(14), dp(14), dp(14), dp(20))
        }
        titleView = TextView(this).apply {
            text = getString(R.string.s0108)
            textSize = 19f
            setTextColor(Theme.textPrimary)
            setTypeface(Typeface.DEFAULT_BOLD)
        }
        root.addView(titleView)
        statusView = TextView(this).apply {
            text = getString(R.string.s0109)
            textSize = 12f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(6), 0, dp(8))
        }
        root.addView(statusView)

        // 面包屑：任何一层都能点回去
        val crumbScroll = android.widget.HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
        }
        breadcrumbBox = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, dp(2), 0, dp(6))
        }
        crumbScroll.addView(breadcrumbBox)
        root.addView(crumbScroll, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))

        val nav = row()
        nav.addView(button(getString(R.string.s0110), false) { goUp() })
        nav.addView(button(getString(R.string.s0111), false) { reload() })
        sortBtn = button(getString(R.string.s0112), false) {
            sortMode = (sortMode + 1) % sortNames.size
            sortBtn.text = "排序：${sortNames[sortMode]}"
            renderList()
        }
        nav.addView(sortBtn)
        multiBtn = button(getString(R.string.s0113), false) { toggleMulti() }
        nav.addView(multiBtn)
        root.addView(nav)

        retryBtn = button(getString(R.string.s0114), true) { retryLast() }
        retryBtn.visibility = View.GONE
        val retryRow = row()
        retryRow.addView(retryBtn)
        root.addView(retryRow)

        selectRow = row().apply { visibility = View.GONE }
        selectRow.addView(button(getString(R.string.s0115), false) { selectAllVisible() })
        selectRow.addView(button(getString(R.string.s0116), false) { clearSelection() })
        root.addView(selectRow)

        val ops = row()
        ops.addView(button(getString(R.string.s0096), false) { copySelection(false) })
        ops.addView(button(getString(R.string.s0117), false) { copySelection(true) })
        ops.addView(button(getString(R.string.s0118), true) { pasteHere() })
        root.addView(ops)
        val ops2 = row()
        ops2.addView(button(getString(R.string.s0119), false) { downloadSelection() })
        ops2.addView(button(getString(R.string.s0120), true) { pickUpload() })
        root.addView(ops2)
        val ops3 = row()
        ops3.addView(button(getString(R.string.s0121), false) { newFolder() })
        ops3.addView(button(getString(R.string.s0122), false) { renameSelected() })
        ops3.addView(button(getString(R.string.s0123), false) { searchHere() })
        root.addView(ops3)

        val hiddenRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, dp(6), 0, 0)
        }
        hiddenCheck = CheckBox(this).apply {
            text = getString(R.string.s0124)
            textSize = 13f
            setTextColor(Theme.chipText)
            isChecked = false
            buttonTintList = ColorStateList.valueOf(Theme.accent)
            setOnCheckedChangeListener { _, checked ->
                showHidden = checked
                if (lastQuery.isNotEmpty()) runSearch(lastQuery) else load(currentPath)
            }
        }
        hiddenRow.addView(hiddenCheck)
        root.addView(hiddenRow)

        val hint = TextView(this).apply {
            text = getString(R.string.s0125)
            textSize = 11f
            setTextColor(Theme.textMuted)
            setPadding(0, dp(2), 0, dp(8))
            setLineSpacing(dp(2).toFloat(), 1f)
        }
        root.addView(hint)
        val scroll = ScrollView(this).apply {
            setBackgroundColor(Theme.bg)
        }
        listBox = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        scroll.addView(listBox)
        root.addView(scroll, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f))
        setContentView(root)
        load("")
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
                crumb(getString(R.string.s0126), "", false)
                crumb(lastQuery, "", true)
            }
            currentPath.isEmpty() -> crumb(getString(R.string.s0127), "", true)
            else -> {
                crumb(getString(R.string.s0128), "", false)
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
        statusView.text = getString(R.string.s0129)
        Thread {
            try {
                val r = LanHttp.request(url, "GET", token, null, null)
                if (r.code == 401) {
                    runOnUiThread { setStatus(getString(R.string.s0103), true) }
                    return@Thread
                }
                if (r.code != 200) {
                    runOnUiThread { setStatus("无法打开该目录（HTTP ${r.code}），点「重试」再试一次", true) }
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
                    setStatus(if (actual.isEmpty()) getString(R.string.s0127) else "共 ${visibleEntries().size} 项")
                    renderList()
                }
            } catch (e: Exception) {
                runOnUiThread { setStatus("连接不到电脑：${e.message ?: "网络错误"}，点「重试」再试一次", true) }
            }
        }.start()
    }

    private fun toggleMulti() {
        multiSelect = !multiSelect
        multiBtn.text = if (multiSelect) "完成多选" else "多选"
        selectRow.visibility = if (multiSelect) View.VISIBLE else View.GONE
        renderList()
        updateSelectionStatus()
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

    private fun toggleSelection(path: String) {
        if (selected.contains(path)) selected.remove(path) else selected.add(path)
        renderList()
        updateSelectionStatus()
    }

    /** Long-press actions for one row; there is deliberately no delete: the phone never removes PC files. */
    private fun showItemMenu(e: Entry) {
        val actions = mutableListOf<String>()
        val run = mutableListOf<() -> Unit>()
        if (e.isDir) {
            actions.add("打开文件夹"); run.add { load(e.path) }
        } else {
            actions.add("下载到手机"); run.add { downloadEntries(listOf(e)) }
            actions.add("复制"); run.add {
                clipPaths = mutableListOf(e.path); clipCut = false
                setStatus("已复制 1 项，进入目标文件夹点「粘贴到当前目录」")
            }
            actions.add("剪切"); run.add {
                clipPaths = mutableListOf(e.path); clipCut = true
                setStatus("已剪切 1 项，进入目标文件夹点「粘贴到当前目录」")
            }
        }
        if (currentPath.isNotEmpty() && clipPaths.isNotEmpty()) {
            actions.add("粘贴到当前文件夹"); run.add { pasteHere() }
        }
        actions.add("在电脑上重命名"); run.add {
            selected.clear(); selected.add(e.path); renameSelected()
        }
        actions.add("查看完整路径"); run.add {
            val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            cm.setPrimaryClip(android.content.ClipData.newPlainText("电脑路径", e.path))
            Toast.makeText(this, "已复制路径：${e.path}", Toast.LENGTH_LONG).show()
        }
        AlertDialog.Builder(this).setTitle(e.name)
            .setItems(actions.toTypedArray()) { _, which -> run[which]() }
            .setNegativeButton("关闭", null)
            .show()
    }

    private fun renderList() {
        listBox.removeAllViews()
        val visible = visibleEntries()
        if (visible.isEmpty()) {
            listBox.addView(TextView(this).apply {
                text = if (currentPath.isEmpty()) "电脑没有共享目录" else if (showHidden) "这个文件夹是空的" else "这个文件夹是空的（有隐藏文件时可勾选上方“显示隐藏文件”）"
                textSize = 13f
                setTextColor(Theme.textMuted)
                setPadding(dp(4), dp(16), dp(4), dp(16))
            })
            return
        }
        for (e in visible) {
            val checked = selected.contains(e.path)
            val item = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                background = rounded(if (checked) Theme.selectedChip else Theme.card, 4)
                setPadding(dp(4), dp(4), dp(10), dp(4))
            }
            val cb = CheckBox(this).apply {
                isChecked = checked
                isAllCaps = false
                minimumWidth = 0
                minimumHeight = 0
                setPadding(0, 0, 0, 0)
                buttonTintList = ColorStateList.valueOf(Theme.accent)
                layoutParams = LinearLayout.LayoutParams(dp(44), dp(44))
            }
            cb.setOnClickListener { toggleSelection(e.path) }
            item.addView(cb)
            val icon = android.widget.ImageView(this).apply {
                setImageResource(if (e.isDir) R.drawable.ic_folder else R.drawable.ic_file)
                imageTintList = ColorStateList.valueOf(if (e.isDir) Theme.accent else Theme.textMuted)
                layoutParams = LinearLayout.LayoutParams(dp(20), dp(20)).apply { rightMargin = dp(8) }
            }
            item.addView(icon)
            val name = TextView(this).apply {
                text = if (e.isDir) e.name else "${e.name} · ${sizeText(e.size)}"
                textSize = 14f
                setTextColor(Theme.textPrimary)
                setTypeface(if (e.isDir) Typeface.DEFAULT_BOLD else Typeface.DEFAULT)
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.MIDDLE
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            }
            item.addView(name)
            val click = View.OnClickListener {
                if (multiSelect) {
                    toggleSelection(e.path)
                } else if (e.isDir) {
                    load(e.path)
                } else {
                    toggleSelection(e.path)
                }
            }
            item.setOnClickListener(click)
            name.setOnClickListener(click)
            // 长按：常用动作都放这里，不用先回顶部按钮区
            val longPress = View.OnLongClickListener { showItemMenu(e); true }
            item.setOnLongClickListener(longPress)
            name.setOnLongClickListener(longPress)
            listBox.addView(item, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                topMargin = dp(3); bottomMargin = dp(3)
            })
        }
    }

    private fun updateSelectionStatus() {
        val count = visibleEntries().size
        setStatus(if (selected.isEmpty()) "共 $count 项" else "已选 ${selected.size} 项（共 $count 项）")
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
            .setPositiveButton("确定") { _, _ -> onOk(input.text.toString().trim()) }
            .setNegativeButton("取消", null)
            .show()
    }

    private fun newFolder() {
        prompt("新建文件夹", "") { name ->
            if (name.isEmpty()) return@prompt
            Thread {
                try {
                    val body = JSONObject().put("dir", currentPath).put("name", name).toString().toByteArray(StandardCharsets.UTF_8)
                    val r = LanHttp.request("$base/api/fs/mkdir", "POST", token, "application/json", body)
                    runOnUiThread {
                        if (r.code == 200) {
                            Toast.makeText(this, "已新建：$name", Toast.LENGTH_SHORT).show()
                            load(currentPath)
                        } else {
                            Toast.makeText(this, if (r.code == 409) "同名文件或文件夹已存在" else "新建失败（HTTP ${r.code}）", Toast.LENGTH_LONG).show()
                        }
                    }
                } catch (e: Exception) {
                    runOnUiThread { Toast.makeText(this, "新建失败：${e.message ?: "网络错误"}", Toast.LENGTH_LONG).show() }
                }
            }.start()
        }
    }

    private fun renameSelected() {
        if (selected.size != 1) {
            Toast.makeText(this, "请先只勾选一个文件或文件夹再重命名", Toast.LENGTH_SHORT).show()
            return
        }
        val path = selected.first()
        val old = entries.firstOrNull { it.path == path }?.name ?: File(path).name
        prompt("重命名为", old) { name ->
            if (name.isEmpty() || name == old) return@prompt
            Thread {
                try {
                    val body = JSONObject().put("path", path).put("name", name).toString().toByteArray(StandardCharsets.UTF_8)
                    val r = LanHttp.request("$base/api/fs/rename", "POST", token, "application/json", body)
                    runOnUiThread {
                        if (r.code == 200) {
                            Toast.makeText(this, "已重命名", Toast.LENGTH_SHORT).show()
                            reload()
                        } else {
                            Toast.makeText(this, if (r.code == 409) "目标名称已存在" else "重命名失败（HTTP ${r.code}）", Toast.LENGTH_LONG).show()
                        }
                    }
                } catch (e: Exception) {
                    runOnUiThread { Toast.makeText(this, "重命名失败：${e.message ?: "网络错误"}", Toast.LENGTH_LONG).show() }
                }
            }.start()
        }
    }

    private fun searchHere() {
        prompt("搜索当前目录及子目录", lastQuery) { q ->
            if (q.isEmpty()) {
                load(currentPath)
                return@prompt
            }
            runSearch(q)
        }
    }

    private fun runSearch(q: String) {
        lastQuery = q
        statusView.text = "正在搜索…"
        Thread {
            try {
                val url = "$base/api/fs/search?path=${enc(currentPath)}&q=${enc(q)}${hiddenQuery()}"
                val r = LanHttp.request(url, "GET", token, null, null)
                if (r.code != 200) {
                    runOnUiThread { setStatus("搜索失败（HTTP ${r.code}），点「重试」再试一次", true) }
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
                    setStatus(if (out.isEmpty()) "没有找到匹配项" else "找到 ${visibleEntries().size} 项（点文件夹进入它所在位置，点左侧勾选框选择）")
                    renderList()
                }
            } catch (e: Exception) {
                runOnUiThread { setStatus("搜索失败：${e.message ?: "网络错误"}，点「重试」再试一次", true) }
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
            Toast.makeText(this, "请先点选文件或文件夹", Toast.LENGTH_SHORT).show()
            return
        }
        clipPaths = selected.toMutableList()
        clipCut = cut
        statusView.text = "已${if (cut) "剪切" else "复制"} ${clipPaths.size} 项，进入目标文件夹点「粘贴到当前目录」"
    }

    private fun pasteHere() {
        if (clipPaths.isEmpty()) {
            Toast.makeText(this, "剪贴板为空：请先复制或剪切电脑上的文件", Toast.LENGTH_SHORT).show()
            return
        }
        if (currentPath.isEmpty()) {
            Toast.makeText(this, "请先进入一个目标文件夹", Toast.LENGTH_SHORT).show()
            return
        }
        val paths = JSONArray().apply { for (p in clipPaths) put(p) }
        val body = JSONObject().put("paths", paths).put("to_dir", currentPath).put("cut", clipCut).toString().toByteArray(StandardCharsets.UTF_8)
        statusView.text = "正在粘贴…"
        Thread {
            try {
                val r = LanHttp.request("$base/api/fs/transfer", "POST", token, "application/json", body)
                runOnUiThread {
                    if (r.code == 200 && JSONObject(r.body).optBoolean("ok", false)) {
                        statusView.text = "已粘贴 ${clipPaths.size} 项"
                        clipPaths.clear()
                        clipCut = false
                        load(currentPath)
                    } else {
                        statusView.text = "粘贴失败（HTTP ${r.code}）"
                    }
                }
            } catch (e: Exception) {
                runOnUiThread { statusView.text = "粘贴失败：${e.message ?: "网络错误"}" }
            }
        }.start()
    }

    /** Receive folder used by both PC pushes and "下载到手机": custom folder first, else 下载/Files闪传. */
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

    /** Writes "已传/总量 · 速度" into the status line while a download runs. */
    private fun downloadProgress(name: String, got: Long, total: Long, startedAt: Long, prefix: String = "正在下载") {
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
            Toast.makeText(this, "请先勾选要下载的文件或文件夹", Toast.LENGTH_SHORT).show()
            return
        }
        downloadEntries(targets)
    }

    private fun downloadEntries(targets: List<Entry>) {
        val root = recvRoot()
        setStatus("准备下载 ${targets.size} 项到 ${root.absolutePath}")
        val useHidden = showHidden
        Thread {
            var ok = 0
            var lastErr = ""
            for (t in targets) {
                val startedAt = System.currentTimeMillis()
                try {
                    if (t.isDir) {
                        val dest = uniqueFile(root, t.name)
                        val zip = File(cacheDir, "remote_${System.currentTimeMillis()}.zip")
                        try {
                            LanHttp.download(
                                "$base/api/fs/download_zip?path=${enc(t.path)}&show_hidden=${if (useHidden) 1 else 0}",
                                token, zip, 0L,
                                onProgress = { got, total -> downloadProgress(t.name, got, total, startedAt, "正在打包下载") }
                            )
                            downloadProgress(t.name, zip.length(), zip.length(), startedAt, "正在解压")
                            extractZip(zip, dest)
                            ok++
                            TransferHistory.record(
                                this,
                                HistoryItem("receive", t.name, zip.length(), true, "已解压到 ${dest.absolutePath}", "", t.name,
                                    System.currentTimeMillis(), System.currentTimeMillis() - startedAt,
                                    zip.length() * 1000L / (System.currentTimeMillis() - startedAt).coerceAtLeast(1))
                            )
                        } finally {
                            zip.delete()
                        }
                    } else {
                        val dest = uniqueFile(root, t.name)
                        val part = File(dest.parentFile, dest.name + ".part")
                        val already = if (part.isFile) part.length() else 0L
                        val written = LanHttp.download(
                            "$base/api/fs/download?path=${enc(t.path)}",
                            token, part, already,
                            onProgress = { got, total ->
                                downloadProgress(t.name, got, if (total > 0) total else t.size, startedAt)
                            }
                        )
                        if (dest.exists()) dest.delete()
                        if (!part.renameTo(dest)) {
                            part.copyTo(dest, overwrite = true)
                            part.delete()
                        }
                        ok++
                        val elapsed = (System.currentTimeMillis() - startedAt).coerceAtLeast(1)
                        TransferHistory.record(
                            this,
                            HistoryItem("receive", t.name, written, true, "已下载到 ${dest.absolutePath}", "", t.name,
                                System.currentTimeMillis(), elapsed, written * 1000L / elapsed)
                        )
                    }
                } catch (e: Exception) {
                    lastErr = e.message ?: "下载失败"
                    TransferHistory.record(
                        this,
                        HistoryItem("receive", t.name, t.size, false, "下载失败：$lastErr", "", t.name, System.currentTimeMillis(), 0, 0)
                    )
                }
                runOnUiThread { statusView.text = "正在下载 $ok/${targets.size} 项…" }
            }
            runOnUiThread {
                if (ok == targets.size) {
                    setStatus("已下载 $ok 项到 ${root.absolutePath}")
                    Toast.makeText(this, "已保存到 ${root.absolutePath}", Toast.LENGTH_LONG).show()
                } else {
                    setStatus("已下载 $ok/${targets.size} 项" + (if (lastErr.isEmpty()) "" else "：$lastErr"), true)
                }
            }
        }.start()
    }

    private fun uniqueFile(dir: File, name: String): File {
        var dest = File(dir, name)
        if (!dest.exists()) return dest
        val dot = name.lastIndexOf('.')
        val stem = if (dot > 0) name.substring(0, dot) else name
        val ext = if (dot > 0) name.substring(dot) else ""
        var i = 1
        while (true) {
            dest = File(dir, "$stem ($i)$ext")
            if (!dest.exists()) return dest
            i++
        }
    }

    private fun extractZip(zipFile: File, destDir: File) {
        val root = destDir.canonicalFile
        root.mkdirs()
        ZipInputStream(FileInputStream(zipFile)).use { zis ->
            while (true) {
                val entry = zis.nextEntry ?: break
                val out = File(root, entry.name)
                val canonical = out.canonicalFile
                if (canonical == root || canonical.path.startsWith(root.path + File.separator)) {
                    if (entry.isDirectory) {
                        canonical.mkdirs()
                    } else {
                        canonical.parentFile?.mkdirs()
                        FileOutputStream(canonical).use { fos -> zis.copyTo(fos, 64 * 1024) }
                    }
                }
                zis.closeEntry()
            }
        }
    }

    /** Upload goes through the built-in browser: the system DocumentsUI crashes on some phones. */
    private fun pickUpload() {
        if (currentPath.isEmpty()) {
            Toast.makeText(this, "请先进入一个电脑文件夹再上传", Toast.LENGTH_SHORT).show()
            return
        }
        try {
            startActivityForResult(Intent(this, FileBrowserActivity::class.java).putExtra(FileBrowserActivity.EXTRA_TARGET, "电脑"), REQ_UPLOAD)
        } catch (e: Exception) {
            Toast.makeText(this, "无法打开内置文件选择器：${e.message}", Toast.LENGTH_SHORT).show()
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
            Toast.makeText(this, "没有可上传的文件", Toast.LENGTH_SHORT).show()
            return
        }
        val destDir = currentPath
        setStatus("正在上传 ${jobs.size} 个文件到电脑…")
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
                        HistoryItem("send", file.name, file.length(), true, "已上传到电脑 ${destDir.ifEmpty { "共享目录" }}", "",
                            rel, System.currentTimeMillis(), elapsed, file.length() * 1000L / elapsed)
                    )
                } catch (e: Exception) {
                    lastErr = e.message ?: "上传失败"
                    TransferHistory.record(
                        this,
                        HistoryItem("send", file.name, file.length(), false, "上传失败：$lastErr", "", rel, System.currentTimeMillis(), 0, 0)
                    )
                }
                runOnUiThread { statusView.text = "正在上传 $ok/${jobs.size} 个文件…" }
            }
            runOnUiThread {
                setStatus(if (ok == jobs.size) "已上传 $ok 个文件到当前电脑文件夹" else "已上传 $ok/${jobs.size} 个文件：$lastErr", ok != jobs.size)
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
        if (st.code == 401) throw RuntimeException("电脑已取消信任，请重新配对")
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
                if (pr.code == 401) throw RuntimeException("电脑已取消信任，请重新配对")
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
