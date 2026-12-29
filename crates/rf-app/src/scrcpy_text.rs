//! Alt + left-drag inside the scrcpy mirror window selects text on the phone and copies it.
//!
//! Normal drags still go to scrcpy as touch gestures. Only while Alt is held over the mirror
//! window does a low-level mouse hook take the drag, convert the client rectangle to device
//! coordinates (removing the letterbox bars), replay a long-press + drag through `adb shell
//! input motionevent`, and finally send KEYCODE_COPY. scrcpy's built-in clipboard sync then
//! puts the selected phone text on the Windows clipboard. Ctrl+V inside the mirror window is
//! already handled by scrcpy itself (computer clipboard -> phone input box).
#![cfg(windows)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetClientRect, GetMessageW, GetWindowThreadProcessId, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE,
    PeekMessageW, PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_MOUSE_LL, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_QUIT, WindowFromPoint,
};

pub(crate) type AdbRun = Arc<dyn Fn(&str) -> String + Send + Sync>;

struct Selection {
    hwnd: isize,
    from: (i32, i32),
    to: (i32, i32),
    adb: AdbRun,
}

struct Inner {
    pid: u32,
    selecting: bool,
    hwnd: isize,
    from: (i32, i32),
    to: (i32, i32),
    tx: std::sync::mpsc::Sender<Selection>,
    adb: AdbRun,
}

