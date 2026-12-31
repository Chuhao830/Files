package com.chuhao.filesphone

import android.Manifest
import android.app.Activity
import android.app.AlertDialog
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentResolver
import android.content.ContentUris
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.Settings
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.view.GestureDetector
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.widget.Button
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import org.json.JSONObject
import java.io.File
import java.nio.charset.StandardCharsets
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID

/**
 * Files phone companion: pair once with the address and 6-digit code shown on the PC, then send any file or folder through
 * the built-in browser (the system DocumentsUI crashes on some ROMs) or the photo/video library. Pairing keeps a token on the
 * phone and a trusted-device entry on the PC; later sends need no code or QR scan. Transfers run in foreground services and
 * survive screen lock; the app also runs a local receive server so the PC can send files back to the phone.
 */
class MainActivity : SwipeBackActivity() {
    companion object {
        private const val REQ_PICK_FOLDER = 102
        private const val REQ_BROWSER = 103
        private const val REQ_QR_SCAN = 104
        private const val REQ_PERMISSIONS = 201
        private const val REQ_SCAN_PERMISSION = 202
        private const val STATE_DISCONNECTED = 0
        private const val STATE_CONNECTED = 1
        private const val STATE_ACTIVE = 2
        private const val STATE_CONNECTING = 3
        private const val STATE_UI_SETTINGS = "ui_settings_open"
        private const val STATE_UI_TAB = "ui_tab"
        private const val STATE_UI_SCROLL = "ui_scroll"
        private val LINK_GREEN get() = Theme.green
        private val LINK_ORANGE get() = Theme.warn
        private val LINK_RED get() = Theme.red
    }

    private lateinit var status: TextView
    private lateinit var serverEdit: EditText
    private lateinit var codeEdit: EditText
    private lateinit var pairBtn: Button
    private lateinit var discoverBtn: Button
    private lateinit var scanBtn: Button
    private lateinit var trustedBox: LinearLayout
    private lateinit var trustedName: TextView
    private lateinit var removeTrustBtn: Button
    private lateinit var rePairBtn: Button
    private lateinit var permissionStatus: TextView
    private lateinit var permissionBtn: Button
    private lateinit var filesBtn: Button
    private lateinit var folderBtn: Button
    private lateinit var albumBtn: Button
    private lateinit var recvDirLabel: TextView
    private lateinit var recvResetBtn: Button
    private lateinit var logView: TextView
    private lateinit var queueLabel: TextView
    private lateinit var historyBox: LinearLayout
    private lateinit var queueBox: LinearLayout
    private lateinit var pcListBox: LinearLayout
    private lateinit var queueSummary: TextView
    private lateinit var queueProgress: android.widget.ProgressBar
    private lateinit var queueToggleBtn: Button
    private var liveName = ""
    private var liveOffset = 0L
    private var liveSize = 0L
    private var liveSpeed = 0L
    private var historyAll = false
    private var historyFilter = 0 // 0 全部 1 发送 2 接收 3 失败
    private var historyToggleBtn: Button? = null
    private var historyFilterBtns: List<Button> = emptyList()
    private var queueBaseSummary = ""
    private lateinit var boardEdit: EditText
    private lateinit var boardStatus: TextView
    private lateinit var indicatorDot: View
    private lateinit var statusRow: LinearLayout
    private lateinit var tabsRow: LinearLayout
    private lateinit var topBar: LinearLayout
    private lateinit var gearBtn: Button
    private lateinit var contentScroll: ScrollView
    private lateinit var pageHost: LinearLayout
    private lateinit var settingsPage: LinearLayout
    private var transferPage: LinearLayout? = null
    private var boardPage: LinearLayout? = null
    private var devicePage: LinearLayout? = null
    private var tabButtons: List<Pair<TextView, View>> = emptyList()
    private var currentTab = 0
    private var settingsOpen = false
    private lateinit var recvDirSettingsLabel: TextView
    private lateinit var recvCountLabel: TextView
    private lateinit var statSent: TextView
    private lateinit var statSize: TextView
    private lateinit var statSpeed: TextView
    private var linkState = STATE_DISCONNECTED
    private var linkPulse = false
    private val linkHandler = Handler(Looper.getMainLooper())
    private val linkTicker = object : Runnable {
        override fun run() {
            if (linkState == STATE_ACTIVE || linkState == STATE_CONNECTING) {
                linkPulse = !linkPulse
                applyIndicator()
            }
            linkHandler.postDelayed(this, 460)
        }
    }
    private var boardVersion = -1L
    private var boardPinned = false
    private var boardHistory: List<Pair<Long, String>> = emptyList()
    private var boardHistoryKey = ""
    private var boardApplyingRemote = false
    private var boardDirty = false
    private val boardHandler = Handler(Looper.getMainLooper())
    private val boardTicker = object : Runnable {
        override fun run() {
            refreshBoard()
            boardHandler.postDelayed(this, 800)
        }
    }
    private val boardSendDebounce = Runnable { sendBoardEdit() }
    private var trusted = false
    private var pendingAlbum = false
    private var pendingQr = false
    private var discovering = false
    private val logs = ArrayDeque<String>()

