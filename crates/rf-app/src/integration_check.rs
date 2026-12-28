//! Windows integration self-check and one-click repair: default file manager, Win+E, Open/Save dialog takeover, context-menu
//! integration, start with Windows, notification-area (tray) mode and permissions. The checks run in the background; the report
//! opens as a notice and the repair repeats the checks afterwards.

use gpui_kit::*;

use crate::settings::{self, Settings};
use crate::t;

#[derive(Debug, Clone)]
pub struct Check {
    pub label: &'static str,
    pub ok: bool,
    pub detail: String,
    /// Whether the one-click repair handles this item.
    pub fixable: bool,
}

/// Settings the checks need, copied off the UI thread first.
#[derive(Clone, Copy)]
pub struct Snapshot {
    pub run_in_background: bool,
}

pub fn snapshot(cx: &App) -> Snapshot {
    Snapshot { run_in_background: cx.global::<Settings>().run_in_background }
}

pub fn check(snap: Snapshot) -> Vec<Check> {
    use rf_win::default_fm as dfm;
    use rf_win::dialog_reg as reg;
    let mut out = Vec::new();
    let dfm_on = dfm::is_enabled(dfm::CLASSES);
    let other = dfm::other_folder_handler(dfm::CLASSES);
    let dfm_ok = dfm_on && other.is_none();
    out.push(Check {
        label: t!("默认文件管理器接管"),
        ok: dfm_ok,
        detail: if dfm_ok {
            t!("文件夹和资源管理器窗口由 Files 接管").to_string()
        } else if let Some(o) = other {
            let exe = o.program.map(|p| p.display().to_string()).unwrap_or(o.command);
            format!("{}{}", t!("被其他程序抢占："), exe)
        } else {
            t!("尚未把 Files 设为默认文件管理器").to_string()
        },
        fixable: true,
    });
    let wine = dfm::win_e_enabled(dfm::CLASSES);
    out.push(Check {
        label: t!("Win+E 接管"),
        ok: wine,
        detail: if wine { t!("Win+E 会打开 Files").to_string() } else { t!("Win+E 仍会打开资源管理器").to_string() },
        fixable: true,
    });
    let dlg = reg::is_enabled(reg::CLASSES);
    let dll_there = std::env::current_exe().is_ok_and(|e| e.with_file_name(reg::DLL_NAME).exists());
    out.push(Check {
        label: t!("打开/保存对话框接管"),
        ok: dlg,
        detail: if dlg {
            t!("打开和保存对话框使用 Files 的界面").to_string()
        } else if !dll_there {
            t!("未启用（旁边缺少对话框组件）").to_string()
        } else {
            t!("尚未启用打开/保存对话框接管").to_string()
        },
        fixable: dll_there,
    });
    // Explorer's own context-menu extension is not installed by this build; Files draws its own right-click menu in-process.
    out.push(Check {
        label: t!("右键菜单扩展"),
        ok: true,
        detail: t!("内置右键菜单可用（无需注册系统扩展）").to_string(),
        fixable: false,
    });
    let run = rf_win::dialogs::starts_with_windows();
    out.push(Check {
        label: t!("开机启动"),
        ok: run,
        detail: if run { t!("已设置为登录 Windows 后启动").to_string() } else { t!("未设置开机启动").to_string() },
        fixable: true,
    });
    out.push(Check {
        label: t!("托盘图标与后台运行"),
        ok: snap.run_in_background,
        detail: if snap.run_in_background {
            t!("关闭窗口后程序留在通知区域").to_string()
        } else {
            t!("后台运行已关闭，关闭最后一个窗口即退出").to_string()
        },
        fixable: true,
    });
    let admin = crate::admin_helper::ON.load(std::sync::atomic::Ordering::Relaxed);
    out.push(Check {
        label: t!("权限状态"),
        ok: true,
        detail: if admin {
            t!("管理员辅助已启用（需要时由系统授权）").to_string()
        } else {
            t!("标准用户权限（日常使用不需要管理员）").to_string()
        },
        fixable: false,
    });
    out
}

pub fn repair_blocking(snap: Snapshot) -> Vec<String> {
    use rf_win::default_fm as dfm;
    let mut log = Vec::new();
    let exe = std::env::current_exe().map(|e| rf_win::package::launch_path(&e).display().to_string()).unwrap_or_default();
    if !dfm::is_enabled(dfm::CLASSES) || dfm::other_folder_handler(dfm::CLASSES).is_some() {
        match dfm::enable(&exe, dfm::CLASSES).and_then(|_| dfm::take_over_folders(&exe, dfm::CLASSES)) {
            Ok(()) => log.push(t!("已恢复默认文件管理器接管").to_string()),
            Err(e) => log.push(format!("{} {e:#}", t!("默认文件管理器修复失败："))),
        }
    }
    if !dfm::win_e_enabled(dfm::CLASSES) {
        match dfm::repair_win_e(&exe, dfm::CLASSES) {
            Ok(()) => log.push(t!("已恢复 Win+E 接管").to_string()),
            Err(e) => log.push(format!("{} {e:#}", t!("Win+E 修复失败："))),
        }
    }
    if !rf_win::dialog_reg::is_enabled(rf_win::dialog_reg::CLASSES) {
        match crate::dialog_registration(crate::DialogReg::Enable) {
            Ok(_) => log.push(t!("已启用打开/保存对话框接管").to_string()),
            Err(e) => log.push(format!("{} {e:#}", t!("对话框接管修复失败："))),
        }
    }
    if !rf_win::dialogs::starts_with_windows() {
        match rf_win::dialogs::set_start_with_windows(std::path::Path::new(&exe), true) {
            Ok(()) => log.push(t!("已设置开机启动").to_string()),
            Err(e) => log.push(format!("{} {e:#}", t!("开机启动设置失败："))),
        }
    }
    if !snap.run_in_background {
        log.push(t!("已打开后台运行（托盘图标）").to_string());
    }
    if log.is_empty() {
        log.push(t!("所有可修复项均已正常").to_string());
    }
    log
}

fn report(checks: &[Check], log: &[String]) -> String {
    let mut text = String::new();
    for c in checks {
        text.push_str(&format!("{} {} — {}\n", if c.ok { "✓" } else { "✗" }, c.label, c.detail));
    }
    if !log.is_empty() {
        text.push('\n');
        for l in log {
            text.push_str("• ");
            text.push_str(l);
            text.push('\n');
        }
    }
    text.trim_end().to_string()
}

/// Runs the checks in the background and shows the report in a notice.
pub fn run(window: &mut Window, cx: &mut App) {
    let snap = snapshot(cx);
    cx.spawn_in(window, async move |_, cx| {
        let checks = cx.background_spawn(async move { check(snap) }).await;
        let text = report(&checks, &[]);
        let _ = cx.update(|window, cx| crate::prompt::notice(t!("Windows 集成自检"), text, window, cx));
    })
    .detach();
}

/// Repairs what can be repaired in one go, repeats the checks and shows the report.
pub fn repair(window: &mut Window, cx: &mut App) {
    let snap = snapshot(cx);
    if !snap.run_in_background {
        settings::update(cx, |s| s.run_in_background = true);
    }
    cx.spawn_in(window, async move |_, cx| {
        let log = cx.background_spawn(async move { repair_blocking(snap) }).await;
        let checks = cx.background_spawn(async move { check(Snapshot { run_in_background: true }) }).await;
        let text = report(&checks, &log);
        let _ = cx.update(|window, cx| crate::prompt::notice(t!("Windows 集成自检与一键修复"), text, window, cx));
    })
    .detach();
}
