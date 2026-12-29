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
    private data class Entry(val name: String, val path: String, val isDir: Boolean, val size: Long)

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
    private var currentPath = ""
    private var lastQuery = ""
    private var showHidden = false
    private var multiSelect = false
    private var entries: List<Entry> = emptyList()
    private val selected = linkedSetOf<String>()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val prefs = getSharedPreferences("files_phone", Context.MODE_PRIVATE)
        base = (prefs.getString("server", "") ?: "").trimEnd('/')
        token = prefs.getString("token", "") ?: ""
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.rgb(243, 245, 249))
            setPadding(dp(14), dp(14), dp(14), dp(20))
        }
        titleView = TextView(this).apply {
            text = "浏览电脑文件"
            textSize = 19f
            setTextColor(Color.rgb(27, 31, 39))
            setTypeface(Typeface.DEFAULT_BOLD)
        }
        root.addView(titleView)
        statusView = TextView(this).apply {
            text = "正在读取电脑目录…"
            textSize = 12f
            setTextColor(Color.rgb(90, 102, 120))
            setPadding(0, dp(6), 0, dp(8))
        }
        root.addView(statusView)

        val nav = row()
        nav.addView(button("← 上一级", false) { goUp() })
        nav.addView(button("刷新", false) { reload() })
        multiBtn = button("多选", false) { toggleMulti() }
        nav.addView(multiBtn)
        root.addView(nav)

        selectRow = row().apply { visibility = View.GONE }
        selectRow.addView(button("全选", false) { selectAllVisible() })
        selectRow.addView(button("取消全选", false) { clearSelection() })
        root.addView(selectRow)

        val ops = row()
        ops.addView(button("复制", false) { copySelection(false) })
        ops.addView(button("剪切", false) { copySelection(true) })
        ops.addView(button("粘贴到当前目录", true) { pasteHere() })
        root.addView(ops)
        val ops2 = row()
        ops2.addView(button("下载到手机", false) { downloadSelection() })
        ops2.addView(button("删除所选", false) { deleteSelection() })
        ops2.addView(button("上传手机文件", true) { pickUpload() })
        root.addView(ops2)
        val ops3 = row()
        ops3.addView(button("新建文件夹", false) { newFolder() })
        ops3.addView(button("重命名所选", false) { renameSelected() })
        ops3.addView(button("搜索", false) { searchHere() })
        root.addView(ops3)

        val hiddenRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, dp(6), 0, 0)
        }
        hiddenCheck = CheckBox(this).apply {
            text = "显示隐藏文件"
            textSize = 13f
            setTextColor(Color.rgb(36, 48, 68))
            isChecked = false
            buttonTintList = ColorStateList.valueOf(Color.rgb(37, 99, 235))
            setOnCheckedChangeListener { _, checked ->
                showHidden = checked
                if (lastQuery.isNotEmpty()) runSearch(lastQuery) else load(currentPath)
            }
        }
        hiddenRow.addView(hiddenCheck)
        root.addView(hiddenRow)

        val hint = TextView(this).apply {
            text = "点文件夹进入；左侧勾选框可直接选择文件或文件夹。点「多选」后，点任意一项都是勾选/取消，支持全选。下载文件夹会自动打包成 zip 并解压到手机。"
            textSize = 11f
            setTextColor(Color.rgb(110, 120, 135))
            setPadding(0, dp(2), 0, dp(8))
            setLineSpacing(dp(2).toFloat(), 1f)
        }
        root.addView(hint)
        val scroll = ScrollView(this).apply {
            setBackgroundColor(Color.rgb(243, 245, 249))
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
        background = rounded(if (primary) Color.rgb(37, 99, 235) else Color.rgb(232, 237, 247), 8)
        setTextColor(if (primary) Color.WHITE else Color.rgb(36, 48, 68))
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

    private fun visibleEntries(): List<Entry> = if (showHidden) entries else entries.filter { !it.name.startsWith(".") }

    private fun reload() {
        if (lastQuery.isNotEmpty()) runSearch(lastQuery) else load(currentPath)
    }

    private fun load(path: String) {
        lastQuery = ""
        val url = if (path.isEmpty()) "$base/api/fs/list?show_hidden=${if (showHidden) 1 else 0}"
        else "$base/api/fs/list?path=${enc(path)}${hiddenQuery()}"
        statusView.text = "正在读取…"
        Thread {
            try {
                val r = LanHttp.request(url, "GET", token, null, null)
                if (r.code == 401) {
                    runOnUiThread { statusView.text = "电脑已取消信任，请重新配对" }
                    return@Thread
                }
                if (r.code != 200) {
                    runOnUiThread { statusView.text = "无法打开该目录（HTTP ${r.code}）" }
                    return@Thread
                }
                val j = JSONObject(r.body)
                val arr = j.optJSONArray("entries") ?: JSONArray()
                val out = ArrayList<Entry>()
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    out.add(Entry(o.optString("name", ""), o.optString("path", ""), o.optBoolean("is_dir", false), o.optLong("size", 0)))
                }
                val actual = j.optString("path", path)
                runOnUiThread {
                    currentPath = actual
                    entries = out
                    selected.clear()
                    titleView.text = if (actual.isEmpty()) "浏览电脑文件" else actual
                    statusView.text = if (actual.isEmpty()) "电脑共享目录" else "共 ${visibleEntries().size} 项"
                    renderList()
                }
            } catch (e: Exception) {
                runOnUiThread { statusView.text = "连接不到电脑：${e.message ?: "网络错误"}" }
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

    private fun renderList() {
        listBox.removeAllViews()
        val visible = visibleEntries()
        if (visible.isEmpty()) {
            listBox.addView(TextView(this).apply {
                text = if (currentPath.isEmpty()) "电脑没有共享目录" else if (showHidden) "这个文件夹是空的" else "这个文件夹是空的（有隐藏文件时可勾选上方“显示隐藏文件”）"
                textSize = 13f
                setTextColor(Color.rgb(110, 120, 135))
                setPadding(dp(4), dp(16), dp(4), dp(16))
            })
            return
        }
        for (e in visible) {
            val checked = selected.contains(e.path)
            val item = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                background = rounded(if (checked) Color.rgb(219, 234, 254) else Color.WHITE, 4)
                setPadding(dp(4), dp(4), dp(10), dp(4))
            }
            val cb = CheckBox(this).apply {
                isChecked = checked
                isAllCaps = false
                minimumWidth = 0
                minimumHeight = 0
                setPadding(0, 0, 0, 0)
                buttonTintList = ColorStateList.valueOf(Color.rgb(37, 99, 235))
                layoutParams = LinearLayout.LayoutParams(dp(44), dp(44))
            }
            cb.setOnClickListener { toggleSelection(e.path) }
            item.addView(cb)
            val kind = TextView(this).apply {
                text = if (e.isDir) "文件夹" else "文件"
                textSize = 11f
                setTextColor(if (e.isDir) Color.rgb(37, 99, 235) else Color.rgb(120, 130, 145))
                layoutParams = LinearLayout.LayoutParams(dp(46), LinearLayout.LayoutParams.WRAP_CONTENT)
            }
            item.addView(kind)
            val name = TextView(this).apply {
                text = if (e.isDir) e.name else "${e.name} · ${sizeText(e.size)}"
                textSize = 14f
                setTextColor(Color.rgb(27, 31, 39))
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
            listBox.addView(item, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                topMargin = dp(3); bottomMargin = dp(3)
            })
        }
    }

    private fun updateSelectionStatus() {
        val count = visibleEntries().size
        statusView.text = if (selected.isEmpty()) "共 $count 项" else "已选 ${selected.size} 项（共 $count 项）"
    }

    private fun prompt(title: String, initial: String, onOk: (String) -> Unit) {
        val input = EditText(this).apply {
            setSingleLine(true)
            inputType = InputType.TYPE_CLASS_TEXT
            if (initial.isNotEmpty()) setText(initial)
            setTextColor(Color.rgb(27, 31, 39))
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
                    runOnUiThread { statusView.text = "搜索失败（HTTP ${r.code}）" }
                    return@Thread
                }
                val j = JSONObject(r.body)
                val arr = j.optJSONArray("entries") ?: JSONArray()
                val out = ArrayList<Entry>()
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    out.add(Entry(o.optString("name", ""), o.optString("path", ""), o.optBoolean("is_dir", false), o.optLong("size", 0)))
                }
                runOnUiThread {
                    entries = out
                    selected.clear()
                    titleView.text = "搜索：$q"
                    statusView.text = if (out.isEmpty()) "没有找到匹配项" else "找到 ${visibleEntries().size} 项（点文件夹进入它所在位置，点左侧勾选框选择）"
                    renderList()
                }
            } catch (e: Exception) {
                runOnUiThread { statusView.text = "搜索失败：${e.message ?: "网络错误"}" }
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

    private fun saveDir(): File {
        val baseDir = getExternalFilesDir(android.os.Environment.DIRECTORY_DOWNLOADS) ?: filesDir
        return File(baseDir, "Files闪传").apply { mkdirs() }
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

    private fun downloadSelection() {
        val targets = visibleEntries().filter { selected.contains(it.path) }
        if (targets.isEmpty()) {
            Toast.makeText(this, "请先勾选要下载的文件或文件夹", Toast.LENGTH_SHORT).show()
            return
        }
        statusView.text = "正在下载 ${targets.size} 项到手机…"
        val baseDir = saveDir()
        val useHidden = showHidden
        Thread {
            var ok = 0
            var lastErr = ""
            for (t in targets) {
                try {
                    if (t.isDir) {
                        val zip = File(cacheDir, "remote_${System.currentTimeMillis()}.zip")
                        try {
                            LanHttp.download("$base/api/fs/download_zip?path=${enc(t.path)}&show_hidden=${if (useHidden) 1 else 0}", token, zip)
                            val dest = uniqueFile(baseDir, t.name)
                            extractZip(zip, dest)
                            ok++
                        } finally {
                            zip.delete()
                        }
                    } else {
                        val dest = uniqueFile(baseDir, t.name)
                        LanHttp.download("$base/api/fs/download?path=${enc(t.path)}", token, dest)
                        ok++
                    }
                } catch (e: Exception) {
                    lastErr = e.message ?: "下载失败"
                }
                runOnUiThread { statusView.text = "正在下载 $ok/${targets.size} 项…" }
            }
            runOnUiThread {
                statusView.text = if (ok == targets.size) "已下载 $ok 项到 ${baseDir.absolutePath}" else "已下载 $ok/${targets.size} 项" + (if (lastErr.isEmpty()) "" else "：$lastErr")
                Toast.makeText(this, "下载完成：$ok 项", Toast.LENGTH_SHORT).show()
            }
        }.start()
    }

    private fun deleteSelection() {
        if (selected.isEmpty()) return
        AlertDialog.Builder(this).setTitle("删除所选").setMessage("确定删除选中的 ${selected.size} 项吗？")
            .setPositiveButton("删除") { _, _ -> doDelete() }
            .setNegativeButton("取消", null)
            .show()
    }

    private fun doDelete() {
        val paths = JSONArray().apply { for (p in selected) put(p) }
        val body = JSONObject().put("paths", paths).toString().toByteArray(StandardCharsets.UTF_8)
        statusView.text = "正在删除…"
        Thread {
            try {
                val r = LanHttp.request("$base/api/fs/delete", "POST", token, "application/json", body)
                runOnUiThread {
                    if (r.code == 200) {
                        statusView.text = "已删除"
                        reload()
                    } else statusView.text = "删除失败（HTTP ${r.code}）"
                }
            } catch (e: Exception) {
                runOnUiThread { statusView.text = "删除失败：${e.message ?: "网络错误"}" }
            }
        }.start()
    }

    private fun pickUpload() {
        if (currentPath.isEmpty()) {
            Toast.makeText(this, "请先进入一个电脑文件夹再上传", Toast.LENGTH_SHORT).show()
            return
        }
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }
        try { startActivityForResult(i, REQ_UPLOAD) } catch (_: Exception) { Toast.makeText(this, "无法打开文件选择器", Toast.LENGTH_SHORT).show() }
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != REQ_UPLOAD || resultCode != RESULT_OK || data == null) return
        val uris = ArrayList<Uri>()
        val clip = data.clipData
        if (clip != null) for (i in 0 until clip.itemCount) clip.getItemAt(i).uri?.let { uris.add(it) }
        else data.data?.let { uris.add(it) }
        if (uris.isEmpty()) return
        val dir = currentPath
        statusView.text = "正在上传 ${uris.size} 个文件到电脑…"
        Thread {
            var ok = 0
            var lastErr = ""
            for (u in uris) {
                try {
                    val name = displayName(u)
                    val bytes = contentResolver.openInputStream(u)?.use { inp ->
                        val bo = ByteArrayOutputStream()
                        val buf = ByteArray(64 * 1024)
                        while (true) {
                            val n = inp.read(buf)
                            if (n < 0) break
                            bo.write(buf, 0, n)
                        }
                        bo.toByteArray()
                    } ?: continue
                    val startBody = JSONObject().put("name", name).put("size", bytes.size.toLong()).put("dest_dir", dir).toString().toByteArray(StandardCharsets.UTF_8)
                    val st = LanHttp.request("$base/api/upload/start", "POST", token, "application/json", startBody)
                    if (st.code != 200) throw RuntimeException("开始上传失败（${st.code}）")
                    val id = JSONObject(st.body).getString("id")
                    var off = 0
                    val chunk = 4 * 1024 * 1024
                    while (off < bytes.size) {
                        val n = minOf(chunk, bytes.size - off)
                        val part = bytes.copyOfRange(off, off + n)
                        val pr = LanHttp.request("$base/api/upload/$id?offset=$off", "PUT", token, "application/octet-stream", part)
                        if (pr.code != 200) throw RuntimeException("上传分片失败（${pr.code}）")
                        off += n
                    }
                    val fin = LanHttp.request("$base/api/upload/$id/finish", "POST", token, null, null)
                    if (fin.code != 200) throw RuntimeException("完成上传失败（${fin.code}）")
                    ok++
                } catch (e: Exception) {
                    lastErr = e.message ?: "上传失败"
                }
            }
            runOnUiThread {
                statusView.text = if (ok == uris.size) "已上传 $ok 个文件到当前电脑文件夹" else "已上传 $ok/${uris.size} 个文件" + (if (lastErr.isEmpty()) "" else "：$lastErr")
                reload()
            }
        }.start()
    }

    private fun displayName(u: Uri): String {
        try {
            contentResolver.query(u, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) return c.getString(0)
            }
        } catch (_: Exception) {}
        return u.lastPathSegment ?: "upload.bin"
    }

    private fun sizeText(n: Long): String {
        val units = arrayOf("B", "KB", "MB", "GB", "TB")
        var v = n.toDouble()
        var i = 0
        while (v >= 1024 && i < units.size - 1) { v /= 1024; i++ }
        return if (i == 0) "${v.toLong()} ${units[i]}" else String.format(java.util.Locale.US, "%.1f %s", v, units[i])
    }
}