    private val prefs by lazy { getSharedPreferences("files_phone", Context.MODE_PRIVATE) }

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent?.action == UploadService.ACTION_PROGRESS) {
                liveName = intent.getStringExtra(UploadService.EXTRA_NAME) ?: ""
                liveOffset = intent.getLongExtra(UploadService.EXTRA_OFFSET, 0)
                liveSize = intent.getLongExtra(UploadService.EXTRA_SIZE, 0)
                liveSpeed = intent.getLongExtra(UploadService.EXTRA_SPEED, 0)
                updateQueueProgress()
                return
            }
            val text = intent?.getStringExtra(UploadService.EXTRA_TEXT) ?: intent?.getStringExtra(ReceiveService.EXTRA_TEXT) ?: return
            if (intent?.action == UploadService.ACTION_STATE) appendLog(text) else {
                appendLog(text)
                if (text.contains("已收到：")) renderHistory()
            }
            if (!text.contains("正在传") && !text.contains("正在")) status.text = text
            if (text.startsWith("已保存：") || text.contains("全部传输完成") || text.contains("发送失败") || text.contains("已停止")) {
                liveName = ""
                liveOffset = 0
                liveSize = 0
                liveSpeed = 0
                updateQueueProgress()
            }
            val progress = text.contains("正在传 ") || text.contains("正在接收 ") || text.contains("正在同步")
            when {
                progress && trusted -> setLinkState(STATE_ACTIVE)
                text.contains("失败") || text.contains("取消信任") || text.contains("断开") -> setLinkState(STATE_DISCONNECTED)
                trusted && !progress -> setLinkState(STATE_CONNECTED)
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // No window transition: switching the look rebuilds the screen in place (see rebuildForTheme), and the
        // activity-wide fade that came with it was the visible "render" the user saw while it switched.
        window.setWindowAnimations(0)
        Theme.apply(this)
        if (Build.VERSION.SDK_INT >= 33) requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), REQ_PERMISSIONS)
        buildUi(savedInstanceState)
    }

    /**
     * Builds the whole screen: the top bar, the pages, the settings page and every card on it.
     * Called from `onCreate`, and again by `rebuildForTheme` when the light/dark palette changes — rebuilding the
     * views in place keeps the activity (and its scroll, services and listeners) instead of recreating it.
     */
    private fun buildUi(state: Bundle?) {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Theme.bg)
            fitsSystemWindows = true
        }

        // Top bar: app title + settings gear (separate settings page).
        topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(16), dp(12), dp(16), dp(8))
        }
        topBar.addView(ImageView(this).apply {
            setImageResource(R.mipmap.ic_launcher)
            layoutParams = LinearLayout.LayoutParams(dp(42), dp(42)).apply { rightMargin = dp(10) }
        })
        val heading = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        heading.addView(TextView(this).apply {
            text = "Files 闪传"
            textSize = 20f
            setTextColor(Theme.textPrimary)
            setTypeface(Typeface.DEFAULT_BOLD)
        })
        heading.addView(TextView(this).apply {
            text = "仅 Wi‑Fi 局域网 · 锁屏不断传 · 信任设备免重复配对"
            textSize = 11f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(2), 0, 0)
        })
        topBar.addView(heading, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        gearBtn = styledButton("设置", false).apply {
            textSize = 12f
            setPadding(dp(12), dp(7), dp(12), dp(7))
            minWidth = 0
            minimumWidth = 0
        }
        topBar.addView(gearBtn)
        root.addView(topBar, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))

        // Fixed connection strip with the three-state indicator light (same colors as desktop):
        // connected = green, in progress/pairing = orange blinking, disconnected = red.
        statusRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = rounded(Theme.infoBg, 8)
            setPadding(dp(12), dp(10), dp(12), dp(10))
        }
        indicatorDot = View(this).apply {
            background = rounded(LINK_RED, 99)
            layoutParams = LinearLayout.LayoutParams(dp(10), dp(10)).apply { rightMargin = dp(8) }
        }
        statusRow.addView(indicatorDot)
        status = TextView(this).apply {
            text = "尚未连接电脑"
            textSize = 13f
            setTextColor(Theme.infoText)
        }
        statusRow.addView(status, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        root.addView(statusRow, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
            leftMargin = dp(16); rightMargin = dp(16); bottomMargin = dp(8)
        })

        // Top segmented tabs: 传输 / 白板 / 设备.
        tabsRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(dp(8), 0, dp(8), 0)
            setBackgroundColor(Color.TRANSPARENT)
        }
        val labels = listOf("传输", "白板", "设备")
        val tabs = ArrayList<Pair<TextView, View>>()
        for (i in labels.indices) {
            val cell = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; gravity = Gravity.CENTER_HORIZONTAL }
            val label = TextView(this).apply {
                text = labels[i]
                textSize = 14f
                gravity = Gravity.CENTER
                setPadding(0, dp(10), 0, dp(8))
            }
            val under = View(this).apply {
                setBackgroundColor(Theme.accent)
                layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(2))
            }
            cell.addView(label, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
            cell.addView(under)
            cell.setOnClickListener {
                settingsOpen = false
                selectTab(i)
            }
            tabsRow.addView(cell, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            tabs.add(Pair(label, under))
        }
        tabButtons = tabs
        root.addView(tabsRow, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))

        // Scrollable page host.
        contentScroll = ScrollView(this).apply {
            isFillViewport = true
            setBackgroundColor(Theme.bg)
        }
        pageHost = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(10), dp(16), dp(24))
        }
        contentScroll.addView(pageHost)
        root.addView(contentScroll, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f))

        // ------------------------------- 传输页 -------------------------------
        val transfer = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }

        val actionsCard = card()
        actionsCard.addView(cardTitle("发送到电脑"))
        filesBtn = styledButton("选择文件 / 文件夹发送", true)
        folderBtn = styledButton("发送整个文件夹", false)
        albumBtn = styledButton("导入相册照片和视频", false)
        val remoteBtn = styledButton("浏览电脑文件", false)
        actionsCard.addView(filesBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(10) })
        actionsCard.addView(folderBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(7) })
        actionsCard.addView(albumBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(7) })
        actionsCard.addView(remoteBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(7) })
        actionsCard.addView(TextView(this).apply {
            text = "内置文件浏览器可一次勾选多个文件，也可发送整个文件夹并保留子目录结构；传输中锁屏或切到后台会继续，失败自动重试 3 次。"
            textSize = 11f
            setTextColor(Theme.textMuted)
            setPadding(0, dp(9), 0, 0)
            setLineSpacing(dp(2).toFloat(), 1f)
        })
        transfer.addView(actionsCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(10) })

        // Receive & save card (quick folder entry; full management lives in Settings).
        val recvCard = card()
        recvCard.addView(cardTitle("接收与保存"))
        recvDirLabel = TextView(this).apply {
            textSize = 12f
            setTextColor(Theme.textBody)
            setPadding(0, dp(6), 0, dp(4))
            setLineSpacing(dp(2).toFloat(), 1f)
        }
        recvCard.addView(recvDirLabel)
        recvCountLabel = TextView(this).apply {
            textSize = 12f
            setTextColor(Theme.textBody)
            setPadding(0, dp(2), 0, dp(8))
        }
        recvCard.addView(recvCountLabel)
        val recvButtons = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val recvPickBtn = styledButton("更改文件夹", false)
        recvResetBtn = styledButton("恢复默认", false)
        recvButtons.addView(recvPickBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(6) })
        recvButtons.addView(recvResetBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        recvCard.addView(recvButtons)
        transfer.addView(recvCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(10) })

        // Session statistics card.
        val statsCard = card()
        statsCard.addView(cardTitle("本次传输"))
        val statsRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; setPadding(0, dp(8), 0, dp(0)) }
        fun statColumn(title: String): Pair<LinearLayout, TextView> {
            val col = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
            col.addView(TextView(this).apply { text = title; textSize = 11f; setTextColor(Theme.textSecondary) })
            val value = TextView(this).apply { text = "—"; textSize = 16f; setTextColor(Theme.textPrimary); setTypeface(Typeface.DEFAULT_BOLD); setPadding(0, dp(3), 0, 0) }
            col.addView(value)
            return Pair(col, value)
        }
        val (c1, v1) = statColumn("已发送")
        val (c2, v2) = statColumn("容量")
        val (c3, v3) = statColumn("平均速度")
        statsRow.addView(c1, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        statsRow.addView(c2, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        statsRow.addView(c3, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        statsCard.addView(statsRow)
        statSent = v1; statSize = v2; statSpeed = v3
        transfer.addView(statsCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(10) })

        // Send queue card: whole-queue pause, per-file pause/stop/remove, reorder.
        val queueCard = card()
        queueCard.addView(cardTitle("发送队列"))
        queueSummary = TextView(this).apply {
            textSize = 12f
            setTextColor(Theme.textBody)
            setPadding(0, dp(4), 0, dp(6))
        }
        queueCard.addView(queueSummary)
        queueProgress = android.widget.ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progress = 0
            visibility = View.GONE
        }
        queueCard.addView(queueProgress, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(6)).apply { bottomMargin = dp(6) })
        val queueButtons = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        queueToggleBtn = styledButton("暂停队列", false)
        val queueClearBtn = styledButton("清空待传", false)
        queueButtons.addView(queueToggleBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(6) })
        queueButtons.addView(queueClearBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        queueCard.addView(queueButtons)
        queueBox = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(0, dp(6), 0, 0) }
        queueCard.addView(queueBox)
        transfer.addView(queueCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(10) })
        queueToggleBtn.setOnClickListener {
            val paused = UploadQueue.isPaused(this)
            UploadQueue.setPaused(this, !paused)
            if (paused) {
                UploadService.start(applicationContext)
                status.text = "继续发送队列"
            } else {
                UploadService.requestCancel("")
                status.text = "队列已暂停，已在传的文件会在当前分片后停下"
            }
            renderHistory()
        }
        queueClearBtn.setOnClickListener {
            AlertDialog.Builder(this).setTitle("清空待传队列").setMessage("只会移除还没开始传的文件，已完成的记录会保留。")
                .setNegativeButton("取消", null).setPositiveButton("清空") { _, _ ->
                    UploadService.requestCancel("")
                    UploadQueue.save(applicationContext, emptyList())
                    renderHistory()
                }.show()
        }

        // Recent transfers card.
        val historyCard = card()
        historyCard.addView(cardTitle("最近传输"))
        queueLabel = TextView(this).apply {
            textSize = 12f
            setTextColor(Theme.textBody)
            setPadding(0, dp(4), 0, dp(4))
        }
        historyCard.addView(queueLabel)
        logView = TextView(this).apply {
            text = ""
            textSize = 12f
            setTextColor(Theme.textBody)
            setPadding(0, dp(2), 0, dp(6))
            setLineSpacing(dp(2).toFloat(), 1f)
        }
        historyCard.addView(logView)
        val filterRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; setPadding(0, dp(2), 0, dp(4)) }
        val filterNames = listOf("全部", "发送", "接收", "失败")
        val btns = mutableListOf<Button>()
        for ((i, label) in filterNames.withIndex()) {
            val b = styledButton(label, historyFilter == i)
            b.textSize = 11f
            b.setPadding(dp(6), dp(6), dp(6), dp(6))
            b.setOnClickListener {
                historyFilter = i
                historyFilterBtns = btns
                refreshHistoryFilter()
                renderHistory()
            }
            btns.add(b)
            filterRow.addView(b, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(4) })
        }
        historyFilterBtns = btns
        historyCard.addView(filterRow)
        historyBox = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        historyCard.addView(historyBox)
        val toggleAllBtn = styledButton("查看全部", false)
        toggleAllBtn.setOnClickListener {
            historyAll = !historyAll
            toggleAllBtn.text = if (historyAll) "只看最近" else "查看全部"
            renderHistory()
        }
        historyToggleBtn = toggleAllBtn
        historyCard.addView(toggleAllBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) })
        val clearBtn = styledButton("清空历史记录", false)
        clearBtn.setOnClickListener {
            TransferHistory.clear(applicationContext)
            renderHistory()
        }
        historyCard.addView(clearBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) })
        transfer.addView(historyCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        transferPage = transfer

        // ------------------------------- 白板页 -------------------------------
        val board = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val boardCard = card()
        boardCard.addView(cardTitle("内容白板"))
        boardEdit = EditText(this).apply {
            hint = "在这里输入或粘贴文字、网址，电脑和手机会自动同步"
            textSize = 14f
            setTextColor(Theme.textPrimary)
            setHintTextColor(Theme.textFieldHint)
            minLines = 4
            maxLines = 10
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE
            background = rounded(Theme.card, 5)
            setPadding(dp(10), dp(8), dp(10), dp(8))
        }
        boardEdit.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
            override fun afterTextChanged(s: Editable?) {
                if (!boardApplyingRemote) boardDirty = true
            }
        })
        boardCard.addView(boardEdit, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(8) })
        boardStatus = TextView(this).apply {
            text = "直接在这里修改，改完点「更新白板」，电脑端会自动刷新"
            textSize = 11f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(6), 0, dp(8))
        }
        boardCard.addView(boardStatus)
        val boardButtons = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val updateBoardBtn = styledButton("更新白板", true)
        val copyBoardBtn = styledButton("复制内容", true)
        val historyBoardBtn = styledButton("历史版本", false)
        boardButtons.addView(updateBoardBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(6) })
        boardButtons.addView(copyBoardBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(6) })
        boardButtons.addView(historyBoardBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        boardCard.addView(boardButtons)
        board.addView(boardCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        boardPage = board
        updateBoardBtn.setOnClickListener { sendBoardEdit() }
        copyBoardBtn.setOnClickListener {
            val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            cm.setPrimaryClip(ClipData.newPlainText("Files 白板", boardEdit.text.toString()))
            boardStatus.text = "已复制白板内容到剪贴板"
            Toast.makeText(this, "已复制白板内容", Toast.LENGTH_SHORT).show()
        }
        historyBoardBtn.setOnClickListener { showBoardHistoryDialog() }

        // ------------------------------- 设备页 -------------------------------
        val device = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val connectCard = card()
        connectCard.addView(cardTitle("连接电脑"))
        connectCard.addView(TextView(this).apply {
            text = "同一 Wi‑Fi 下点「自动查找电脑」或「扫码连接」；配对一次后本机就是信任设备，电脑端口和配对码都会保留，不用每次重输。"
            textSize = 12f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(4), 0, dp(8))
            setLineSpacing(dp(2).toFloat(), 1f)
        })
        val findRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        discoverBtn = styledButton("自动查找电脑", false)
        scanBtn = styledButton("扫码连接", false)
        findRow.addView(discoverBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(6) })
        findRow.addView(scanBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        connectCard.addView(findRow, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(8) })
        serverEdit = EditText(this).apply {
            hint = "电脑地址（自动查找或扫码后自动填写）"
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
        trustedBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
            setPadding(0, dp(10), 0, 0)
        }
        trustedName = TextView(this).apply {
            textSize = 13f
            setTextColor(Theme.textPrimary)
            setTypeface(Typeface.DEFAULT_BOLD)
        }
        trustedBox.addView(trustedName)
        trustedBox.addView(TextView(this).apply {
            text = "这台电脑已加入信任设备：以后直接选择文件发送，无需再扫码或输入验证码。"
            textSize = 12f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(4), 0, dp(8))
        })
        val trustButtons = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        removeTrustBtn = styledButton("移除这台电脑的信任", false)
        rePairBtn = styledButton("重新配对", false)
        trustButtons.addView(removeTrustBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(6) })
        trustButtons.addView(rePairBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        trustedBox.addView(trustButtons)
        connectCard.addView(trustedBox)
        device.addView(connectCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(10) })

        val pcsCard = card()
        pcsCard.addView(cardTitle("信任的电脑"))
        pcsCard.addView(TextView(this).apply {
            text = "配对过的电脑都会留在这里；换电脑时点「切换」即可，不用重新扫码。"
            textSize = 12f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(4), 0, dp(8))
            setLineSpacing(dp(2).toFloat(), 1f)
        })
        pcListBox = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        pcsCard.addView(pcListBox)
        device.addView(pcsCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        devicePage = device

        // ------------------------------- 设置页 -------------------------------
        settingsPage = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; visibility = View.GONE }
        settingsPage.addView(TextView(this).apply {
            text = "设置"
            textSize = 18f
            setTextColor(Theme.textPrimary)
            setTypeface(Typeface.DEFAULT_BOLD)
            setPadding(dp(2), 0, 0, dp(8))
        })
        val permissionCard = card()
        permissionCard.addView(cardTitle("文件访问权限"))
        permissionStatus = TextView(this).apply {
            textSize = 12f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(4), 0, dp(8))
            setLineSpacing(dp(2).toFloat(), 1f)
        }
        permissionCard.addView(permissionStatus)
        permissionBtn = styledButton("授权所有文件访问", true)
        permissionBtn.setOnClickListener { openAllFilesSettings() }
        permissionCard.addView(permissionBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        settingsPage.addView(permissionCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(10) })

        val recvSettingsCard = card()
        recvSettingsCard.addView(cardTitle("接收文件夹"))
        recvDirSettingsLabel = TextView(this).apply {
            textSize = 12f
            setTextColor(Theme.textBody)
            setPadding(0, dp(6), 0, dp(8))
            setLineSpacing(dp(2).toFloat(), 1f)
        }
        recvSettingsCard.addView(recvDirSettingsLabel)
        val recvSettingsButtons = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val recvPickSettingsBtn = styledButton("更改文件夹", true)
        val recvResetSettingsBtn = styledButton("恢复默认", false)
        recvSettingsButtons.addView(recvPickSettingsBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(6) })
        recvSettingsButtons.addView(recvResetSettingsBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        recvSettingsCard.addView(recvSettingsButtons)
        val recvCopyBtn = styledButton("复制接收路径", false)
        recvCopyBtn.setOnClickListener {
            val custom = (prefs.getString("recv_dir", "") ?: "").trim()
            val path = if (custom.isNotEmpty() && File(custom).isDirectory) custom
            else ReceiveService.defaultRecvDir(applicationContext).absolutePath
            val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            cm.setPrimaryClip(ClipData.newPlainText("Files 闪传接收路径", path))
            Toast.makeText(this, "已复制：$path", Toast.LENGTH_SHORT).show()
        }
        recvSettingsCard.addView(recvCopyBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) })
        settingsPage.addView(recvSettingsCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(10) })

        val behaviorCard = card()
        behaviorCard.addView(cardTitle("锁屏与后台传输"))
        behaviorCard.addView(TextView(this).apply {
            text = "传输在系统前台服务中运行，锁屏或切到后台不会中断；失败自动重试 3 次。收到电脑文件时，若已设置默认接收文件夹，会直接保存到该文件夹，不再自动创建日期/发送方子文件夹。"
            textSize = 12f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(6), 0, dp(0))
            setLineSpacing(dp(2).toFloat(), 1f)
        })
        settingsPage.addView(behaviorCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(10) })

        // 外观：跟随系统 / 浅色 / 深色（整端同一套配色）
        val themeCard = card()
        themeCard.addView(cardTitle("外观"))
        val themeHint = TextView(this).apply {
            text = "整端配色随这里切换；「跟随系统」会跟着手机的深色模式自动变。"
            textSize = 12f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(4), 0, dp(8))
            setLineSpacing(dp(2).toFloat(), 1f)
        }
        themeCard.addView(themeHint)
        val themeRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val themeModes = listOf(Theme.MODE_SYSTEM to "跟随系统", Theme.MODE_LIGHT to "浅色", Theme.MODE_DARK to "深色")
        val themeButtons = mutableListOf<Button>()
        for ((mode, label) in themeModes) {
            val b = styledButton(label, Theme.mode(this) == mode)
            b.textSize = 12f
            b.setOnClickListener {
                if (Theme.mode(this) != mode) {
                    Theme.setMode(this, mode)
                    rebuildForTheme()
                }
            }
            themeButtons.add(b)
            themeRow.addView(b, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(4) })
        }
        themeCard.addView(themeRow)
        settingsPage.addView(themeCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(10) })

        // 设备与网络：电脑上显示的名字、仅 Wi‑Fi 限制
        val deviceCard = card()
        deviceCard.addView(cardTitle("设备与网络"))
        deviceCard.addView(TextView(this).apply {
            text = "这台手机在电脑「信任设备」里显示的名字"
            textSize = 12f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(4), 0, dp(4))
        })
        val deviceNameEdit = EditText(this).apply {
            textSize = 14f
            setSingleLine()
            setText(DeviceInfo.name(this@MainActivity))
            setTextColor(Theme.textPrimary)
            setHintTextColor(Theme.textFieldHint)
            hint = "设备名称"
            background = rounded(Theme.cardAlt, 5)
            setPadding(dp(10), dp(8), dp(10), dp(8))
        }
        deviceCard.addView(deviceNameEdit, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        val nameSave = styledButton("保存名称", true)
        nameSave.setOnClickListener {
            val v = deviceNameEdit.text.toString().trim()
            if (v.isEmpty()) {
                Toast.makeText(this, "名称不能为空", Toast.LENGTH_SHORT).show()
            } else {
                DeviceInfo.set(this, v)
                Toast.makeText(this, "已保存，电脑下次连接会显示新名称", Toast.LENGTH_SHORT).show()
            }
        }
        deviceCard.addView(nameSave, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) })
        // 自绘开关：系统 Switch 在部分机型的主题下图标会错位/透明
        val wifiSwitch = ToggleRow(this, "只在 Wi‑Fi 下传输", prefs.getBoolean("wifi_only", false)) { checked ->
            prefs.edit().putBoolean("wifi_only", checked).apply()
            status.text = if (checked) "已开启：非 Wi‑Fi 时不会发起传输" else "已关闭 Wi‑Fi 限制"
        }
        deviceCard.addView(wifiSwitch)
        val bootSwitch = ToggleRow(this, "开机后自动保持可接收", prefs.getBoolean("boot_autostart", false)) { checked ->
            prefs.edit().putBoolean("boot_autostart", checked).apply()
            Toast.makeText(this, if (checked) "开机后会在已配对时自动启动接收服务" else "已关闭开机自启", Toast.LENGTH_SHORT).show()
        }
        deviceCard.addView(bootSwitch)
        val notifySwitch = ToggleRow(this, "传输完成时通知我", prefs.getBoolean("notify_done", true)) { checked ->
            prefs.edit().putBoolean("notify_done", checked).commit()
        }
        deviceCard.addView(notifySwitch)
        val portLabel = TextView(this).apply {
            textSize = 12f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(10), 0, 0)
            setLineSpacing(dp(2).toFloat(), 1f)
        }
        fun refreshPortLabel() {
            val p = prefs.getInt("recv_port", 0)
            portLabel.text = if (p > 0) {
                "接收端口：$p（手机端自动分配，配对时已通报给电脑；路由器或防火墙放行这个端口即可从电脑发到手机）"
            } else {
                "接收端口：尚未启动（配对成功并保持 App 在后台后会分配，并自动通报给电脑）"
            }
        }
        refreshPortLabel()
        deviceCard.addView(portLabel)
        val portRefresh = styledButton("刷新端口信息", false)
        portRefresh.setOnClickListener { refreshPortLabel() }
        deviceCard.addView(portRefresh, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) })
        settingsPage.addView(deviceCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(10) })

        // 清理：历史记录与缓存
        val cleanCard = card()
        cleanCard.addView(cardTitle("清理"))
        cleanCard.addView(TextView(this).apply {
            text = "历史记录最多保留 100 条；缓存是解码和缩略图留下的临时文件，可随时清掉。"
            textSize = 12f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(4), 0, dp(8))
            setLineSpacing(dp(2).toFloat(), 1f)
        })
        val cleanButtons = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val clearHistoryBtn = styledButton("清空历史", false)
        val clearCacheBtn = styledButton("清理缓存", false)
        cleanButtons.addView(clearHistoryBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(6) })
        cleanButtons.addView(clearCacheBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        cleanCard.addView(cleanButtons)
        clearHistoryBtn.setOnClickListener {
            TransferHistory.clear(applicationContext)
            renderHistory()
            Toast.makeText(this, "历史记录已清空", Toast.LENGTH_SHORT).show()
        }
        clearCacheBtn.setOnClickListener {
            var freed = 0L
            for (dir in listOf(cacheDir, externalCacheDir)) {
                if (dir == null) continue
                dir.listFiles()?.forEach { f -> freed += f.length(); f.deleteRecursively() }
            }
            Toast.makeText(this, "已清理缓存 ${sizeText(freed)}", Toast.LENGTH_SHORT).show()
        }
        settingsPage.addView(cleanCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(10) })

        val aboutCard = card()
        aboutCard.addView(cardTitle("关于"))
        val versionName = try { packageManager.getPackageInfo(packageName, 0).versionName } catch (_: Exception) { "1.2.66" }
        aboutCard.addView(TextView(this).apply {
            text = "Files 闪传 · Android 伴侣 App · 版本 $versionName\n仅局域网直连，不上传云端。"
            textSize = 12f
            setTextColor(Theme.textSecondary)
            setPadding(0, dp(6), 0, dp(0))
            setLineSpacing(dp(2).toFloat(), 1f)
        })
        settingsPage.addView(aboutCard, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))

        pageHost.addView(transfer)
        pageHost.addView(board)
        pageHost.addView(device)
        pageHost.addView(settingsPage)
        transfer.visibility = View.VISIBLE
        board.visibility = View.GONE
        device.visibility = View.GONE
        settingsPage.visibility = View.GONE
        selectTab(0)

        setContentView(root)

        gearBtn.setOnClickListener {
            if (settingsOpen) closeSettings() else openSettings()
        }

        pairBtn.setOnClickListener { pair() }
        discoverBtn.setOnClickListener { autoFind() }
        scanBtn.setOnClickListener { startQrScan() }
        filesBtn.setOnClickListener { openBrowser() }
        folderBtn.setOnClickListener { openBrowser() }
        albumBtn.setOnClickListener { ensureAlbumPermissionThenImport() }
        remoteBtn.setOnClickListener { startActivity(Intent(this, RemoteFilesActivity::class.java)) }
        recvPickBtn.setOnClickListener { pickReceiveFolder() }
        recvResetBtn.setOnClickListener { resetReceiveFolder() }
        recvPickSettingsBtn.setOnClickListener { pickReceiveFolder() }
        recvResetSettingsBtn.setOnClickListener { resetReceiveFolder() }
        removeTrustBtn.setOnClickListener { removeTrust() }
        rePairBtn.setOnClickListener { rePair() }

        updatePermissionUi()
        updateRecvDirUi()
        // The history and the PC list are the expensive part of the screen: draw the frame first, fill them after it.
        contentScroll.post {
            renderHistory()
            renderPcList()
        }
        linkHandler.post(linkTicker)
        val hasToken = (prefs.getString("server", "") ?: "").isNotEmpty() && (prefs.getString("token", "") ?: "").isNotEmpty()
        setTrustedUi(hasToken)
        if (hasToken) {
            trustedName.text = "信任设备：${prefs.getString("pc_name", "电脑")}"
            checkTrusted()
            if (!startedOnce) ReceiveService.start(applicationContext)
        } else if (!startedOnce) {
            autoFind()
        }
        startedOnce = true
        handleShareIntent(intent)

        // 重建（切外观/深浅色）后回到原来的页面，而不是默认第一个标签
        val restoreSettings = state?.getBoolean(STATE_UI_SETTINGS, false) ?: false
        val restoreTab = state?.getInt(STATE_UI_TAB, 0) ?: 0
        if (restoreSettings) {
            selectTab(restoreTab)
            openSettings()
        } else if (restoreTab != 0) selectTab(restoreTab)
        val restoreScroll = state?.getInt(STATE_UI_SCROLL, 0) ?: 0
        if (restoreScroll > 0) contentScroll.post { contentScroll.scrollTo(0, restoreScroll) }
    }

    /** Set once the screen has started its services/discovery, so a theme rebuild does not start them again. */
    private var startedOnce = false

    /**
     * Repaints the whole screen in the new palette without recreating the activity: the old views go, `buildUi`
     * builds them again, and the page and scroll position come back. One frame instead of a full activity restart.
     */
    /**
     * Switches the light/dark palette without rebuilding the window: the screen in place is rebuilt, but it is covered
     * by a picture of itself until the new one has laid out and scrolled back, so nothing empty or jumping is ever on
     * screen. (Before, `recreate()` and then an in-place rebuild both showed a blank frame and a jump from the top
     * back to the scrolled position, which is the flicker reported for the theme switch.)
     */
    private fun rebuildForTheme() {
        val wasSettings = settingsOpen
        val tab = currentTab
        val scroll = if (::contentScroll.isInitialized) contentScroll.scrollY else 0
        val cover = themeCover()
        buildUi(null)
        if (wasSettings) {
            selectTab(tab)
            openSettings()
        } else {
            selectTab(tab)
        }
        // in the same pass as the layout, so the list never draws itself back at the top
        contentScroll.scrollTo(0, scroll)
        contentScroll.post {
            contentScroll.scrollTo(0, scroll)
            cover?.post { dropThemeCover(cover) }
        }
    }

    /** A still of the screen as it is, laid over everything while the palette changes. */
    private fun themeCover(): ImageView? {
        val root = window.decorView as? android.view.ViewGroup ?: return null
        if (root.width <= 0 || root.height <= 0) return null
        val still = try {
            android.graphics.Bitmap.createBitmap(root.width, root.height, android.graphics.Bitmap.Config.ARGB_8888).also {
                root.draw(android.graphics.Canvas(it))
            }
        } catch (_: Throwable) {
            return null
        }
        return ImageView(this).apply {
            setImageBitmap(still)
            scaleType = ImageView.ScaleType.FIT_XY
            isClickable = false
            isFocusable = false
            layoutParams = android.view.ViewGroup.LayoutParams(
                android.view.ViewGroup.LayoutParams.MATCH_PARENT,
                android.view.ViewGroup.LayoutParams.MATCH_PARENT,
            )
            tag = "theme-cover"
            root.addView(this)
        }
    }

    private fun dropThemeCover(cover: ImageView?) {
        val parent = cover?.parent as? android.view.ViewGroup ?: return
        parent.removeView(cover)
    }

    /**
     * Following the phone's own dark mode: the app stays in one activity (uiMode is in the manifest's configChanges), so
     * nothing repainted the screen and the system's own widgets switched palette on their own — the half-changed frame
     * that reads as a jump. Re-apply the palette and rebuild through the same covered path as the in-app switch.
     */
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        if (Theme.mode(this) == Theme.MODE_SYSTEM) {
            Theme.apply(this)
            rebuildForTheme()
        }
    }

    private fun openSettings() {
        settingsOpen = true
        tabsRow.visibility = View.GONE
        transferPage?.visibility = View.GONE
        boardPage?.visibility = View.GONE
        devicePage?.visibility = View.GONE
        settingsPage.visibility = View.VISIBLE
        gearBtn.text = "返回"
        contentScroll.scrollTo(0, 0)
    }

    private fun closeSettings() {
        settingsOpen = false
        selectTab(currentTab)
    }

    /**
     * Theme changes rebuild the activity (`recreate()`); without this the rebuilt screen would fall back to the first
     * tab, which looked like "改外观就把我弹回主界面". Save which page and how far it was scrolled.
     */
    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean(STATE_UI_SETTINGS, settingsOpen)
        outState.putInt(STATE_UI_TAB, currentTab)
        if (::contentScroll.isInitialized) outState.putInt(STATE_UI_SCROLL, contentScroll.scrollY)
    }


    /** The settings page is one level above the tabs: back (button, system gesture or swipe) returns to the tab. */
    override fun onBackStep(): Boolean {
        if (!settingsOpen) return false
        settingsOpen = false
        selectTab(currentTab)
        return true
    }

    private fun selectTab(index: Int) {
        currentTab = index
        settingsOpen = false
        gearBtn.text = "设置"
        tabsRow.visibility = View.VISIBLE
        transferPage?.visibility = if (index == 0) View.VISIBLE else View.GONE
        boardPage?.visibility = if (index == 1) View.VISIBLE else View.GONE
        devicePage?.visibility = if (index == 2) View.VISIBLE else View.GONE
        settingsPage.visibility = View.GONE
        tabButtons.forEachIndexed { i, pair ->
            val on = i == index
            pair.first.setTextColor(if (on) Theme.accent else Theme.textSecondary)
            pair.first.setTypeface(if (on) Typeface.DEFAULT_BOLD else Typeface.DEFAULT)
            pair.second.visibility = if (on) View.VISIBLE else View.INVISIBLE
        }
        contentScroll.scrollTo(0, 0)
    }

    private fun setLinkState(state: Int) {
        if (linkState == state) return
        linkState = state
        if (state == STATE_ACTIVE || state == STATE_CONNECTING) linkPulse = true
        applyIndicator()
    }

    private fun applyIndicator() {
        if (!::indicatorDot.isInitialized) return
        val color = when (linkState) {
            STATE_CONNECTED -> LINK_GREEN
            STATE_ACTIVE, STATE_CONNECTING -> LINK_ORANGE
            else -> LINK_RED
        }
        indicatorDot.background = rounded(color, 99)
        indicatorDot.alpha = if (linkState == STATE_ACTIVE || linkState == STATE_CONNECTING) (if (linkPulse) 1f else 0.25f) else 1f
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleShareIntent(intent)
    }

    /** Files shared from another app (gallery, Files, browser…) are queued for the paired PC. */
    private fun handleShareIntent(intent: Intent?) {
        val action = intent?.action ?: return
        if (action != Intent.ACTION_SEND && action != Intent.ACTION_SEND_MULTIPLE) return
        val uris = mutableListOf<Uri>()
        @Suppress("DEPRECATION")
        if (action == Intent.ACTION_SEND_MULTIPLE) {
            intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)?.let { uris.addAll(it) }
        } else {
            (intent.getParcelableExtra(Intent.EXTRA_STREAM) as? Uri)?.let { uris.add(it) }
        }
        if (uris.isEmpty()) {
            intent.clipData?.let { clip -> for (i in 0 until clip.itemCount) clip.getItemAt(i).uri?.let { uris.add(it) } }
        }
        if (uris.isEmpty()) return
        Thread {
            val before = UploadQueue.load(applicationContext).map { it.uri + "\n" + it.name }.toHashSet()
            var added = 0
            for (u in uris) {
                keep(u)
                UploadQueue.add(applicationContext, u)
                val after = UploadQueue.load(applicationContext).map { it.uri + "\n" + it.name }.toHashSet()
                if (after.size > before.size) added++
            }
            val totalQueued = UploadQueue.load(applicationContext).size
            runOnUiThread {
                appendLog("从其他 App 分享：已加入 $added 个文件到传输队列")
                val hasToken = (prefs.getString("token", "") ?: "").isNotEmpty()
                status.text = when {
                    added == 0 && totalQueued > 0 -> "这些文件早就在传输队列里了"
                    !hasToken -> "已加入 $added 个文件；请先完成和电脑的配对，配对后会自动开始发送"
                    else -> "已加入 $added 个文件，正在发送到电脑…"
                }
                if (hasToken && totalQueued > 0) UploadService.start(applicationContext)
                renderHistory()
            }
        }.start()
    }

    override fun onResume() {
        super.onResume()
        updatePermissionUi()
        if (trusted) ReceiveService.start(applicationContext)
        renderHistory()
        boardHandler.removeCallbacks(boardTicker)
        if (trusted) boardHandler.post(boardTicker)
    }

    override fun onPause() {
        boardHandler.removeCallbacks(boardTicker)
        boardHandler.removeCallbacks(boardSendDebounce)
        super.onPause()
    }

    // ---------------------------------------------------------------- whiteboard

    private fun parseBoardHistory(j: JSONObject): ArrayList<Pair<Long, String>> {
        val out = ArrayList<Pair<Long, String>>()
        val hist = j.optJSONArray("history")
        if (hist != null) {
            for (i in hist.length() - 1 downTo 0) {
                val o = hist.optJSONObject(i) ?: continue
                out.add(Pair(o.optLong("version", 0), o.optString("text", "")))
            }
        }
        return out
    }

    private fun historyKey(list: List<Pair<Long, String>>): String =
        list.joinToString("|") { "${it.first}:${it.second.hashCode()}" }

    private fun refreshBoard() {
        val b = base(); val token = prefs.getString("token", "") ?: ""
        if (b.isEmpty() || token.isEmpty()) return
        Thread {
            try {
                val r = LanHttp.request("$b/api/board", "GET", token, null, null)
                if (r.code != 200) return@Thread
                val j = JSONObject(r.body)
                val version = j.optLong("version", 0)
                val text = j.optString("text", "")
                val by = j.optString("updated_by", "")
                val parsedHist = parseBoardHistory(j)
                val hkey = historyKey(parsedHist)
                runOnUiThread {
                    if (hkey != boardHistoryKey) {
                        boardHistoryKey = hkey
                        boardHistory = parsedHist
                    }
                    if (version > boardVersion) {
                        if (boardDirty) {
                            boardStatus.text = "电脑端已更新为版本 $version，你的草稿尚未同步；点「更新白板」可覆盖电脑端内容"
                        } else {
                            boardVersion = version
                            if (boardEdit.text.toString() != text) {
                                boardApplyingRemote = true
                                boardEdit.setText(text)
                                boardEdit.setSelection(boardEdit.text.length)
                                boardApplyingRemote = false
                            }
                            val who = if (by.isEmpty()) "已同步" else "${by}刚刚更新"
                            boardStatus.text = "$who · 版本 $version"
                        }
                    }
                }
            } catch (_: Exception) {
            }
        }.start()
    }

    private fun showBoardHistoryDialog() {
        if (boardHistory.isEmpty()) {
            Toast.makeText(this, "还没有历史版本：每次更新白板都会自动保留上一版内容", Toast.LENGTH_SHORT).show()
            return
        }
        val entries = ArrayList(boardHistory)
        val box = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(8), dp(16), dp(8))
        }
        val smallButton = { label: String, primary: Boolean ->
            styledButton(label, primary).apply {
                textSize = 12f
                setPadding(dp(8), dp(6), dp(8), dp(6))
                minWidth = 0
                minimumWidth = 0
            }
        }
        val dialog = AlertDialog.Builder(this).setTitle("历史版本").setView(ScrollView(this).apply { addView(box) }).setNegativeButton("关闭", null).create()
        for ((v, t) in entries) {
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(0, dp(5), 0, dp(5))
            }
            val label = TextView(this).apply {
                text = "v$v · " + t.replace("\n", " ").take(50)
                textSize = 13f
                setTextColor(Theme.chipText)
                maxLines = 2
            }
            row.addView(label, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(6) })
            val copyBtn = smallButton("复制", false)
            copyBtn.setOnClickListener {
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                cm.setPrimaryClip(ClipData.newPlainText("Files 白板历史", t))
                Toast.makeText(this, "已复制历史版本 v$v 的内容", Toast.LENGTH_SHORT).show()
            }
            row.addView(copyBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { rightMargin = dp(4) })
            val delBtn = smallButton("删除", false)
            delBtn.setOnClickListener { deleteBoardHistory(v, dialog) }
            row.addView(delBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { rightMargin = dp(4) })
            val restoreBtn = smallButton("恢复", true)
            restoreBtn.setOnClickListener {
                boardApplyingRemote = true
                boardEdit.setText(t)
                boardEdit.setSelection(boardEdit.text.length)
                boardApplyingRemote = false
                boardDirty = true
                boardStatus.text = "正在恢复历史版本…"
                sendBoardEdit()
                dialog.dismiss()
            }
            row.addView(restoreBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT))
            box.addView(row)
        }
        val clearAllBtn = styledButton("清空全部历史", false)
        clearAllBtn.setOnClickListener { clearBoardHistory(dialog) }
        box.addView(clearAllBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(10) })
        dialog.show()
    }

    private fun clearBoardHistory(dialog: AlertDialog) {
        val b = base(); val token = prefs.getString("token", "") ?: ""
        if (b.isEmpty() || token.isEmpty()) return
        Thread {
            try {
                val r = LanHttp.request("$b/api/board/history/clear", "POST", token, null, ByteArray(0))
                runOnUiThread {
                    if (r.code == 200) {
                        val parsed = parseBoardHistory(JSONObject(r.body))
                        boardHistory = parsed
                        boardHistoryKey = historyKey(parsed)
                        boardStatus.text = "已清空全部历史版本"
                        Toast.makeText(this, "已清空全部历史版本", Toast.LENGTH_SHORT).show()
                        dialog.dismiss()
                    } else if (r.code == 401) {
                        boardStatus.text = "电脑已取消信任，请重新配对"
                    } else {
                        Toast.makeText(this, "清空失败（HTTP ${r.code}）", Toast.LENGTH_SHORT).show()
                    }
                }
            } catch (e: Exception) {
                runOnUiThread { Toast.makeText(this, "清空失败：${e.message ?: "网络错误"}", Toast.LENGTH_SHORT).show() }
            }
        }.start()
    }

    private fun deleteBoardHistory(version: Long, dialog: AlertDialog) {
        val b = base(); val token = prefs.getString("token", "") ?: ""
        if (b.isEmpty() || token.isEmpty()) return
        Thread {
            try {
                val body = JSONObject().put("version", version).toString().toByteArray(StandardCharsets.UTF_8)
                val r = LanHttp.request("$b/api/board/history/delete", "POST", token, "application/json", body)
                runOnUiThread {
                    if (r.code == 200) {
                        val j = JSONObject(r.body)
                        val parsed = parseBoardHistory(j)
                        boardHistory = parsed
                        boardHistoryKey = historyKey(parsed)
                        boardStatus.text = "已删除历史版本 v$version"
                        Toast.makeText(this, "已删除历史版本 v$version", Toast.LENGTH_SHORT).show()
                        dialog.dismiss()
                    } else if (r.code == 401) {
                        boardStatus.text = "电脑已取消信任，请重新配对"
                    } else {
                        Toast.makeText(this, "删除失败（HTTP ${r.code}）", Toast.LENGTH_SHORT).show()
                    }
                }
            } catch (e: Exception) {
                runOnUiThread { Toast.makeText(this, "删除失败：${e.message ?: "网络错误"}", Toast.LENGTH_SHORT).show() }
            }
        }.start()
    }

    private fun sendBoardEdit() {
        val b = base(); val token = prefs.getString("token", "") ?: ""
        if (b.isEmpty() || token.isEmpty()) return
        val text = boardEdit.text.toString()
        boardStatus.text = "正在同步到电脑…"
        Thread {
            try {
                val body = JSONObject().put("text", text).put("version", boardVersion).put("pinned", boardPinned).toString().toByteArray(StandardCharsets.UTF_8)
                val r = LanHttp.request("$b/api/board", "PUT", token, "application/json", body)
                runOnUiThread {
                    if (r.code == 200) {
                        val j = JSONObject(r.body)
                        boardVersion = j.optLong("version", boardVersion)
                        boardDirty = false
                        val parsed = parseBoardHistory(j)
                        boardHistory = parsed
                        boardHistoryKey = historyKey(parsed)
                        boardStatus.text = "已同步到电脑 · 版本 $boardVersion"
                    } else if (r.code == 409) {
                        boardStatus.text = "白板已在电脑端更新，你的输入仍保留；再点一次「更新白板」会用你的内容覆盖电脑端"
                        try {
                            boardVersion = JSONObject(r.body).optLong("version", boardVersion)
                        } catch (_: Exception) {
                        }
                    } else if (r.code == 401) {
                        boardStatus.text = "电脑已取消信任，请重新配对"
                    } else {
                        boardStatus.text = "同步失败（HTTP ${r.code}）"
                    }
                }
            } catch (e: Exception) {
                runOnUiThread { boardStatus.text = "暂时连不到电脑，稍后会自动重试" }
            }
        }.start()
    }

    private fun fmtDuration(ms: Long): String {
        val s = (ms / 1000.0)
        return if (s < 60) String.format(Locale.getDefault(), "%.1f 秒", s) else String.format(Locale.getDefault(), "%d 分 %.0f 秒", (ms / 60000), ((ms % 60000) / 1000.0))
    }

    private fun dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()

    private fun rounded(color: Int, radiusDp: Int): GradientDrawable = GradientDrawable().apply {
        shape = GradientDrawable.RECTANGLE
        cornerRadius = dp(radiusDp).toFloat()
        setColor(color)
    }

    private fun card(): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        background = rounded(Theme.card, 10)
        setPadding(dp(14), dp(14), dp(14), dp(14))
        elevation = dp(1).toFloat()
    }

    private fun cardTitle(text: String): TextView = TextView(this).apply {
        this.text = text
        textSize = 15f
        setTextColor(Theme.textPrimary)
        setTypeface(Typeface.DEFAULT_BOLD)
    }

    private fun styledButton(text: String, primary: Boolean): Button = Button(this).apply {
        this.text = text
        isAllCaps = false
        textSize = 14f
        stateListAnimator = null
        background = rounded(if (primary) Theme.accent else Theme.chip, 6)
        setTextColor(if (primary) Theme.onAccent else Theme.chipText)
        setPadding(dp(12), dp(10), dp(12), dp(10))
        minHeight = 0
        minimumHeight = 0
    }

    // ---------------------------------------------------------------- receive folder

    private fun pickReceiveFolder() {
        if (!hasAllFiles()) {
            status.text = "需要「所有文件访问权限」才能选择任意接收文件夹，请先授权。"
            Toast.makeText(this, "请先授权所有文件访问权限", Toast.LENGTH_SHORT).show()
            openAllFilesSettings()
            return
        }
        val downloadsDir = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS).let { d ->
            if (d.exists() || d.mkdirs()) d else File(Environment.getExternalStorageDirectory(), "Download")
        }
        val storageRoot = Environment.getExternalStorageDirectory()
        var current = File(prefs.getString("recv_dir", "") ?: "").takeIf { it.isDirectory }
            ?: downloadsDir.takeIf { it.isDirectory }
            ?: storageRoot
        val dialog = AlertDialog.Builder(this).setTitle("选择默认接收文件夹").setNegativeButton("取消", null).create()
        val box = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(18), dp(8), dp(18), dp(8))
        }
        val pathView = TextView(this).apply {
            textSize = 12f
            setTextColor(Theme.chipText)
            setPadding(0, dp(4), 0, dp(8))
        }
        val buttons = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val upBtn = styledButton("上一级", false)
        val chooseBtn = styledButton("选择当前文件夹", true)
        buttons.addView(upBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(6) })
        buttons.addView(chooseBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        box.addView(pathView)
        box.addView(buttons, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(6) })
        // Keep the phone's Download folder and storage root one tap away in this window.
        val quickRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val downloadBtn = styledButton("📥 下载", false)
        val storageBtn = styledButton("📂 内部存储", false)
        quickRow.addView(downloadBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(6) })
        quickRow.addView(storageBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        box.addView(quickRow, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(8) })
        val list = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val scroll = ScrollView(this).apply { addView(list) }
        box.addView(scroll, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(340)))
        fun render() {
            pathView.text = current.absolutePath
            val parent = current.parentFile
            upBtn.isEnabled = parent != null
            upBtn.alpha = if (parent != null) 1f else 0.4f
            upBtn.setOnClickListener { parent?.let { current = it; render() } }
            list.removeAllViews()
            val dirs = try {
                current.listFiles()?.filter { it.isDirectory && !it.isHidden }?.sortedBy { it.name.lowercase() } ?: emptyList()
            } catch (_: Exception) { emptyList() }
            if (dirs.isEmpty()) {
                list.addView(TextView(this@MainActivity).apply {
                    text = "（没有子文件夹）"
                    textSize = 12f
                    setTextColor(Theme.textMuted)
                    setPadding(dp(4), dp(10), dp(4), dp(10))
                })
            }
            for (d in dirs) {
                list.addView(TextView(this@MainActivity).apply {
                    text = "📁  ${d.name}"
                    textSize = 14f
                    setTextColor(Theme.chipText)
                    setPadding(dp(4), dp(11), dp(4), dp(11))
                    setOnClickListener { current = d; render() }
                })
            }
        }
        downloadBtn.setOnClickListener {
            if (!downloadsDir.exists()) downloadsDir.mkdirs()
            current = downloadsDir
            render()
        }
        storageBtn.setOnClickListener {
            current = storageRoot
            render()
        }
        chooseBtn.setOnClickListener {
            val target = current
            val probe = try {
                val f = File(target, ".filesphone-write-test-${System.currentTimeMillis()}")
                val ok = (target.exists() || target.mkdirs()) && f.createNewFile()
                try { f.delete() } catch (_: Exception) {}
                ok
            } catch (_: Exception) { false }
            if (!probe) {
                Toast.makeText(this, "这个文件夹不可写，请换一个文件夹", Toast.LENGTH_SHORT).show()
                return@setOnClickListener
            }
            prefs.edit().putString("recv_dir", target.absolutePath).apply()
            updateRecvDirUi()
            dialog.dismiss()
            status.text = "默认接收文件夹已改为：${target.absolutePath}"
            Toast.makeText(this, "已设为默认接收文件夹", Toast.LENGTH_SHORT).show()
        }
        render()
        dialog.setView(box)
        dialog.show()
    }

    private fun resetReceiveFolder() {
        prefs.edit().remove("recv_dir").apply()
        updateRecvDirUi()
        status.text = "已恢复默认接收文件夹：下载/Files闪传"
        Toast.makeText(this, "已恢复默认接收文件夹", Toast.LENGTH_SHORT).show()
    }

    private fun updateRecvDirUi() {
        val custom = (prefs.getString("recv_dir", "") ?: "").trim()
        val text = if (custom.isNotEmpty() && File(custom).isDirectory) {
            recvResetBtn.visibility = View.VISIBLE
            "保存到：$custom（自定义文件夹）"
        } else if (custom.isNotEmpty()) {
            recvResetBtn.visibility = View.VISIBLE
            "原接收文件夹已不存在：$custom\n请点「更改文件夹」重新选择，或点「恢复默认」。"
        } else {
            recvResetBtn.visibility = View.GONE
            "保存到：下载/Files闪传（默认；未授权所有文件访问权限时使用应用专属目录）"
        }
        if (::recvDirLabel.isInitialized) recvDirLabel.text = text
        if (::recvDirSettingsLabel.isInitialized) recvDirSettingsLabel.text = text
    }

    // ---------------------------------------------------------------- permissions

    private fun hasAllFiles(): Boolean {
        return if (Build.VERSION.SDK_INT >= 30) Environment.isExternalStorageManager()
        else checkSelfPermission(Manifest.permission.READ_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED
    }

    private fun updatePermissionUi() {
        val ok = hasAllFiles()
        if (ok) {
            permissionStatus.text = "已授权所有文件访问权限。可以浏览手机存储、批量选择文件和发送整个文件夹。如不再使用，可在下方进入系统设置关闭。"
            permissionBtn.text = "关闭所有文件访问权限"
            permissionBtn.visibility = View.VISIBLE
        } else {
            permissionStatus.text = "未授权「所有文件访问权限」：内置文件浏览器无法读取手机存储，发送任意文件/文件夹会失败。请先点下方按钮授权。"
            permissionBtn.text = "授权所有文件访问"
            permissionBtn.visibility = View.VISIBLE
        }
    }

    private fun openAllFilesSettings() {
        if (Build.VERSION.SDK_INT >= 30) {
            try {
                val i = Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:$packageName"))
                startActivity(i)
                return
            } catch (_: Exception) {
            }
            try {
                startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
                return
            } catch (_: Exception) {
            }
            try {
                startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:$packageName")))
                return
            } catch (_: Exception) {
            }
            Toast.makeText(this, "无法打开权限设置页，请在系统设置 → 应用 → Files 闪传 → 权限里允许所有文件访问", Toast.LENGTH_LONG).show()
        } else if (hasAllFiles()) {
            try {
                startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:$packageName")))
            } catch (_: Exception) {
                Toast.makeText(this, "请在系统设置 → 应用 → Files 闪传 → 权限里关闭存储权限", Toast.LENGTH_LONG).show()
            }
        } else {
            requestPermissions(arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE), REQ_PERMISSIONS)
        }
    }

    private fun ensureAlbumPermissionThenImport() {
        val need = if (Build.VERSION.SDK_INT >= 33) arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO)
        else arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
        val missing = need.filter { checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }
        if (missing.isEmpty()) {
            importAlbum()
        } else {
            pendingAlbum = true
            requestPermissions(missing.toTypedArray(), REQ_PERMISSIONS + 1)
        }
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        updatePermissionUi()
        if (requestCode == REQ_PERMISSIONS + 1 && pendingAlbum) {
            pendingAlbum = false
            if (grantResults.isNotEmpty() && grantResults.all { it == PackageManager.PERMISSION_GRANTED }) importAlbum()
            else { status.text = "未授权相册权限，无法读取照片和视频"; Toast.makeText(this, "需要相册权限才能导入照片/视频", Toast.LENGTH_SHORT).show() }
        }
        if (requestCode == REQ_SCAN_PERMISSION && pendingQr) {
            pendingQr = false
            if (grantResults.isNotEmpty() && grantResults[0] == PackageManager.PERMISSION_GRANTED) launchQrScanner()
            else { status.text = "未授权相机权限，可以用「自动查找电脑」或手动填写地址"; Toast.makeText(this, "需要相机权限才能扫码", Toast.LENGTH_SHORT).show() }
        }
    }

    // ---------------------------------------------------------------- broadcast / lifecycle

    override fun onStart() {
        super.onStart()
        val f = IntentFilter().apply {
            addAction(UploadService.ACTION_STATE)
            addAction(UploadService.ACTION_PROGRESS)
            addAction(ReceiveService.ACTION_STATE)
        }
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(receiver, f, Context.RECEIVER_NOT_EXPORTED) else registerReceiver(receiver, f)
    }

    override fun onStop() {
        super.onStop()
        try {
            unregisterReceiver(receiver)
        } catch (_: Exception) {
        }
    }

    override fun onDestroy() {
        linkHandler.removeCallbacks(linkTicker)
        super.onDestroy()
    }

    private fun appendLog(s: String) {
        runOnUiThread {
            // Progress updates arrive for every chunk of the same file: keep one live line per file instead of a wall of
            // repeated "正在传 xxx 43%" rows, and drop that line once the file is saved or fails.
            if (s.startsWith("正在传 ")) {
                val name = s.removePrefix("正在传 ").substringBefore("：")
                logs.removeAll { it.startsWith("正在传 $name：") || it.startsWith("正在接收 $name：") }
            } else if (s.startsWith("正在接收 ")) {
                val name = s.removePrefix("正在接收 ").substringBefore("：")
                logs.removeAll { it.startsWith("正在接收 $name：") || it.startsWith("正在传 $name：") }
            }
            val finishedName = when {
                s.startsWith("已保存：") -> s.removePrefix("已保存：").substringBefore(" · ")
                s.startsWith("已收到：") -> s.removePrefix("已收到：")
                s.contains(" 发送失败") -> s.substringBefore(" 发送失败")
                s.contains("：电脑已取消信任") -> s.substringBefore("：")
                else -> null
            }
            if (finishedName != null && finishedName.isNotEmpty()) {
                logs.removeAll { it.startsWith("正在传 $finishedName：") || it.startsWith("正在接收 $finishedName：") }
            }
            logs.addFirst(s)
            while (logs.size > 6) logs.removeLast()
            logView.text = logs.joinToString("\n")
            renderHistory()
        }
    }

    private fun setTrustedUi(on: Boolean) {
        trusted = on
        boardHandler.removeCallbacks(boardTicker)
        if (on) boardHandler.post(boardTicker)
        if (!on) setLinkState(STATE_DISCONNECTED)
        status.text = if (on) "已信任此电脑，下次打开 App 自动连接；地址和配对码已记住，无需重复输入。" else "首次使用：点「自动查找电脑」或「扫码连接」；配对一次后自动开启接收入口。"
        codeEdit.visibility = if (on) View.GONE else View.VISIBLE
        pairBtn.visibility = if (on) View.GONE else View.VISIBLE
        trustedBox.visibility = if (on) View.VISIBLE else View.GONE
        serverEdit.isEnabled = !on
        filesBtn.isEnabled = on; folderBtn.isEnabled = on; albumBtn.isEnabled = on
        val a = if (on) 1f else 0.45f
        filesBtn.alpha = a; folderBtn.alpha = a; albumBtn.alpha = a
    }

    private fun base(): String {
        var b = serverEdit.text.toString().trim()
        if (b.isNotEmpty() && !b.startsWith("http://") && !b.startsWith("https://")) b = "http://$b"
        return b.trimEnd('/')
    }

    private fun checkTrusted(retryWithDiscovery: Boolean = true) {
        val base = base(); val token = prefs.getString("token", "") ?: ""
        if (base.isEmpty() || token.isEmpty()) { setTrustedUi(false); return }
        setLinkState(STATE_CONNECTING)
        Thread {
            try {
                val r = LanHttp.request("$base/api/me", "GET", token, null, null)
                val code = r.code
                val text = r.body
                runOnUiThread {
                    if (code == 200) {
                        val j = JSONObject(text)
                        val pcName = j.optString("name", "电脑")
                        prefs.edit().putString("server", base + "/").putString("pc_name", pcName).apply()
                        setTrustedUi(true)
                        setLinkState(STATE_CONNECTED)
                        trustedName.text = "信任设备：$pcName"
                        status.text = "已连接 $pcName（信任设备：${j.optString("device", Build.MODEL)}）"
                        ReceiveService.start(applicationContext)
                    } else if (code == 401) {
                        prefs.edit().remove("token").apply()
                        ReceiveService.stop(applicationContext)
                        setTrustedUi(false)
                        setLinkState(STATE_DISCONNECTED)
                        status.text = "需要重新配对：电脑已移除这台手机的信任。"
                        autoFind()
                    } else {
                        setLinkState(STATE_DISCONNECTED)
                        status.text = "连接不到电脑（HTTP $code），请确认同一 Wi‑Fi 且电脑已开启闪传"
                        ReceiveService.start(applicationContext)
                    }
                }
            } catch (e: Exception) {
                var retried = false
                if (retryWithDiscovery) {
                    runOnUiThread { status.text = "已保存的地址连接不上，正在局域网里查找电脑…" }
                    val found = Discovery.find(applicationContext)
                    if (found != null && !found.server.trimEnd('/').equals(base, ignoreCase = true)) {
                        retried = true
                        runOnUiThread {
                            serverEdit.setText(found.server)
                            prefs.edit().putString("server", found.server).apply()
                            status.text = "已找到电脑「${found.name}」，正在重新连接…"
                            checkTrusted(false)
                        }
                    }
                }
                if (!retried) {
                    runOnUiThread {
                        setLinkState(STATE_DISCONNECTED)
                        status.text = "暂时连接不到电脑：${e.message ?: "请确认同一 Wi‑Fi 且电脑已开启闪传"}；可点「自动查找电脑」重新搜索"
                        if (trusted) ReceiveService.start(applicationContext)
                    }
                }
            }
        }.start()
    }

    /** Broadcasts on the current Wi-Fi and fills the PC address from the first responder. */
    private fun autoFind() {
        if (discovering) return
        discovering = true
        setLinkState(STATE_CONNECTING)
        status.text = "正在同一个 Wi‑Fi 里查找电脑…"
        Thread {
            val found = try { Discovery.find(applicationContext) } finally { discovering = false }
            runOnUiThread {
                if (found == null) {
                    setLinkState(STATE_DISCONNECTED)
                    status.text = if (trusted) status.text.toString() else "没有找到电脑。请确认手机和电脑连同一个 Wi‑Fi（或手机热点）、电脑已开启闪传；也可以点「扫码连接」。"
                } else {
                    serverEdit.setText(found.server)
                    prefs.edit().putString("server", found.server).apply()
                    if ((prefs.getString("token", "") ?: "").isNotEmpty() || trusted) {
                        status.text = "已找到电脑「${found.name}」，正在连接…"
                        checkTrusted(false)
                    } else {
                        setLinkState(STATE_DISCONNECTED)
                        status.text = "已找到电脑「${found.name}」：${found.server}。请输入电脑上显示的 6 位配对码，或直接点「扫码连接」。"
                    }
                }
            }
        }.start()
    }

    private fun startQrScan() {
        if (checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
            launchQrScanner()
        } else {
            pendingQr = true
            requestPermissions(arrayOf(Manifest.permission.CAMERA), REQ_SCAN_PERMISSION)
        }
    }

    private fun launchQrScanner() {
        try {
            startActivityForResult(Intent(this, QrScanActivity::class.java), REQ_QR_SCAN)
        } catch (e: Exception) {
            status.text = "无法打开扫码：${e.message ?: "相机不可用"}，请改用「自动查找电脑」"
        }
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
        set(value) {
            prefs.edit().putString("device_id", value).apply()
        }

    private fun pair() {
        if (NetGuard.blocked(this)) {
            Toast.makeText(this, NetGuard.MESSAGE, Toast.LENGTH_LONG).show()
            return
        }
        val base = base(); val code = codeEdit.text.toString().trim()
        if (base.isEmpty() || code.isEmpty()) { status.text = "请填写地址和配对码"; return }
        setLinkState(STATE_CONNECTING)
        status.text = "正在配对…"
        Thread {
            try {
                val body = JSONObject().put("code", code).put("name", DeviceInfo.name(applicationContext)).put("device_id", deviceId).toString().toByteArray(StandardCharsets.UTF_8)
                val resp = LanHttp.request("$base/api/pair", "POST", null, "application/json", body)
                val rc = resp.code
                val text = resp.body
                runOnUiThread {
                    if (rc == 200) {
                        val j = JSONObject(text)
                        prefs.edit().putString("server", base + "/").putString("token", j.getString("token")).putString("device_name", j.optString("name", Build.MODEL)).putString("device_id", j.optString("device_id", deviceId)).putString("pc_name", "电脑").apply()
                        rememberPc(base + "/", j.getString("token"), j.optString("device_id", deviceId), j.optString("name", "电脑"))
                        renderPcList()
                        setTrustedUi(true)
                        trustedName.text = "信任设备：电脑"
                        status.text = "配对成功，已加入信任设备；以后不用再扫码或输入配对码。正在开启手机接收入口…"
                        codeEdit.setText("")
                        checkTrusted()
                        ReceiveService.start(applicationContext)
                        if (UploadQueue.load(applicationContext).isNotEmpty()) UploadService.start(applicationContext)
                    } else {
                        setLinkState(STATE_DISCONNECTED)
                        status.text = when (rc) {
                            403 -> "配对码不对或已过期，请核对电脑上显示的 6 位数字（过期会自动换新码）"
                            429 -> "配对码输错次数过多，已锁定 1 分钟；请 1 分钟后再试"
                            else -> "配对失败（$rc）"
                        }
                    }
                }
            } catch (e: Exception) {
                runOnUiThread { setLinkState(STATE_DISCONNECTED); status.text = "配对失败：${e.message ?: "网络错误"}" }
            }
        }.start()
    }

    private fun removeTrust() {
        prefs.edit().remove("token").remove("pc_name").apply()
        ReceiveService.stop(applicationContext)
        UploadService.start(applicationContext) // let it notice the missing token and stop cleanly
        setTrustedUi(false)
        setLinkState(STATE_DISCONNECTED)
        status.text = "已移除这台电脑的信任。需要重新输入配对码才能再次连接。"
        renderHistory()
    }

    private fun rePair() {
        prefs.edit().remove("token").apply()
        ReceiveService.stop(applicationContext)
        setTrustedUi(false)
        setLinkState(STATE_DISCONNECTED)
        status.text = "输入电脑上显示的地址（如未变可保留）和新的 6 位配对码，重新配对。"
        codeEdit.requestFocus()
    }

    // ---------------------------------------------------------------- send pickers

    private fun openBrowser() {
        if (!hasAllFiles()) {
            status.text = "请先授权「所有文件访问权限」，然后用内置文件浏览器选择文件或文件夹。"
            openAllFilesSettings()
            return
        }
        try {
            startActivityForResult(Intent(this, FileBrowserActivity::class.java), REQ_BROWSER)
        } catch (e: Exception) {
            status.text = "打不开内置文件浏览器：${e.message}"
        }
    }

    private fun pickFolderSaf() {
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
        }
        try {
            startActivityForResult(i, REQ_PICK_FOLDER)
        } catch (e: Exception) {
            status.text = "这台手机的系统文件夹选择器不可用，请改用内置文件浏览器。"
            appendLog("系统文件夹选择器不可用：${e.message ?: "无法启动"}")
        }
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (resultCode != RESULT_OK || data == null) return
        when (requestCode) {
            REQ_QR_SCAN -> {
                val raw = data.getStringExtra(QrScanActivity.EXTRA_TEXT) ?: return
                val uri = try { Uri.parse(raw) } catch (_: Exception) { null } ?: return
                val host = uri.host
                if (host.isNullOrBlank() || (uri.scheme != "http" && uri.scheme != "https")) {
                    status.text = "二维码内容不是 Files 闪传地址，请扫电脑「闪传」页上的二维码"
                    return
                }
                val srv = "http://$host" + (if (uri.port > 0) ":${uri.port}" else "") + "/"
                serverEdit.setText(srv)
                prefs.edit().putString("server", srv).apply()
                val code = uri.getQueryParameter("code") ?: ""
                if (code.isNotBlank()) {
                    codeEdit.setText(code)
                    status.text = "已扫码识别电脑地址和配对码，正在配对…"
                    pair()
                } else {
                    status.text = "已扫码识别电脑地址：$srv。请输入电脑上显示的 6 位配对码。"
                }
            }
            REQ_BROWSER -> {
                val paths = data.getStringArrayListExtra(FileBrowserActivity.EXTRA_PATHS) ?: arrayListOf()
                val mode = data.getStringExtra(FileBrowserActivity.EXTRA_MODE) ?: FileBrowserActivity.MODE_FILES
                if (paths.isEmpty()) return
                status.text = if (mode == FileBrowserActivity.MODE_FOLDER) "正在读取文件夹…" else "正在加入文件…"
                Thread {
                    var count = 0
                    var folderTotal = 0
                    var folderSkipped = 0
                    try {
                        if (mode == FileBrowserActivity.MODE_FOLDER) {
                            val root = File(paths[0])
                            if (root.isDirectory) {
                                val rootName = root.name.ifEmpty { "文件夹" }
                                val (files, unreadable) = collectFolderFiles(root, rootName)
                                count = UploadQueue.addFiles(applicationContext, files)
                                folderTotal = files.size
                                folderSkipped = unreadable
                            }
                        } else {
                            for (path in paths) {
                                val f = File(path)
                                if (f.isFile) {
                                    UploadQueue.addFile(applicationContext, f, "")
                                    count++
                                }
                            }
                        }
                    } catch (e: Exception) {
                        appendLog("读取所选内容失败：${e.message}")
                    }
                    val n = count
                    val total = folderTotal
                    val skipped = folderSkipped
                    runOnUiThread {
                        status.text = if (mode == FileBrowserActivity.MODE_FOLDER) {
                            "文件夹共 $total 个文件，已加入队列 $n 个" + (if (skipped > 0) "（$skipped 个目录无法读取）" else "")
                        } else "已加入 $n 个文件到传输队列"
                        appendLog(if (mode == FileBrowserActivity.MODE_FOLDER) {
                            "已扫描文件夹的 $total 个文件，加入队列 $n 个（已跳过重复项）" + (if (skipped > 0) "，$skipped 个目录无法读取" else "")
                        } else "已加入 $n 个文件")
                        if (n > 0) UploadService.start(applicationContext)
                        renderHistory()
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
                        renderHistory()
                    }
                }.start()
            }
        }
    }

    /**
     * Lists every file under [root] (iteratively, no file-count/depth cutoff so large folders are not truncated).
     * [rel] is the relative directory kept on the PC (starts with the chosen folder's name).
     */
    private fun collectFolderFiles(root: File, rootName: String): Pair<List<Pair<File, String>>, Int> {
        val out = ArrayList<Pair<File, String>>()
        val stack = java.util.ArrayDeque<Pair<File, String>>()
        stack.addLast(root to rootName)
        var unreadable = 0
        while (stack.isNotEmpty()) {
            val (dir, rel) = stack.removeLast()
            val children = try { dir.listFiles() } catch (_: Exception) { null }
            if (children == null) {
                unreadable++
                continue
            }
            for (f in children) {
                when {
                    f.isDirectory -> {
                        val next = if (rel.isEmpty()) f.name else "$rel/${f.name}"
                        stack.addLast(f to next)
                    }
                    f.isFile -> out.add(f to rel)
                }
            }
        }
        return Pair(out, unreadable)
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
                cr.query(col, arrayOf(MediaStore.Files.FileColumns._ID, MediaStore.Files.FileColumns.DATE_MODIFIED), sel, args, "${MediaStore.Files.FileColumns.DATE_MODIFIED} DESC")?.use { c ->
                    while (c.moveToNext() && count < 2000) {
                        val uri = ContentUris.withAppendedId(col, c.getLong(0))
                        val mtime = c.getLong(1) * 1000
                        val item = UploadQueue.describe(cr, uri)
                        if (item != null) {
                            val items = UploadQueue.load(applicationContext)
                            if (items.none { it.uri == item.uri && it.name == item.name }) {
                                UploadQueue.add(applicationContext, uri, "", mtime)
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
                renderHistory()
            }
        }.start()
    }

    // ---------------------------------------------------------------- trusted computers

    private fun pcs(): org.json.JSONArray {
        return try {
            org.json.JSONArray(prefs.getString("pcs", "[]") ?: "[]")
        } catch (_: Exception) {
            org.json.JSONArray()
        }
    }

    private fun savePcs(arr: org.json.JSONArray) {
        prefs.edit().putString("pcs", arr.toString()).commit()
    }

    private fun rememberPc(server: String, token: String, deviceId: String, name: String) {
        val arr = pcs()
        val out = org.json.JSONArray()
        var replaced = false
        for (i in 0 until arr.length()) {
            val o = arr.optJSONObject(i) ?: continue
            if (o.optString("server").trimEnd('/').equals(server.trimEnd('/'), ignoreCase = true)) {
                out.put(JSONObject().put("server", server).put("token", token).put("device_id", deviceId).put("name", name))
                replaced = true
            } else out.put(o)
        }
        if (!replaced) out.put(JSONObject().put("server", server).put("token", token).put("device_id", deviceId).put("name", name))
        savePcs(out)
    }

    private fun renderPcList() {
        if (!::pcListBox.isInitialized) return
        pcListBox.removeAllViews()
        val arr = pcs()
        if (arr.length() == 0) {
            pcListBox.addView(TextView(this).apply {
                text = "还没有配对的电脑。配对一次后会自动记录在这里。"
                textSize = 12f
                setTextColor(Theme.textMuted)
                setPadding(0, dp(4), 0, dp(4))
            })
            return
        }
        val current = (prefs.getString("server", "") ?: "").trimEnd('/')
        for (i in 0 until arr.length()) {
            val o = arr.optJSONObject(i) ?: continue
            val server = o.optString("server")
            val name = o.optString("name", "电脑")
            val isCurrent = server.trimEnd('/').equals(current, ignoreCase = true)
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                background = rounded(if (isCurrent) Theme.selectedChip else Theme.cardAlt, 6)
                setPadding(dp(10), dp(8), dp(10), dp(8))
            }
            row.addView(TextView(this).apply {
                text = name + if (isCurrent) "（当前）" else ""
                textSize = 13f
                setTextColor(Theme.textPrimary)
                setTypeface(Typeface.DEFAULT_BOLD)
            })
            row.addView(TextView(this).apply {
                text = server
                textSize = 11f
                setTextColor(Theme.textSecondary)
                setPadding(0, dp(2), 0, dp(6))
            })
            val actions = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            val use = styledButton(if (isCurrent) "已连接" else "切换", !isCurrent)
            use.textSize = 11f
            use.isEnabled = !isCurrent
            use.alpha = if (isCurrent) 0.6f else 1f
            use.setOnClickListener { switchToPc(o) }
            val forget = styledButton("移除", false)
            forget.textSize = 11f
            forget.setOnClickListener {
                AlertDialog.Builder(this).setTitle("移除这台电脑").setMessage("只会删掉手机里保存的信任信息，电脑端可在信任设备里撤销这台手机。")
                    .setNegativeButton("取消", null).setPositiveButton("移除") { _, _ -> forgetPc(server) }.show()
            }
            actions.addView(use, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { rightMargin = dp(6) })
            actions.addView(forget, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            row.addView(actions)
            pcListBox.addView(row, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                topMargin = dp(3); bottomMargin = dp(3)
            })
        }
    }

    private fun switchToPc(o: JSONObject) {
        val server = o.optString("server")
        val token = o.optString("token")
        if (server.isEmpty() || token.isEmpty()) {
            Toast.makeText(this, "这条记录缺少凭据，请重新配对", Toast.LENGTH_SHORT).show()
            return
        }
        prefs.edit()
            .putString("server", server)
            .putString("token", token)
            .putString("device_id", o.optString("device_id", deviceId))
            .putString("pc_name", o.optString("name", "电脑"))
            .apply()
        serverEdit.setText(server.trimEnd('/'))
        setTrustedUi(true)
        trustedName.text = "信任设备：${o.optString("name", "电脑")}"
        status.text = "已切换到「${o.optString("name", "电脑")}」，正在校验连接…"
        renderPcList()
        checkTrusted()
        ReceiveService.start(applicationContext)
    }

    private fun forgetPc(server: String) {
        val arr = pcs()
        val out = org.json.JSONArray()
        for (i in 0 until arr.length()) {
            val o = arr.optJSONObject(i) ?: continue
            if (!o.optString("server").trimEnd('/').equals(server.trimEnd('/'), ignoreCase = true)) out.put(o)
        }
        savePcs(out)
        val current = (prefs.getString("server", "") ?: "").trimEnd('/')
        if (server.trimEnd('/').equals(current, ignoreCase = true)) {
            prefs.edit().remove("server").remove("token").apply()
            setTrustedUi(false)
            ReceiveService.stop(applicationContext)
        }
        renderPcList()
    }

    // ---------------------------------------------------------------- send queue UI

    /** Queue card: overall pause, current file progress, and one row per waiting file. */
    private fun renderQueue(queue: List<QueueItem>) {
        if (!::queueBox.isInitialized) return
        val paused = UploadQueue.isPaused(this)
        val remaining = queue.sumOf { (it.size - it.offset).coerceAtLeast(0) }
        queueBaseSummary = if (queue.isEmpty()) {
            "队列是空的。选文件或文件夹发送后，会在这里显示每个文件的进度。"
        } else {
            val pausedCount = queue.count { it.paused }
            "共 ${queue.size} 项 · 待传 ${sizeText(remaining)}" + (if (pausedCount > 0) " · ${pausedCount} 项已单独暂停" else "") + (if (paused) " · 队列已暂停" else "")
        }
        queueSummary.text = queueBaseSummary
        queueToggleBtn.text = if (paused) "继续队列" else "暂停队列"
        queueToggleBtn.isEnabled = queue.isNotEmpty()
        queueToggleBtn.alpha = if (queue.isEmpty()) 0.5f else 1f
        updateQueueProgress()
        queueBox.removeAllViews()
        for ((index, item) in queue.withIndex()) {
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                background = rounded(Theme.cardAlt, 6)
                setPadding(dp(10), dp(8), dp(10), dp(8))
            }
            val top = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
            top.addView(TextView(this).apply {
                text = "${index + 1}. ${item.name}"
                textSize = 13f
                setTextColor(if (item.paused) Theme.textMuted else Theme.textPrimary)
                maxLines = 1
                ellipsize = android.text.TextUtils.TruncateAt.MIDDLE
            }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
            val transfering = liveName == item.name && liveSize > 0 && !item.paused
            val state = when {
                item.paused -> "已暂停"
                transfering -> "${liveOffset * 100 / maxOf(1L, liveSize)}%"
                item.offset > 0 -> "已传 ${item.offset * 100 / maxOf(1L, item.size)}%"
                else -> "等待"
            }
            top.addView(TextView(this).apply {
                text = state
                textSize = 11f
                setTextColor(if (item.paused) Theme.warn else Theme.textSecondary)
            })
            row.addView(top)
            row.addView(TextView(this).apply {
                text = sizeText(item.size) + (if (item.rel.isNotEmpty()) " · 保存到 ${item.rel}" else "")
                textSize = 11f
                setTextColor(Theme.textSecondary)
                setPadding(0, dp(2), 0, 0)
                maxLines = 1
                ellipsize = android.text.TextUtils.TruncateAt.MIDDLE
            })
            val actions = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; setPadding(0, dp(6), 0, 0) }
            fun action(label: String, enabled: Boolean = true, onClick: () -> Unit): Button {
                val b = styledButton(label, false)
                b.textSize = 11f
                b.isAllCaps = false
                b.setPadding(dp(6), dp(5), dp(6), dp(5))
                b.minHeight = 0
                b.minimumHeight = 0
                b.isEnabled = enabled
                b.alpha = if (enabled) 1f else 0.4f
                b.setOnClickListener { onClick() }
                return b
            }
            val weight = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            if (transfering) {
                actions.addView(action("停止") {
                    UploadService.requestCancel(item.uri)
                    status.text = "已请求停止 ${item.name}，已传部分会保留"
                    renderHistory()
                }, LinearLayout.LayoutParams(weight).apply { rightMargin = dp(4) })
            }
            actions.addView(action(if (item.paused) "继续" else "暂停") {
                UploadQueue.setItemPaused(applicationContext, item, !item.paused)
                if (item.paused && !UploadQueue.isPaused(applicationContext)) UploadService.start(applicationContext)
                renderHistory()
            }, LinearLayout.LayoutParams(weight).apply { rightMargin = dp(4) })
            actions.addView(action("上移", index > 0) {
                UploadQueue.move(applicationContext, item, -1)
                renderHistory()
            }, LinearLayout.LayoutParams(weight).apply { rightMargin = dp(4) })
            actions.addView(action("下移", index < queue.size - 1) {
                UploadQueue.move(applicationContext, item, 1)
                renderHistory()
            }, LinearLayout.LayoutParams(weight).apply { rightMargin = dp(4) })
            actions.addView(action("删除") {
                UploadQueue.remove(applicationContext, item)
                renderHistory()
            }, weight)
            row.addView(actions)
            queueBox.addView(row, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                topMargin = dp(3); bottomMargin = dp(3)
            })
        }
    }

    private fun updateQueueProgress() {
        if (!::queueProgress.isInitialized) return
        val active = liveName.isNotEmpty() && liveSize > 0 && liveOffset in 0..liveSize
        queueProgress.visibility = if (active) View.VISIBLE else View.GONE
        if (!active) return
        queueProgress.progress = (liveOffset * 100 / maxOf(1L, liveSize)).toInt()
        val speed = if (liveSpeed > 0) " · ${sizeText(liveSpeed)}/s" else ""
        if (::queueSummary.isInitialized) {
            queueSummary.text = "$queueBaseSummary\n正在传 ${liveName} · ${liveOffset * 100 / maxOf(1L, liveSize)}%$speed"
        }
    }

    // ---------------------------------------------------------------- history UI

    private fun refreshHistoryFilter() {
        for ((i, b) in historyFilterBtns.withIndex()) {
            val on = i == historyFilter
            b.background = rounded(if (on) Theme.accent else Theme.chip, 8)
            b.setTextColor(if (on) Theme.onAccent else Theme.chipText)
        }
    }

    /** The received file deleted last, as (file in the trash, where it came from). */
    private var lastDeleted: Pair<File, File>? = null

    private fun confirmDeleteReceived(path: File) {
        val what = if (path.isDirectory) "「${path.name}」和它里面的全部内容" else "「${path.name}」"
        AlertDialog.Builder(this)
            .setTitle("删除接收的文件")
            .setMessage("将从手机删除$what，删掉后 8 秒内可以在列表上方撤销。")
            .setPositiveButton("删除") { _, _ -> trashReceived(path) }
            .setNegativeButton("取消", null)
            .show()
    }

    private fun trashReceived(path: File) {
        val trash = File(cacheDir, "trash").apply { mkdirs() }
        val moved = File(trash, "${System.currentTimeMillis()}-${path.name}")
        if (!path.renameTo(moved)) {
            Toast.makeText(this, "删除失败：${path.name} 可能正被其他应用占用", Toast.LENGTH_SHORT).show()
            return
        }
        lastDeleted = moved to path
        renderHistory()
        Toast.makeText(this, "已删除，8 秒内可撤销", Toast.LENGTH_SHORT).show()
        Handler(Looper.getMainLooper()).postDelayed({
            val pair = lastDeleted
            if (pair != null && pair.first == moved) {
                if (moved.isDirectory) moved.deleteRecursively() else moved.delete()
                lastDeleted = null
                renderHistory()
            }
        }, 8_000)
    }

    private fun undoDelete() {
        val pair = lastDeleted ?: return
        val (moved, original) = pair
        if (moved.renameTo(original)) {
            lastDeleted = null
            Toast.makeText(this, "已恢复到原处", Toast.LENGTH_SHORT).show()
        } else {
            Toast.makeText(this, "恢复失败：原位置已不可写", Toast.LENGTH_SHORT).show()
        }
        renderHistory()
    }

    private fun renderHistory() {
        runOnUiThread {
            if (!::queueLabel.isInitialized) return@runOnUiThread
            val queue = UploadQueue.load(applicationContext)
            val history = TransferHistory.load(applicationContext)
            queueLabel.text = if (queue.isEmpty()) "待发送：0 项" else "待发送：${queue.size} 项（锁屏也会继续传）"
            renderQueue(queue)
            val filtered = when (historyFilter) {
                1 -> history.filter { it.direction != "receive" }
                2 -> history.filter { it.direction == "receive" }
                3 -> history.filter { !it.ok }
                else -> history
            }
            val sent = history.filter { it.direction != "receive" && it.ok }
            val received = history.count { it.direction == "receive" && it.ok }
            if (::recvCountLabel.isInitialized) recvCountLabel.text = "本次已接收 $received 个文件"
            if (::statSent.isInitialized) {
                statSent.text = "${sent.size} 个文件"
                statSize.text = sizeText(sent.sumOf { it.size })
                val totalMs = sent.sumOf { it.elapsedMs }
                val totalBytes = sent.sumOf { it.size }
                val avg = if (totalMs > 0) (totalBytes * 1000.0 / totalMs) else 0.0
                statSpeed.text = if (avg <= 0.0) "—" else if (avg >= 1024 * 1024) String.format(Locale.US, "%.1f MB/s", avg / 1024 / 1024) else String.format(Locale.US, "%.0f KB/s", avg / 1024)
            }
            historyBox.removeAllViews()
            // A deleted received file sits in the trash for a few seconds: the strip above the list brings it back.
            lastDeleted?.let { pair ->
                historyBox.addView(LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                    background = rounded(Theme.cardAlt, 6)
                    setPadding(dp(10), dp(6), dp(10), dp(6))
                    addView(TextView(this@MainActivity).apply {
                        text = "已删除「${pair.second.name}」，还能撤销"
                        textSize = 12f
                        setTextColor(Theme.textSecondary)
                    }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                    val undo = styledButton("撤销", false)
                    undo.setOnClickListener { undoDelete() }
                    addView(undo, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT))
                }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(6) })
            }
            if (historyToggleBtn != null) historyToggleBtn?.isEnabled = history.isNotEmpty()
            if (filtered.isEmpty()) {
                historyBox.addView(TextView(this).apply {
                    text = if (history.isEmpty()) "暂无传输记录。发送到电脑或从电脑发到手机的文件会显示在这里；失败的发送可以点「重试」。" else "这个筛选下没有记录，点上面的「全部」看看。"
                    textSize = 12f
                    setTextColor(Theme.textMuted)
                    setPadding(0, dp(6), 0, dp(6))
                })
                return@runOnUiThread
            }
            val fmt = SimpleDateFormat("MM-dd HH:mm", Locale.getDefault())
            for (h in if (historyAll) filtered else filtered.take(15)) {
                val row = LinearLayout(this).apply {
                    orientation = LinearLayout.VERTICAL
                    background = rounded(Theme.cardAlt, 6)
                    setPadding(dp(10), dp(8), dp(10), dp(8))
                }
                val top = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
                val arrow = if (h.direction == "receive") "↓" else "↑"
                val dir = if (h.direction == "receive") "电脑→手机" else "手机→电脑"
                top.addView(TextView(this).apply {
                    text = "$arrow $dir"
                    textSize = 11f
                    setTextColor(if (h.ok) Theme.green else Theme.red)
                    setTypeface(Typeface.DEFAULT_BOLD)
                })
                top.addView(TextView(this).apply {
                    text = "  ${h.name}"
                    textSize = 13f
                    setTextColor(Theme.textPrimary)
                    maxLines = 1
                    ellipsize = android.text.TextUtils.TruncateAt.MIDDLE
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                top.addView(TextView(this).apply {
                    text = if (h.ok) "完成" else "失败"
                    textSize = 11f
                    setTextColor(if (h.ok) Theme.green else Theme.red)
                })
                row.addView(top)
                val perf = if (h.elapsedMs > 0) " · 耗时 ${fmtDuration(h.elapsedMs)} · 平均 ${sizeText(h.avgBps)}/s" else ""
                row.addView(TextView(this).apply {
                    text = "${fmt.format(Date(h.time))} · ${sizeText(h.size)} · ${h.detail}$perf"
                    textSize = 11f
                    setTextColor(Theme.textSecondary)
                    setPadding(0, dp(3), 0, 0)
                    setLineSpacing(dp(1).toFloat(), 1f)
                })
                if (!h.ok && h.direction == "send" && h.uri.isNotEmpty()) {
                    val retry = styledButton("重试发送", false)
                    retry.setOnClickListener { retryHistory(h) }
                    row.addView(retry, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) })
                }
                if (h.direction == "receive" && h.ok) {
                    val received = File(h.detail)
                    if (received.exists()) {
                        row.setOnLongClickListener { confirmDeleteReceived(received); true }
                    }
                }
                historyBox.addView(row, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                    topMargin = dp(4); bottomMargin = dp(4)
                })
            }
        }
    }

    private fun retryHistory(h: HistoryItem) {
        Thread {
            try {
                val items = UploadQueue.load(applicationContext)
                if (items.none { it.uri == h.uri && it.name == h.name && it.rel == h.rel }) {
                    val uri = Uri.parse(h.uri)
                    val item = UploadQueue.describe(contentResolver, uri) ?: QueueItem(h.uri, h.name, h.size, 0, rel = h.rel)
                    item.rel = h.rel
                    items.add(item)
                    UploadQueue.save(applicationContext, items)
                }
                runOnUiThread {
                    status.text = "已重新加入发送队列：${h.name}"
                    appendLog("重试发送：${h.name}")
                    UploadService.start(applicationContext)
                    renderHistory()
                }
            } catch (e: Exception) {
                runOnUiThread { status.text = "重试失败：${e.message}" }
            }
        }.start()
    }

    private fun sizeText(bytes: Long): String {
        if (bytes < 1024) return "$bytes B"
        val kb = bytes / 1024.0
        if (kb < 1024) return String.format(Locale.US, "%.1f KB", kb)
        val mb = kb / 1024.0
        if (mb < 1024) return String.format(Locale.US, "%.1f MB", mb)
        return String.format(Locale.US, "%.2f GB", mb / 1024.0)
    }
}
