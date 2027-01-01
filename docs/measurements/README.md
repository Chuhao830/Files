# Windows 11 Explorer 实测数据与验证证据

本目录保存对齐 Windows 11 Explorer 过程中产生的**全部实测结果、报告、原始 JSON 与对照截图**。
采集脚本与触发工作流在仓库的 `.github/probe/` 与 `.github/workflows/`，可随时在 Windows 实体机（GitHub Actions `windows-latest`）重跑复现。

> 数据来源为 Windows 实体机 UIA RawView 树、COM Shell.Application、Win32 P/Invoke 与截图逐像素差分；**不包含从用户截图估算的像素**。

## 目录索引

| 目录 | 内容 | 说明 |
|---|---|---|
| `explorer/` | `Explorer-实测数据汇总.txt`（约 1062 行）、三份 HTML 报告 | 第 1~5 轮 Explorer 完整实测：环境与字体基线、窗口与 Items View 几何、八种视图排列/间距/项尺寸、UseCompactMode 与窗口尺寸响应、文字位置、文件格式差异、选中/焦点/悬停/编辑等交互态、右键菜单、排序分组列宽、真实重命名框、Ctrl+滚轮 41 档缩放、滚动条与键盘导航、主题与环境限制、视觉态/chrome/拖放/重命名边界、子菜单/tooltip/搜索/多标签 |
| `settings-effect/` | `results.json`、`summary.json`、`设置项实测报告.html`、`设置项无效清单.txt`、`evidence/*.png` | 309 个设置项的实际效果测试：271 项自动逐像素实测（56 项有可见变化、215 项无差异、0 错误），38 项人工/特殊项；含桌面隐藏/系统文件三项专项 |
| `hidden-toggle/` | `实测结论.md`、`old/`、`fixed/`、`eye-old/`、`eye-new/` | 内容白板历史清理与桌面隐藏显示切换的 A/B 实测，`dht-results.json` 与 `dht-evidence/*.png` |
| `list-layout/` | `实测与修复说明.md`、`修复后-*.png`、`眼睛按钮-*.png`、`new/ui-layout-matrix/` | 列表视图「列优先」与眼睛按钮填充问题的对照证据，以及八视图布局矩阵（Explorer vs Files 的 UIA/geometry/截图） |
| `icon-settle/` | `old/icon-settle.json`、`new/icon-settle.json`、`图标切换实测结论.md`、`*/icon-settle-evidence/*.png` | 打开多文件时内置图标→Windows 图标切换的逐帧差分证据与修复前后对照 |
| `icon-freeze/` | `实测结论.md`、`icon-freeze-v1.2.83/`、`-v1.2.85/`、`-v1.2.86/`（各含 `icon-freeze.json` 与 `icon-freeze-evidence/*.png`） | 多文件首次打开 + 缩略图/预览窗格开启时 UI 线程响应性的 A/B 实体机实测（每 50 ms 一次 `SendMessageTimeout(WM_NULL)`，120 ms 超时） |
| `list-spacing/` | `实测结论.md`、`before/`、`after/`（各含 `list-spacing.json` 与 `list-spacing-evidence/*.png`） | Explorer 与 Files 的 List 视图行距、列距、图标/文字偏移与选中框 UIA 对照（同一 684 文件文件夹与窗口尺寸），v1.2.83 修复前 vs v1.2.85 修复后 |
| `eight-views/` | `八视图效果.html`、`八视图效果总览.png` 及各视图截图/布局 JSON | v1.2.70 八视图布局对齐后的实体机截图 |
| `i18n-verify/` | 中英文界面验证截图 4 张 | 设置页分类名与界面文案中英文对照 |
| `reports/` | `整改完成报告.md` | 八项待办完成汇总 |

## 关键实测结论速查

### 八种视图与紧凑模式（Explorer 实体机）
- 紧凑 `UseCompactMode=1` 行高：`[15, 18, 21, 25, 29, 34, 39]` px；舒适模式：`[20, 24, 28, 32, 36, 41, 46]` px。
- **List 视图列优先**：仅横向滚动，紧凑行距 20 px、项高 20 px，舒适行距 32 px、项高 32 px；上边距 6 px、列距 10 px，列宽按该列最长名；1024×740 视口为 2 列 / 27 行，1024×560 为 3 列 / 18 行。
- 重命名框：`RENAME_BOX_CHROME=36`、`RENAME_SINGLE_H=19`、`RENAME_WRAP_LINE=15`、`RENAME_MAX_LINES=40`。