struct HookThread {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

static INNER: Mutex<Option<Inner>> = Mutex::new(None);
static HOOK: Mutex<Option<HookThread>> = Mutex::new(None);
static ACTIVE_PID: AtomicU32 = AtomicU32::new(0);

fn alt_down() -> bool {
    let state = unsafe { GetAsyncKeyState(VK_MENU.0 as i32) };
    state < 0
}

fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

/// Decides one low-level mouse event. Returns true when the event belongs to our selection
/// gesture and must not reach scrcpy.
unsafe fn take_mouse(msg: u32, info: &MSLLHOOKSTRUCT) -> bool {
    let mut g = match INNER.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    let Some(st) = g.as_mut() else { return false };
    match msg {
        WM_LBUTTONDOWN => {
            if st.selecting || !alt_down() {
                return false;
            }
            let pt = POINT { x: info.pt.x, y: info.pt.y };
            let hwnd = unsafe { WindowFromPoint(pt) };
            if hwnd.0.is_null() || pid_of(hwnd) != st.pid {
                return false;
            }
            st.selecting = true;
            st.hwnd = hwnd.0 as isize;
            st.from = (info.pt.x, info.pt.y);
            st.to = st.from;
            true
        }
        WM_MOUSEMOVE => {
            if !st.selecting {
                return false;
            }
            st.to = (info.pt.x, info.pt.y);
            true
        }
        WM_LBUTTONUP => {
            if !st.selecting {
                return false;
            }
            st.selecting = false;
            let (from, to) = (st.from, (info.pt.x, info.pt.y));
            if (from.0 - to.0).abs() + (from.1 - to.1).abs() >= 8 {
                let _ = st.tx.send(Selection { hwnd: st.hwnd, from, to, adb: st.adb.clone() });
            }
            true
        }
        _ => false,
    }
}

unsafe extern "system" fn hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 && lp.0 != 0 {
        let msg = wp.0 as u32;
        if msg == WM_LBUTTONDOWN || msg == WM_MOUSEMOVE || msg == WM_LBUTTONUP {
            let info = unsafe { &*(lp.0 as *const MSLLHOOKSTRUCT) };
            if unsafe { take_mouse(msg, info) } {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

fn parse_size(text: &str) -> Option<(f64, f64)> {
    // `wm size` prints "Physical size: 1080x2400" and optionally "Override size: ...".
    let mut found = None;
    for token in text.split_whitespace() {
        let t = token.trim();
        if let Some((w, h)) = t.split_once('x') {
            if let (Ok(w), Ok(h)) = (w.parse::<f64>(), h.parse::<f64>()) {
                if w >= 200.0 && h >= 200.0 {
                    found = Some((w, h));
                }
            }
        }
    }
    found
}

fn run_selection(sel: Selection) {
    let size = parse_size(&(sel.adb)("shell wm size"));
    let Some((mut dw, mut dh)) = size else { return };
    let hwnd = HWND(sel.hwnd as *mut c_void);
    let mut rc = windows::Win32::Foundation::RECT::default();
    if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
        return;
    }
    let cw = (rc.right - rc.left) as f64;
    let ch = (rc.bottom - rc.top) as f64;
    if cw < 10.0 || ch < 10.0 {
        return;
    }
    let mut origin = POINT { x: 0, y: 0 };
    if !unsafe { ClientToScreen(hwnd, &mut origin) }.as_bool() {
        return;
    }
    // scrcpy keeps the phone's aspect ratio and centers the video inside the client area.
    if (cw / ch > 1.0) != (dw / dh > 1.0) {
        std::mem::swap(&mut dw, &mut dh);
    }
    let scale = (cw / dw).min(ch / dh);
    if scale <= 0.0 {
        return;
    }
    let ox = origin.x as f64 + (cw - dw * scale) / 2.0;
    let oy = origin.y as f64 + (ch - dh * scale) / 2.0;
    let map = |p: (i32, i32)| -> (i32, i32) {
        let x = ((p.0 as f64 - ox) / scale).clamp(0.0, dw - 1.0).round() as i32;
        let y = ((p.1 as f64 - oy) / scale).clamp(0.0, dh - 1.0).round() as i32;
        (x, y)
    };
    let (x1, y1) = map(sel.from);
    let (x2, y2) = map(sel.to);
    let adb = sel.adb;
    adb(&format!("shell input motionevent DOWN {x1} {y1}"));
    std::thread::sleep(Duration::from_millis(650));
    // A tiny first move starts Android's drag-selection after the long press, then follow the drag.
    let steps = 8;
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let mx = (x1 as f64 + (x2 - x1) as f64 * t).round() as i32;
        let my = (y1 as f64 + (y2 - y1) as f64 * t).round() as i32;
        adb(&format!("shell input motionevent MOVE {mx} {my}"));
        std::thread::sleep(Duration::from_millis(35));
    }
    adb(&format!("shell input motionevent UP {x2} {y2}"));
    std::thread::sleep(Duration::from_millis(220));
    // KEYCODE_COPY (278): copy the selection; scrcpy syncs the phone clipboard to Windows.
    adb("shell input keyevent 278");
}

fn worker(rx: std::sync::mpsc::Receiver<Selection>) {
    while let Ok(sel) = rx.recv() {
        run_selection(sel);
    }
}

/// Installs the selection hook for this scrcpy process. A previous hook (from an earlier
/// mirror window) is removed first.
pub(crate) fn install(pid: u32, adb: AdbRun) {
    stop_current();
    let (tx, rx) = std::sync::mpsc::channel::<Selection>();
    let _ = std::thread::Builder::new().name("rf-scrcpy-sel-worker".into()).spawn(move || worker(rx));
    *INNER.lock().unwrap_or_else(|p| p.into_inner()) = Some(Inner { pid, selecting: false, hwnd: 0, from: (0, 0), to: (0, 0), tx, adb });
    ACTIVE_PID.store(pid, Ordering::Release);
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Option<u32>>();
    let spawned = std::thread::Builder::new().name("rf-scrcpy-sel-hook".into()).spawn(move || {
        let hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(hook_proc), None, 0) };
        let Ok(hook) = hook else {
            let _ = ready_tx.send(None);
            return;
        };
        let mut probe = MSG::default();
        unsafe {
            let _ = PeekMessageW(&mut probe, None, 0, 0, PM_NOREMOVE);
        }
        let _ = ready_tx.send(Some(unsafe { GetCurrentThreadId() }));
        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        unsafe {
            let _ = UnhookWindowsHookEx(hook);
        }
    });
    match (spawned, ready_rx.recv_timeout(Duration::from_secs(2))) {
        (Ok(join), Ok(Some(thread_id))) => {
            *HOOK.lock().unwrap_or_else(|p| p.into_inner()) = Some(HookThread { thread_id, join: Some(join) });
        }
        _ => {
            *INNER.lock().unwrap_or_else(|p| p.into_inner()) = None;
            ACTIVE_PID.store(0, Ordering::Release);
        }
    }
}

fn stop_current() {
    *INNER.lock().unwrap_or_else(|p| p.into_inner()) = None;
    ACTIVE_PID.store(0, Ordering::Release);
    if let Some(mut h) = HOOK.lock().unwrap_or_else(|p| p.into_inner()).take() {
        unsafe {
            let _ = PostThreadMessageW(h.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(j) = h.join.take() {
            let _ = j.join();
        }
    }
}

/// Called when the child scrcpy process exits; only tears down the hook if it is still ours.
pub(crate) fn remove_for_pid(pid: u32) {
    if ACTIVE_PID.load(Ordering::Acquire) == pid {
        stop_current();
    }
}

/// Ctrl+V in the mirror window is scrcpy's own clipboard sync; this helper only documents the
/// default flag set: we never pass --no-clipboard-autosync, so both directions stay enabled.
pub(crate) const KEEP_CLIPBOARD_SYNC: bool = true;