### 设置项实际效果
- 矩阵 `.github/probe/settings-matrix.json` 共 309 字段；自动实测 271 项（56 可见变化 / 215 无差异 / 0 错误），清单见 `settings-effect/设置项无效清单.txt`。
- 桌面 `desktop.ini`（Hidden+System）在 `hidden-on` / `hidden-system-on` / `all-on` 三项专项中差异均为 7529 px，`show_system_files` 与之语义重叠，见 `hidden-toggle/实测结论.md`。

### 隐藏显示切换与眼睛按钮
- 桌面文件夹隐藏切换：修复前（v1.2.81）切换后与「启动时开启」差 46 px，修复后差 3 px；运行中切换确实生效，改动为点击当帧同步 filter 并重建可见项。
- 眼睛/扩展名按钮：去掉 `.when(..., bg(p.selection))` 选中底色，只保留 `Eye`/`EyeOff` 图标与 `aria_toggled`。

### List 间距与选中框
- `list-spacing/实测结论.md`：Explorer 实测 List 首项 (182,142,102,20)、行距 21 px、列距 10 px、选中框 `#CCE8FF` + 1 px 黑焦点框、直角；v1.2.85 修复后 Files 首项 (255,142,102,20)，垂直/行距/列距/项尺寸/选中框样式全部对齐，剩 73 px 水平偏移来自侧栏宽度 232 vs 168 px。

### 图标切换
- `icon-settle/old/icon-settle.json`：旧版首帧与稳定帧差 724692 px，2284 ms 才稳定（53 个扩展名）。
- `icon-settle/new/icon-settle.json`：修复后首帧差 16980 px（↓ 97.7%），930 ms 第二帧即稳定为 0 px；详见 `icon-settle/图标切换实测结论.md`。
- `icon-settle/v1.2.86/icon-settle.json`：改用异步 lane 后首帧差 29112 px（仍比改动前 ↓ 96%），938 ms 第二帧起稳定为 0 px。
- 初版修复（v1.2.85 前）：`crates/rf-win/src/thumbs.rs` 的 `icon_sync()` + `image_cache.rs` 的同步图标窗口（500 ms / 120 ms 预算），首帧同步解析通用类型图标。**该做法在 UI 线程等待 shell 调用，导致部分机器首次打开多文件时卡死，已在 v1.2.86 撤除**，详见 `icon-freeze/实测结论.md`。
- v1.2.86 根治：通用类型图标改由 `rf-win` 的常驻有界 `IconLane`（2 个正常优先级线程、队列上限 128）解析，结果经原有 `Response` 通道回填并重绘；UI 线程零阻塞、零短命线程，图标仍在首几帧到位。

### 首次打开卡死
- `icon-freeze/实测结论.md`：确认根因是 v1.2.85 的 `icon_sync`（UI 线程 `recv_timeout(40 ms)` + 每次新建短命线程 + 超时后线程脱离且 shell 扩展挂起）；`windows-latest` 上 62 文件/50 扩展名 + 缩略图 + 预览窗格场景各版均未卡死（240 次 UI ping 全响应，v1.2.86 max ping 7 ms），说明触发依赖本机 shell 扩展；v1.2.86 从机制上移除该阻塞，图标稳定与列表布局无回归。

## 复现方式

| 数据 | 探针脚本 | 工作流 |
|---|---|---|
| Explorer 第 1~5 轮 | `.github/probe/explorer-*.ps1` | `.github/workflows/explorer-*.yml` |
| 设置项效果 | `.github/probe/settings-effect.ps1` + `settings-matrix.json` | `.github/workflows/settings-effect.yml` |
| 桌面隐藏切换 | `.github/probe/desktop-hidden-toggle.ps1` | `.github/workflows/desktop-hidden-toggle.yml` |
| 图标切换逐帧 | `.github/probe/icon-settle.ps1` | `.github/workflows/icon-settle.yml` |
| 首次打开 UI 响应性 | `.github/probe/icon-freeze.ps1` | `.github/workflows/icon-freeze.yml` |
| List 间距与选中框 | `.github/probe/list-spacing.ps1` | `.github/workflows/list-spacing.yml` |
| 八视图截图 | `.github/probe/ui-layout-matrix` 相关脚本 | `.github/workflows/ui-shot.yml` |

Actions 上传的 Artifact 默认只保留 7~30 天，本目录即为长期备份。
