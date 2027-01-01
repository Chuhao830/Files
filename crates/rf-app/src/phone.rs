//! Phone over Wi-Fi, the Windows side: runs the local server from `crates/rf-phone` while the setting is on, only on a Wi-Fi
//! network, draws its settings section at the end of the Ferry page, and keeps the queue of files sent from the PC to a phone.
//!
//! Trusted devices: a phone that paired once gets a token kept in `data/phone/trusted.json`; later visits use the token and need no
//! code. The Android app opens its own receive server and announces its port, so the same pairing lets the PC send files to it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::*;
use rf_phone::{Board, Config, FsEntry, IncomingTransfer, PhoneServer, TrustedDevice};

use crate::settings::{self, Settings};
use crate::t;
use crate::i18n::zh;
use crate::zfmt;
use crate::theme::Palette;

#[derive(Clone, PartialEq, Eq)]
struct Started {
    name: String,
    inbox: String,
    date_folders: bool,
    flat_inbox: bool,
    shared: String,
    host: String,
    port: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SendState {
    Queued,
    Sending,
    Paused,
    Done,
    Failed,
}

impl SendState {
    pub(crate) fn label(self) -> &'static str {
        match self {
            SendState::Queued => zh("等待中"),
            SendState::Sending => zh("正在发送"),
            SendState::Paused => zh("已暂停"),
            SendState::Done => zh("已完成"),
            SendState::Failed => zh("失败"),
        }
    }
}

#[derive(Clone)]
pub(crate) struct JobControl {
    pub(crate) paused: Arc<AtomicBool>,
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) started: Arc<Mutex<Option<Instant>>>,
}

impl JobControl {
    fn new() -> Self {
        Self { paused: Arc::new(AtomicBool::new(false)), cancel: Arc::new(AtomicBool::new(false)), started: Arc::new(Mutex::new(None)) }
    }
}

#[derive(Clone)]
pub(crate) struct SendJob {
    pub(crate) id: u64,
    pub(crate) device_id: String,
    pub(crate) device_name: String,
    pub(crate) path: PathBuf,
    pub(crate) name: String,
    pub(crate) rel: String,
    pub(crate) total: u64,
    pub(crate) sent: u64,
    pub(crate) state: SendState,
    pub(crate) error: String,
    pub(crate) remote: String,
    pub(crate) created: u64,
    pub(crate) elapsed_ms: u64,
    pub(crate) avg_bps: u64,
    pub(crate) retries: u32,
    pub(crate) control: JobControl,
}

impl SendJob {
    pub(crate) fn percent(&self) -> u32 {
        if self.total == 0 {
            if self.state == SendState::Done { 100 } else { 0 }
        } else {
            ((self.sent.min(self.total) * 100) / self.total) as u32
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct RemoteClipboard {
    pub(crate) paths: Vec<String>,
    pub(crate) cut: bool,
}

#[derive(Clone, Default)]
pub(crate) struct RemoteUi {
    pub(crate) device_id: String,
    pub(crate) device_name: String,
    pub(crate) dir: String,
    pub(crate) parent: Option<String>,
    pub(crate) entries: Vec<FsEntry>,
    pub(crate) selected: Vec<String>,
    pub(crate) clipboard: Option<RemoteClipboard>,
    pub(crate) status: String,
    pub(crate) busy: bool,
    pub(crate) loaded: bool,
    /// Show dot-prefixed/hidden entries in the remote phone browser. Off by default.
    pub(crate) show_hidden: bool,
}

/// The running phone server and what it was started with.
pub struct Phone {
    server: Option<PhoneServer>,
    started: Option<Started>,
    problem: Option<String>,
    /// Last seen trusted-device signature, so the page is redrawn when a phone pairs or is revoked elsewhere.
    signature: String,
    pub(crate) jobs: Arc<Mutex<Vec<SendJob>>>,
    pub(crate) selected: Option<String>,
    pub(crate) notice: Option<String>,
    pub(crate) remote: Arc<Mutex<RemoteUi>>,
    next_job: u64,
}

impl Global for Phone {}

impl Default for Phone {
    fn default() -> Self {
        Self {
            server: None,
            started: None,
            problem: None,
            signature: String::new(),
            jobs: Arc::new(Mutex::new(Vec::new())),
            selected: None,
            notice: None,
            remote: Arc::new(Mutex::new(RemoteUi::default())),
            next_job: 1,
        }
    }
}

pub(crate) struct PhoneSnapshot {
    pub(crate) enabled: bool,
    pub(crate) problem: Option<String>,
    pub(crate) info: Option<(String, String, Vec<TrustedDevice>)>,
    pub(crate) jobs: Vec<SendJob>,
    pub(crate) incoming: Vec<IncomingTransfer>,
    pub(crate) inbox: String,
    pub(crate) inbox_custom: bool,
    pub(crate) selected: Option<String>,
    pub(crate) notice: Option<String>,
    pub(crate) board: Option<Board>,
    pub(crate) remote: RemoteUi,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub(crate) fn online(dev: &TrustedDevice) -> bool {
    dev.recv_port.is_some() && dev.host.as_deref().is_some_and(|h| !h.trim().is_empty()) && now_secs().saturating_sub(dev.last_seen) <= 25
}

pub(crate) fn snapshot(cx: &App) -> PhoneSnapshot {
    let s = cx.global::<Settings>();
    let enabled = s.phone_enabled;
    let inbox = inbox_of(s).to_string_lossy().into_owned();
    let inbox_custom = !s.phone_inbox.trim().is_empty();
    let Some(f) = cx.try_global::<Phone>() else {
        return PhoneSnapshot { enabled, problem: None, info: None, jobs: Vec::new(), incoming: Vec::new(), inbox, inbox_custom, selected: None, notice: None, board: None, remote: RemoteUi::default() };
    };
    let info = f.server.as_ref().map(|srv| (srv.url(), srv.pair_code().to_string(), srv.trusted()));
    let jobs = f.jobs.lock().map(|v| v.clone()).unwrap_or_default();
    let incoming = f.server.as_ref().map(|srv| srv.incoming()).unwrap_or_default();
    let board = f.server.as_ref().map(|srv| srv.board());
    let remote = f.remote.lock().map(|r| r.clone()).unwrap_or_default();
    PhoneSnapshot { enabled, problem: f.problem.clone(), info, jobs, incoming, inbox, inbox_custom, selected: f.selected.clone(), notice: f.notice.clone(), board, remote }
}

fn job_sig(jobs: &[SendJob]) -> String {
    jobs.iter().map(|j| format!("{}:{}:{}:{}:{}", j.id, j.state.label(), j.sent, j.total, j.error)).collect::<Vec<_>>().join("|")
}

fn incoming_sig(incoming: &[IncomingTransfer]) -> String {
    incoming.iter().map(|i| format!("{}:{}:{}:{}:{}:{}:{}", i.id, i.state.as_str(), i.received, i.speed, i.elapsed_ms, i.avg_bps, i.path)).collect::<Vec<_>>().join("|")
}

/// At start, in the main process only.
pub fn init(cx: &mut App) {
    cx.set_global(Phone::default());
    let saved_jobs = load_jobs();
    {
        let f = cx.global_mut::<Phone>();
        let max_id = saved_jobs.iter().map(|j| j.id).max().unwrap_or(0);
        f.next_job = f.next_job.max(max_id + 1);
        if let Ok(mut list) = f.jobs.lock() { *list = saved_jobs; }
    }
    // Watches trusted devices and the send queue, redrawing open windows when either changes.
    cx.spawn(async move |cx| {
        let mut last_jobs = String::new();
        let mut last_incoming = String::new();
        let mut last_board = String::new();
        loop {
            cx.background_executor().timer(Duration::from_millis(300)).await;
            let (changed, auto_text, saved_list) = cx.update(|cx| {
                let Some(f) = cx.try_global::<Phone>() else { return (false, None, None) };
                let server_sig = f.server.as_ref().map(server_signature).unwrap_or_default();
                let job_list = f.jobs.lock().map(|v| v.clone()).unwrap_or_default();
                let jobs = job_sig(&job_list);
                let incoming = f.server.as_ref().map(|s| incoming_sig(&s.incoming())).unwrap_or_default();
                let board = f.server.as_ref().map(|s| {
                    let b = s.board();
                    let history = b.history.iter().map(|h| h.version.to_string()).collect::<Vec<_>>().join(",");
                    format!("{}:{}:{}:{}:{}:{}", b.version, b.updated_ms, b.updated_by, b.text.len(), b.pinned, history)
                }).unwrap_or_default();
                let sig_changed = server_sig != f.signature;
                let job_changed = jobs != last_jobs;
                let saved_list = if job_changed { last_jobs = jobs; Some(job_list) } else { None };
                let incoming_changed = incoming != last_incoming;
                if incoming_changed {
                    last_incoming = incoming;
                }
                let board_changed = board != last_board;
                if board_changed {
                    last_board = board;
                }
                let auto_clip = false;
                let auto_text = if board_changed && auto_clip {
                    f.server.as_ref().map(|s| s.board()).filter(|b| b.version > 0 && !b.text.trim().is_empty()).map(|b| b.text)
                } else { None };
                if sig_changed {
                    cx.global_mut::<Phone>().signature = server_sig;
                }
                (sig_changed || job_changed || incoming_changed || board_changed, auto_text, saved_list)
            });
            if let Some(list) = saved_list {
                save_jobs(&list);
            }
            if let Some(text) = auto_text {
                cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(text)));
            }
            if changed {
                cx.update(|cx| cx.refresh_windows());
            }
        }
    })
    .detach();
    // Sends queued files one at a time in the background executor; the UI thread only updates the queue.
    cx.spawn(async move |cx| {
        loop {
            let picked = cx.update(|cx| claim_next_job(cx));
            match picked {
                Some((job, device)) => {
                    let jobs = cx.update(|cx| cx.global::<Phone>().jobs.clone());
                    let send_job = job.clone();
                    let control = job.control.clone();
                    let progress_jobs = jobs.clone();
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            let id = send_job.id;
                            let mut progress = |done: u64, total: u64| {
                                if let Ok(mut list) = progress_jobs.lock() {
                                    if let Some(j) = list.iter_mut().find(|j| j.id == id) {
                                        j.sent = done;
                                        j.total = total;
                                    }
                                }
                            };
                            let keep_going = || !control.paused.load(Ordering::Relaxed) && !control.cancel.load(Ordering::Relaxed);
                            rf_phone::send_file(&device, &send_job.path, &send_job.rel, &keep_going, &mut progress)
                        })
                        .await;
                    cx.update(|cx| finish_job(cx, job.id, result));
                }
                None => cx.background_executor().timer(Duration::from_millis(250)).await,
            }
        }
    })
    .detach();
    apply(cx);
}

fn claim_next_job(cx: &mut App) -> Option<(SendJob, TrustedDevice)> {
    let f = cx.try_global::<Phone>()?;
    let server = f.server.as_ref()?;
    let jobs = f.jobs.clone();
    let mut list = jobs.lock().ok()?;
    let ix = list.iter().position(|j| j.state == SendState::Queued)?;
    if list[ix].control.cancel.load(Ordering::Relaxed) {
        list[ix].state = SendState::Paused;
        return None;
    }
    let device_id = list[ix].device_id.clone();
    let Some(device) = server.device(&device_id) else {
        list[ix].state = SendState::Failed;
        list[ix].error = zh("这台手机已不在信任设备里，请重新配对").into();
        return None;
    };
    if device.recv_port.is_none() || device.host.is_none() {
        list[ix].state = SendState::Failed;
        list[ix].error = zh("手机未连接：请打开手机上的 Files 闪传 App，并保持与电脑同一 Wi‑Fi").into();
        return None;
    }
    let job = &mut list[ix];
    job.control.paused.store(false, Ordering::Relaxed);
    job.control.cancel.store(false, Ordering::Relaxed);
    job.state = SendState::Sending;
    job.sent = 0;
    job.error.clear();
    job.elapsed_ms = 0;
    job.avg_bps = 0;
    if let Ok(mut started) = job.control.started.lock() {
        *started = Some(Instant::now());
    }
    Some((job.clone(), device))
}

fn finish_job(cx: &mut App, id: u64, result: Result<rf_phone::SendOutcome, String>) {
    let Some(f) = cx.try_global::<Phone>() else { return };
    let jobs = f.jobs.clone();
    let Ok(mut list) = jobs.lock() else { return };
    let Some(job) = list.iter_mut().find(|j| j.id == id) else { return };
    if job.control.cancel.load(Ordering::Relaxed) {
        return;
    }
    match result {
        Ok(rf_phone::SendOutcome::Done { path }) => {
            job.state = SendState::Done;
            job.sent = job.total;
            job.remote = path;
            job.error.clear();
            let started = job.control.started.lock().ok().and_then(|g| *g);
            if let Some(start) = started {
                let elapsed = start.elapsed();
                job.elapsed_ms = (elapsed.as_millis() as u64).max(1);
                job.avg_bps = (job.total as f64 / elapsed.as_secs_f64().max(0.001)) as u64;
            }
        }
        Ok(rf_phone::SendOutcome::Paused) => {
            job.state = SendState::Paused;
        }
        Err(e) => {
            if job.control.paused.load(Ordering::Relaxed) {
                job.state = SendState::Paused;
            } else if job.retries < 2 {
                job.retries += 1;
                job.state = SendState::Queued;
                job.sent = 0;
                job.error = zfmt!("{e}（自动重试 {}/2）", job.retries, e);
            } else {
                job.state = SendState::Failed;
                job.error = e;
            }
        }
    }
}

impl Phone {
    /// Queue paths (files or folders) for a trusted phone. `device_id` overrides the selected/first online phone.
    pub(crate) fn queue(cx: &mut App, paths: &[PathBuf], device_id: Option<&str>) -> Result<usize, String> {
        let server_trusted = cx.try_global::<Phone>().and_then(|f| f.server.as_ref().map(|s| (s.trusted(), f.selected.clone())));
        let Some((trusted, selected)) = server_trusted else {
            return Err(zh("手机传输还没有开启：请连接 Wi‑Fi 并打开「设置 → 传输与设备 → 手机连接（Wi‑Fi）」").into());
        };
        let chosen = device_id.map(str::to_string).or(selected).and_then(|id| trusted.iter().find(|d| d.id == id && online(d)).cloned()).or_else(|| trusted.iter().find(|d| online(d)).cloned());
        let Some(device) = chosen else {
            return Err(zh("没有在线的已信任手机：请在手机上打开最新版 Files 闪传 App，并保持与电脑同一 Wi‑Fi").into());
        };
        let mut files: Vec<(PathBuf, String, u64)> = Vec::new();
        for p in paths {
            collect_files(p, "", &mut files, 0);
        }
        if files.is_empty() {
            return Err(zh("没有找到可以发送的文件").into());
        }
        let jobs = cx.global::<Phone>().jobs.clone();
        let mut list = jobs.lock().map_err(|_| zh("发送队列不可用").to_string())?;
        let mut next = cx.global::<Phone>().next_job;
        let created = now_secs();
        for (path, rel, total) in &files {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
            list.push(SendJob {
                id: next,
                device_id: device.id.clone(),
                device_name: device.name.clone(),
                path: path.clone(),
                name,
                rel: rel.clone(),
                total: *total,
                sent: 0,
                state: SendState::Queued,
                error: String::new(),
                remote: String::new(),
                created,
                elapsed_ms: 0,
                avg_bps: 0,
                retries: 0,
                control: JobControl::new(),
            });
            next += 1;
        }
        if list.len() > 300 {
            let overflow = list.len() - 300;
            let removable: Vec<usize> = list.iter().enumerate().filter(|(_, j)| matches!(j.state, SendState::Done | SendState::Failed)).take(overflow).map(|(i, _)| i).collect();
            for i in removable.into_iter().rev() {
                list.remove(i);
            }
        }
        drop(list);
        let f = cx.global_mut::<Phone>();
        f.next_job = next;
        f.selected = Some(device.id);
        f.notice = Some(zfmt!("已加入 {} 个文件，正在发送到「{}」", files.len(), device.name));
        cx.refresh_windows();
        Ok(files.len())
    }

    pub(crate) fn select_device(cx: &mut App, id: &str) {
        cx.global_mut::<Phone>().selected = Some(id.to_string());
        cx.refresh_windows();
    }

    pub(crate) fn clear_notice(cx: &mut App) {
        cx.global_mut::<Phone>().notice = None;
        cx.refresh_windows();
    }
}

pub(crate) fn select_device(cx: &mut App, id: &str) {
    Phone::select_device(cx, id);
}

pub(crate) fn clear_notice(cx: &mut App) {
    Phone::clear_notice(cx);
}

pub(crate) fn set_notice(cx: &mut App, text: impl Into<String>) {
    if cx.try_global::<Phone>().is_some() {
        cx.global_mut::<Phone>().notice = Some(text.into());
        cx.refresh_windows();
    }
}

fn collect_files(path: &Path, rel_dir: &str, out: &mut Vec<(PathBuf, String, u64)>, depth: usize) {
    if depth > 32 || out.len() >= 5000 {
        return;
    }
    let Ok(meta) = std::fs::metadata(path) else { return };
    if meta.is_file() {
        out.push((path.to_path_buf(), rel_dir.to_string(), meta.len()));
    } else if meta.is_dir() {
        let folder = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let next_rel = if rel_dir.is_empty() { folder } else if folder.is_empty() { rel_dir.to_string() } else { format!("{rel_dir}/{folder}") };
        let Ok(rd) = std::fs::read_dir(path) else { return };
        for ent in rd.flatten() {
            collect_files(&ent.path(), &next_rel, out, depth + 1);
        }
    }
}

/// Queue paths for sending from a context menu. The caller decides which phone: `device_id` or the selected/online one.
pub(crate) fn send_paths(cx: &mut App, paths: Vec<PathBuf>, device_id: Option<&str>) -> Result<usize, String> {
    Phone::queue(cx, &paths, device_id)
}

pub(crate) fn has_online(cx: &App) -> bool {
    cx.try_global::<Phone>()
        .and_then(|f| f.server.as_ref())
        .is_some_and(|s| s.trusted().iter().any(online))
}

/// The trusted phones that are online right now, as `(id, name)`, for the "Send to phone" submenu.
pub(crate) fn online_devices(cx: &App) -> Vec<(String, String)> {
    cx.try_global::<Phone>()
        .and_then(|f| f.server.as_ref())
        .map(|s| s.trusted().into_iter().filter(online).map(|d| (d.id, d.name)).collect())
        .unwrap_or_default()
}

pub(crate) fn revoke(cx: &mut App, id: &str) {
    let sig = cx.try_global::<Phone>().and_then(|f| f.server.as_ref()).map(|server| {
        server.revoke(id);
        server_signature(server)
    });
    if let Some(sig) = sig {
        cx.global_mut::<Phone>().signature = sig;
    }
    cx.refresh_windows();
}

pub(crate) fn rotate_code(cx: &mut App) {
    let sig = cx.try_global::<Phone>().and_then(|f| f.server.as_ref()).map(|server| {
        server.rotate_pair_code();
        server_signature(server)
    });
    if let Some(sig) = sig {
        cx.global_mut::<Phone>().signature = sig;
    }
    cx.refresh_windows();
}

pub(crate) fn clear_finished(cx: &mut App) {
    let Some(f) = cx.try_global::<Phone>() else { return };
    let jobs = f.jobs.clone();
    if let Ok(mut list) = jobs.lock() {
        list.retain(|j| !matches!(j.state, SendState::Done | SendState::Failed));
    }
    cx.refresh_windows();
}

pub(crate) fn clear_finished_incoming(cx: &mut App) {
    let Some(f) = cx.try_global::<Phone>() else { return };
    if let Some(srv) = f.server.as_ref() {
        srv.clear_finished_incoming();
    }
    cx.refresh_windows();
}

pub(crate) fn pause_job(cx: &mut App, id: u64) {
    let Some(f) = cx.try_global::<Phone>() else { return };
    let jobs = f.jobs.clone();
    if let Ok(mut list) = jobs.lock() {
        if let Some(j) = list.iter_mut().find(|j| j.id == id) {
            if matches!(j.state, SendState::Queued | SendState::Sending) {
                j.control.paused.store(true, Ordering::Relaxed);
                if j.state == SendState::Queued {
                    j.state = SendState::Paused;
                }
            }
        }
    }
    cx.refresh_windows();
}

pub(crate) fn resume_job(cx: &mut App, id: u64) {
    let Some(f) = cx.try_global::<Phone>() else { return };
    let jobs = f.jobs.clone();
    if let Ok(mut list) = jobs.lock() {
        if let Some(j) = list.iter_mut().find(|j| j.id == id) {
            if j.state == SendState::Paused {
                j.control.paused.store(false, Ordering::Relaxed);
                j.control.cancel.store(false, Ordering::Relaxed);
                j.state = SendState::Queued;
                j.sent = 0;
                j.error.clear();
                j.retries = 0;
            }
        }
    }
    cx.refresh_windows();
}

pub(crate) fn retry_job(cx: &mut App, id: u64) {
    resume_job(cx, id);
}

pub(crate) fn remove_job(cx: &mut App, id: u64) {
    let Some(f) = cx.try_global::<Phone>() else { return };
    let jobs = f.jobs.clone();
    if let Ok(mut list) = jobs.lock() {
        if let Some(j) = list.iter().find(|j| j.id == id) {
            j.control.cancel.store(true, Ordering::Relaxed);
            j.control.paused.store(true, Ordering::Relaxed);
        }
        list.retain(|j| j.id != id);
    }
    cx.refresh_windows();
}

/// Folders the phone may browse on this PC: the user's home folder (Desktop, Documents, Downloads live inside it).
fn shared_roots(custom: &str) -> Vec<PathBuf> {
    let custom = custom.trim();
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        if p.is_dir() {
            return vec![p];
        }
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    home.into_iter().filter(|p| p.is_dir()).collect()
}


// ---------------------------------------------------------------- shared whiteboard

/// Replaces this PC's whiteboard text; the phone sees it on its next poll (and right after its next request).
pub(crate) fn set_board(cx: &mut App, text: &str, expected: Option<u64>) -> bool {
    let mut ok = true;
    if let Some(f) = cx.try_global::<Phone>() {
        if let Some(srv) = f.server.as_ref() {
            let (written, _) = srv.set_board_versioned(text, zh("电脑"), expected, None);
            ok = written;
        }
    }
    cx.refresh_windows();
    ok
}

/// Clears every older saved version from the shared board's history.
pub(crate) fn clear_board_history(cx: &mut App) {
    if let Some(f) = cx.try_global::<Phone>() {
        if let Some(srv) = f.server.as_ref() {
            srv.clear_board_history();
        }
    }
    cx.refresh_windows();
}

/// Deletes one older saved version from the shared board's history.
pub(crate) fn delete_board_history(cx: &mut App, version: u64) {
    if let Some(f) = cx.try_global::<Phone>() {
        if let Some(srv) = f.server.as_ref() {
            srv.delete_board_history(version);
        }
    }
    cx.refresh_windows();
}

pub(crate) fn set_board_pinned(cx: &mut App, pinned: bool) {
    if let Some(f) = cx.try_global::<Phone>() {
        if let Some(srv) = f.server.as_ref() {
            srv.set_board_pinned(pinned);
        }
    }
    cx.refresh_windows();
}

/// Restores an older text from the board's history.
pub(crate) fn restore_board(cx: &mut App, version: u64) {
    let text = cx.try_global::<Phone>().and_then(|f| f.server.as_ref()).and_then(|srv| {
        srv.board().history.into_iter().find(|h| h.version == version).map(|h| h.text)
    });
    if let Some(text) = text {
        set_board(cx, &text, None);
        cx.refresh_windows();
    }
}

// ---------------------------------------------------------------- remote file browser (PC browses the phone)

fn remote_device(cx: &App) -> Option<TrustedDevice> {
    let f = cx.try_global::<Phone>()?;
    let id = f.remote.lock().ok()?.device_id.clone();
    if id.is_empty() {
        return None;
    }
    f.server.as_ref()?.device(&id)
}

pub(crate) fn remote_open(cx: &mut App, device_id: &str, device_name: &str) {
    if let Some(f) = cx.try_global::<Phone>() {
        if let Ok(mut r) = f.remote.lock() {
            *r = RemoteUi { device_id: device_id.to_string(), device_name: device_name.to_string(), status: zh("正在连接手机…").into(), ..RemoteUi::default() };
        }
    }
    remote_load(cx, "");
}

pub(crate) fn remote_close(cx: &mut App) {
    if let Some(f) = cx.try_global::<Phone>() {
        if let Ok(mut r) = f.remote.lock() {
            *r = RemoteUi::default();
        }
    }
    cx.refresh_windows();
}

pub(crate) fn remote_toggle_hidden(cx: &mut App) {
    let dir = if let Some(f) = cx.try_global::<Phone>() {
        if let Ok(mut r) = f.remote.lock() {
            r.show_hidden = !r.show_hidden;
            r.dir.clone()
        } else {
            return;
        }
    } else {
        return;
    };
    remote_load(cx, &dir);
}

pub(crate) fn remote_load(cx: &mut App, path: &str) {
    let Some(device) = remote_device(cx) else {
        if let Some(f) = cx.try_global::<Phone>() {
            if let Ok(mut r) = f.remote.lock() {
                r.status = zh("这台手机已离线或不在信任设备里").into();
                r.busy = false;
            }
        }
        cx.refresh_windows();
        return;
    };
    let Some(phone) = cx.try_global::<Phone>() else { return };
    let remote_arc = phone.remote.clone();
    let (id, show_hidden) = remote_arc.lock().ok().map(|r| (r.device_id.clone(), r.show_hidden)).unwrap_or_default();
    if let Ok(mut r) = remote_arc.lock() {
        r.busy = true;
        r.status = zh("正在读取手机文件夹…").into();
    }
    cx.refresh_windows();
    let path_for_call = path.to_string();
    let path_for_state = path.to_string();
    cx.spawn(async move |cx| {
        let result = cx.background_executor().spawn(async move { rf_phone::fs_list(&device, &path_for_call, show_hidden) }).await;
        cx.update(|cx| {
            if let Some(f) = cx.try_global::<Phone>() {
                if let Ok(mut r) = f.remote.lock() {
                    if r.device_id == id {
                        r.busy = false;
                        match result {
                            Ok(list) => {
                                r.dir = if path_for_state.is_empty() { String::new() } else { list.path.clone() };
                                r.parent = list.parent;
                                r.entries = list.entries;
                                r.selected.clear();
                                r.loaded = true;
                                r.status = if r.dir.is_empty() { zh("手机共享目录").into() } else { zfmt!("{} 项", r.entries.len()) };
                            }
                            Err(e) => {
                                r.status = zfmt!("读取失败：{e}", e);
                            }
                        }
                    }
                }
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

pub(crate) fn remote_select(cx: &mut App, path: &str) {
    if let Some(f) = cx.try_global::<Phone>() {
        if let Ok(mut r) = f.remote.lock() {
            if let Some(pos) = r.selected.iter().position(|p| p == path) {
                r.selected.remove(pos);
            } else {
                r.selected.push(path.to_string());
            }
        }
    }
    cx.refresh_windows();
}

pub(crate) fn remote_mkdir(cx: &mut App, name: &str) {
    let name = name.trim().to_string();
    if name.is_empty() {
        set_notice(cx, zh("请先在输入框里填写新文件夹名称"));
        return;
    }
    let Some(device) = remote_device(cx) else { return };
    let Some(phone) = cx.try_global::<Phone>() else { return };
    let remote_arc = phone.remote.clone();
    let (id, dir) = match remote_arc.lock() {
        Ok(mut r) => {
            r.busy = true;
            r.status = zfmt!("正在新建文件夹 {name}…", name);
            (r.device_id.clone(), r.dir.clone())
        }
        Err(_) => return,
    };
    cx.refresh_windows();
    let dir_call = dir.clone();
    cx.spawn(async move |cx| {
        let result = cx.background_executor().spawn(async move { rf_phone::fs_mkdir(&device, &dir_call, &name) }).await;
        cx.update(|cx| {
            if let Some(f) = cx.try_global::<Phone>() {
                if let Ok(mut r) = f.remote.lock() {
                    if r.device_id == id {
                        r.busy = false;
                        r.status = match result {
                            Ok(()) => zh("已新建文件夹").into(),
                            Err(e) => zfmt!("新建失败：{e}", e),
                        };
                    }
                }
            }
            remote_load(cx, &dir);
        });
    })
    .detach();
}

/// Renames the first selected remote entry to `name` (a leaf name).
pub(crate) fn remote_rename_selected(cx: &mut App, name: &str) {
    let name = name.trim().to_string();
    if name.is_empty() {
        set_notice(cx, zh("请先在输入框里填写新名称"));
        return;
    }
    let Some(device) = remote_device(cx) else { return };
    let Some(phone) = cx.try_global::<Phone>() else { return };
    let remote_arc = phone.remote.clone();
    let (id, dir, path) = match remote_arc.lock() {
        Ok(mut r) => {
            let Some(path) = r.selected.first().cloned() else {
                drop(r);
                set_notice(cx, zh("请先选中要重命名的文件或文件夹"));
                return;
            };
            r.busy = true;
            r.status = zh("正在重命名…").into();
            (r.device_id.clone(), r.dir.clone(), path)
        }
        Err(_) => return,
    };
    cx.refresh_windows();
    cx.spawn(async move |cx| {
        let result = cx.background_executor().spawn(async move { rf_phone::fs_rename(&device, &path, &name) }).await;
        cx.update(|cx| {
            if let Some(f) = cx.try_global::<Phone>() {
                if let Ok(mut r) = f.remote.lock() {
                    if r.device_id == id {
                        r.busy = false;
                        r.status = match result {
                            Ok(()) => zh("已重命名").into(),
                            Err(e) => zfmt!("重命名失败：{e}", e),
                        };
                    }
                }
            }
            remote_load(cx, &dir);
        });
    })
    .detach();
}

pub(crate) fn remote_search(cx: &mut App, query: &str) {
    let q = query.trim().to_string();
    let dir = cx.try_global::<Phone>().and_then(|f| f.remote.lock().ok().map(|r| r.dir.clone())).unwrap_or_default();
    if q.is_empty() {
        remote_load(cx, &dir);
        return;
    }
    let Some(device) = remote_device(cx) else { return };
    let Some(phone) = cx.try_global::<Phone>() else { return };
    let remote_arc = phone.remote.clone();
    let (id, show_hidden) = match remote_arc.lock() {
        Ok(mut r) => {
            r.busy = true;
            r.status = zfmt!("正在搜索“{q}”…", q);
            (r.device_id.clone(), r.show_hidden)
        }
        Err(_) => return,
    };
    cx.refresh_windows();
    let q_call = q.clone();
    cx.spawn(async move |cx| {
        let result = cx.background_executor().spawn(async move { rf_phone::fs_search(&device, &dir, &q_call, show_hidden) }).await;
        cx.update(|cx| {
            if let Some(f) = cx.try_global::<Phone>() {
                if let Ok(mut r) = f.remote.lock() {
                    if r.device_id == id {
                        r.busy = false;
                        match result {
                            Ok(list) => {
                                r.entries = list.entries;
                                r.selected.clear();
                                r.loaded = true;
                                r.status = zfmt!("搜索“{q}”：{} 项", r.entries.len(), q);
                            }
                            Err(e) => r.status = zfmt!("搜索失败：{e}", e),
                        }
                    }
                }
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

pub(crate) fn remote_copy(cx: &mut App, cut: bool) {
    if let Some(f) = cx.try_global::<Phone>() {
        if let Ok(mut r) = f.remote.lock() {
            if r.selected.is_empty() {
                r.status = zh("请先点选要复制或剪切的文件/文件夹").into();
            } else {
                let count = r.selected.len();
                r.clipboard = Some(RemoteClipboard { paths: r.selected.clone(), cut });
                r.status = zfmt!("已{} {} 项，进入目标文件夹后点「粘贴到手机当前目录」", if cut { zh("剪切") } else { zh("复制") }, count);
            }
        }
    }
    cx.refresh_windows();
}

pub(crate) fn remote_paste(cx: &mut App) {
    let Some(device) = remote_device(cx) else { return };
    let Some(phone) = cx.try_global::<Phone>() else { return };
    let remote_arc = phone.remote.clone();
    let (id, dir, clip) = {
        let Ok(r) = remote_arc.lock() else { return };
        (r.device_id.clone(), r.dir.clone(), r.clipboard.clone())
    };
    let Some(clip) = clip else {
        if let Ok(mut r) = remote_arc.lock() {
            r.status = zh("剪贴板为空：请先点选手机文件并点「复制」或「剪切」").into();
        }
        cx.refresh_windows();
        return;
    };
    if dir.is_empty() {
        if let Ok(mut r) = remote_arc.lock() {
            r.status = zh("请先进入目标文件夹再粘贴").into();
        }
        cx.refresh_windows();
        return;
    }
    if let Ok(mut r) = remote_arc.lock() {
        r.busy = true;
        r.status = zh("正在粘贴…").into();
    }
    cx.refresh_windows();
    let paths = clip.paths.clone();
    let cut = clip.cut;
    cx.spawn(async move |cx| {
        let dest = dir.clone();
        let result = cx.background_executor().spawn(async move { rf_phone::fs_transfer(&device, &paths, &dest, cut) }).await;
        cx.update(|cx| {
            if let Some(f) = cx.try_global::<Phone>() {
                if let Ok(mut r) = f.remote.lock() {
                    if r.device_id == id {
                        match result {
                            Ok(()) => {
                                r.clipboard = None;
                                r.status = zh("已粘贴完成").into();
                            }
                            Err(e) => {
                                r.status = e;
                            }
                        }
                    }
                }
            }
            remote_load(cx, &dir);
        });
    })
    .detach();
}

fn unique_local(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext = p.extension().and_then(|s| s.to_str());
    for i in 1..10_000 {
        let candidate = match ext {
            Some(ext) => format!("{stem} ({i}).{ext}"),
            None => format!("{stem} ({i})"),
        };
        let path = dir.join(candidate);
        if !path.exists() {
            return path;
        }
    }
    dir.join(format!("{stem}-{}", now_secs()))
}

pub(crate) fn remote_download(cx: &mut App) {
    let Some(device) = remote_device(cx) else { return };
    let Some(phone) = cx.try_global::<Phone>() else { return };
    let remote_arc = phone.remote.clone();
    let (targets, show_hidden): (Vec<FsEntry>, bool) = {
        let Ok(r) = remote_arc.lock() else { return };
        (r.entries.iter().filter(|e| r.selected.contains(&e.path)).cloned().collect(), r.show_hidden)
    };
    if targets.is_empty() {
        if let Ok(mut r) = remote_arc.lock() {
            r.status = zh("请先点选要下载到电脑的文件或文件夹").into();
        }
        cx.refresh_windows();
        return;
    }
    let dest_dir = inbox_of(cx.global::<Settings>());
    let id = remote_arc.lock().ok().map(|r| r.device_id.clone()).unwrap_or_default();
    if let Ok(mut r) = remote_arc.lock() {
        r.busy = true;
        r.status = zfmt!("正在下载 {} 个文件到电脑…", targets.len());
    }
    cx.refresh_windows();
    let dest_dir_for_call = dest_dir.clone();
    cx.spawn(async move |cx| {
        let (ok, total, last_err) = cx
            .background_executor()
            .spawn(async move {
                fn pull_tree(device: &TrustedDevice, remote: &str, local: &Path, show_hidden: bool, depth: usize) -> Result<usize, String> {
                    if depth > 12 {
                        return Err(zh("目录层级太深").into());
                    }
                    let list = rf_phone::fs_list(device, remote, show_hidden)?;
                    std::fs::create_dir_all(local).map_err(|e| zfmt!("无法创建目录：{e}", e))?;
                    let mut count = 0usize;
                    for e in list.entries {
                        let dest = unique_local(local, &e.name);
                        if e.is_dir {
                            count += pull_tree(device, &e.path, &dest, show_hidden, depth + 1)?;
                        } else {
                            rf_phone::get_to_file(device, &e.path, &dest)?;
                            count += 1;
                        }
                    }
                    Ok(count)
                }
                let _ = std::fs::create_dir_all(&dest_dir_for_call);
                let mut ok = 0usize;
                let mut last_err = String::new();
                for t in &targets {
                    let dest = unique_local(&dest_dir_for_call, &t.name);
                    let r = if t.is_dir {
                        pull_tree(&device, &t.path, &dest, show_hidden, 0)
                    } else {
                        rf_phone::get_to_file(&device, &t.path, &dest).map(|_| 1)
                    };
                    match r {
                        Ok(_) => ok += 1,
                        Err(e) => last_err = e,
                    }
                }
                (ok, targets.len(), last_err)
            })
            .await;
        cx.update(|cx| {
            if let Some(f) = cx.try_global::<Phone>() {
                if let Ok(mut r) = f.remote.lock() {
                    if r.device_id == id {
                        r.busy = false;
                        r.status = if ok == total {
                            zfmt!("已下载 {ok} 项到电脑：{}", dest_dir.display(), ok)
                        } else {
                            zfmt!("已下载 {ok}/{total} 项{}", if last_err.is_empty() { String::new() } else { format!("：{last_err}") }, ok, total)
                        };
                        r.selected.clear();
                    }
                }
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

pub(crate) fn remote_delete(cx: &mut App) {
    let Some(device) = remote_device(cx) else { return };
    let Some(phone) = cx.try_global::<Phone>() else { return };
    let remote_arc = phone.remote.clone();
    let (id, dir, paths) = {
        let Ok(r) = remote_arc.lock() else { return };
        (r.device_id.clone(), r.dir.clone(), r.selected.clone())
    };
    if paths.is_empty() {
        if let Ok(mut r) = remote_arc.lock() {
            r.status = zh("请先点选要删除的文件/文件夹").into();
        }
        cx.refresh_windows();
        return;
    }
    if let Ok(mut r) = remote_arc.lock() {
        r.busy = true;
        r.status = zh("正在删除…").into();
    }
    cx.refresh_windows();
    let dir_after = dir.clone();
    cx.spawn(async move |cx| {
        let result = cx.background_executor().spawn(async move { rf_phone::fs_delete(&device, &paths) }).await;
        cx.update(|cx| {
            if let Some(f) = cx.try_global::<Phone>() {
                if let Ok(mut r) = f.remote.lock() {
                    if r.device_id == id {
                        match result {
                            Ok(()) => r.status = zh("已删除").into(),
                            Err(e) => r.status = e,
                        }
                    }
                }
            }
            remote_load(cx, &dir_after);
        });
    })
    .detach();
}

pub(crate) fn remote_upload(cx: &mut App, files: Vec<PathBuf>) {
    let Some(device) = remote_device(cx) else { return };
    let Some(phone) = cx.try_global::<Phone>() else { return };
    let remote_arc = phone.remote.clone();
    let (id, dir) = {
        let Ok(r) = remote_arc.lock() else { return };
        (r.device_id.clone(), r.dir.clone())
    };
    if dir.is_empty() {
        if let Ok(mut r) = remote_arc.lock() {
            r.status = zh("请先进入目标文件夹，再上传电脑文件").into();
        }
        cx.refresh_windows();
        return;
    }
    let files: Vec<PathBuf> = files.into_iter().filter(|p| p.is_file()).collect();
    if files.is_empty() {
        return;
    }
    if let Ok(mut r) = remote_arc.lock() {
        r.busy = true;
        r.status = zfmt!("正在上传 {} 个文件到手机当前目录…", files.len());
    }
    cx.refresh_windows();
    let dir_after = dir.clone();
    cx.spawn(async move |cx| {
        let dir_call = dir_after.clone();
        let (ok, total, last_err) = cx
            .background_executor()
            .spawn(async move {
                let mut ok = 0usize;
                let mut last_err = String::new();
                for file in &files {
                    let keep = || true;
                    let mut noop = |_: u64, _: u64| {};
                    match rf_phone::send_file_into(&device, file, &dir_call, &keep, &mut noop) {
                        Ok(rf_phone::SendOutcome::Done { .. }) => ok += 1,
                        Ok(rf_phone::SendOutcome::Paused) => last_err = zh("已暂停").into(),
                        Err(e) => last_err = e,
                    }
                }
                (ok, files.len(), last_err)
            })
            .await;
        cx.update(|cx| {
            if let Some(f) = cx.try_global::<Phone>() {
                if let Ok(mut r) = f.remote.lock() {
                    if r.device_id == id {
                        r.status = if ok == total {
                            zfmt!("已上传 {ok} 个文件到手机当前目录", ok)
                        } else {
                            zfmt!("已上传 {ok}/{total} 个文件{}", if last_err.is_empty() { String::new() } else { format!("：{last_err}") }, ok, total)
                        };
                    }
                }
            }
            remote_load(cx, &dir_after);
        });
    })
    .detach();
}

pub(crate) fn remote_upload_pick(cx: &mut App) {
    let (tx, rx) = futures::channel::oneshot::channel::<Vec<PathBuf>>();
    let title = zh("选择要上传到手机当前目录的文件（可多选）").to_string();
    rf_win::sta::run(move |owner| {
        let paths = rf_win::dialogs::pick_many(owner, &title, &[(zh("所有文件"), "*.*")]);
        let _ = tx.send(paths);
    });
    cx.spawn(async move |cx| {
        let Ok(paths) = rx.await else { return };
        if paths.is_empty() {
            return;
        }
        cx.update(|cx| remote_upload(cx, paths));
    })
    .detach();
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedJob {
    id: u64,
    device_id: String,
    device_name: String,
    path: PathBuf,
    name: String,
    rel: String,
    total: u64,
    sent: u64,
    state: SendState,
    error: String,
    remote: String,
    created: u64,
    elapsed_ms: u64,
    avg_bps: u64,
    #[serde(default)]
    retries: u32,
}

fn jobs_file() -> Option<PathBuf> {
    settings::app_dir().map(|d| d.join("phone").join("jobs.json"))
}

fn save_jobs(list: &[SendJob]) {
    let Some(path) = jobs_file() else { return };
    let saved: Vec<SavedJob> = list.iter().map(|j| SavedJob {
        id: j.id, device_id: j.device_id.clone(), device_name: j.device_name.clone(), path: j.path.clone(), name: j.name.clone(), rel: j.rel.clone(),
        total: j.total, sent: j.sent, state: j.state, error: j.error.clone(), remote: j.remote.clone(), created: j.created,
        elapsed_ms: j.elapsed_ms, avg_bps: j.avg_bps, retries: j.retries,
    }).collect();
    if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
    if let Ok(text) = serde_json::to_string(&saved) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() { let _ = std::fs::rename(tmp, path); }
    }
}

fn load_jobs() -> Vec<SendJob> {
    let Some(path) = jobs_file() else { return Vec::new() };
    let list: Vec<SavedJob> = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    list.into_iter().filter(|j| j.path.exists()).map(|j| SendJob {
        id: j.id, device_id: j.device_id, device_name: j.device_name, path: j.path, name: j.name, rel: j.rel, total: j.total, sent: j.sent,
        state: match j.state { SendState::Sending => SendState::Paused, other => other }, error: j.error, remote: j.remote,
        created: j.created, elapsed_ms: j.elapsed_ms, avg_bps: j.avg_bps, retries: j.retries, control: JobControl::new(),
    }).collect()
}

fn server_signature(server: &rf_phone::PhoneServer) -> String {
    format!("{}|{}", server.pair_code(), signature(&server.trusted()))
}

fn signature(devices: &[TrustedDevice]) -> String {
    devices.iter().map(|d| format!("{}:{}:{}:{}:{}", d.id, d.name, d.last_seen, d.host.as_deref().unwrap_or(""), d.recv_port.unwrap_or(0))).collect::<Vec<_>>().join("|")
}

fn name_of(s: &Settings) -> String {
    let n = s.ferry_name.trim();
    if !n.is_empty() {
        return n.to_string();
    }
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| "Files".into())
}

pub fn inbox_of(s: &Settings) -> PathBuf {
    let custom = s.phone_inbox.trim();
    if !custom.is_empty() {
        return PathBuf::from(custom);
    }
    // This is a folder name on disk, not UI text: it must stay the same in every language, or
    // changing the UI language would move the default inbox away from the files already received.
    dirs::download_dir().or_else(|| dirs::home_dir().map(|h| h.join("Downloads"))).unwrap_or_default().join("手机传输")
}

/// Opens the receive folder in Windows Explorer so a finished transfer is one click away.
pub(crate) fn open_inbox(cx: &mut App) {
    let dir = inbox_of(cx.global::<Settings>());
    let _ = std::fs::create_dir_all(&dir);
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = cx;
    }
}

/// Opens the folder picker and saves the chosen default receive folder for phone -> PC transfers.
pub(crate) fn pick_inbox(cx: &mut App) {
    let (tx, rx) = futures::channel::oneshot::channel::<Option<PathBuf>>();
    let title = t!("选择手机文件保存到的文件夹");
    rf_win::sta::run(move |owner| {
        let _ = tx.send(rf_win::dialogs::pick(owner, title, rf_win::dialogs::Pick::Folder));
    });
    cx.spawn(async move |cx| {
        if let Ok(Some(path)) = rx.await {
            let _ = cx.update(|cx| settings::update(cx, |s| s.phone_inbox = path.to_string_lossy().into_owned()));
        }
    })
    .detach();
}

/// Opens the folder picker and saves the folder the phone is allowed to browse on this PC.
pub(crate) fn pick_shared(cx: &mut App) {
    let (tx, rx) = futures::channel::oneshot::channel::<Option<PathBuf>>();
    let title = t!("选择允许手机浏览的电脑文件夹");
    rf_win::sta::run(move |owner| {
        let _ = tx.send(rf_win::dialogs::pick(owner, title, rf_win::dialogs::Pick::Folder));
    });
    cx.spawn(async move |cx| {
        if let Ok(Some(path)) = rx.await {
            let _ = cx.update(|cx| settings::update(cx, |s| s.phone_shared_dir = path.to_string_lossy().into_owned()));
        }
    })
    .detach();
}

/// Checks the custom pairing address fields. An empty host means the automatic Wi-Fi IPv4 address and an empty port
/// means the default 53369 (or a free nearby port). Returns the normalized values or a user-facing error.
pub(crate) fn parse_address_fields(host: &str, port: &str) -> Result<(String, u16), String> {
    let host = host.trim().to_string();
    if !host.is_empty() && host.parse::<std::net::Ipv4Addr>().is_err() {
        return Err(zh("请输入有效的 IPv4 地址，例如 192.168.1.20；留空则自动使用 Wi‑Fi 地址。").to_string());
    }
    let port_text = port.trim();
    let port = if port_text.is_empty() {
        0
    } else {
        port_text.parse::<u16>().ok().filter(|p| *p > 0).ok_or_else(|| zh("端口需为 1–65535；留空使用默认端口。").to_string())?
    };
    Ok((host, port))
}

/// Follows the settings: starts, stops, or restarts when the name, folder or date-folder choice changed.
pub fn apply(cx: &mut App) {
    if cx.try_global::<Phone>().is_none() {
        return;
    }
    let s = cx.global::<Settings>();
    let custom_inbox = !s.phone_inbox.trim().is_empty();
    let want = s.phone_enabled.then(|| Started {
        name: name_of(s),
        inbox: inbox_of(s).to_string_lossy().into_owned(),
        date_folders: s.phone_date_folders && !custom_inbox,
        flat_inbox: custom_inbox,
        shared: s.phone_shared_dir.trim().to_string(),
        host: s.phone_host.trim().to_string(),
        port: s.phone_port,
    });
    if cx.global::<Phone>().started != want {
        stop(cx);
        if let Some(w) = want {
            start(w, cx);
        }
        cx.refresh_windows();
    }
}

fn bind_unavailable(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::AddrNotAvailable || e.raw_os_error() == Some(10049)
}

fn bind_in_use(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::AddrInUse || e.raw_os_error() == Some(10048)
}

fn start_error_message(custom_host: &str, port: u16, e: &std::io::Error) -> String {
    if bind_unavailable(e) {
        if !custom_host.is_empty() {
            zfmt!("自定义配对地址 {custom_host} 不是这台电脑当前可用的地址（可能换了 Wi‑Fi 或网络地址已变）。请点「编辑地址」改成本机当前地址，或点「恢复默认」使用自动 Wi‑Fi 地址。", custom_host)
        } else {
            t!("找不到本机的 Wi‑Fi 地址").to_string()
        }
    } else if bind_in_use(e) {
        zfmt!("端口 {port} 已被占用，请在「编辑地址」换一个端口或点「恢复默认」。", port)
    } else {
        zfmt!("无法启动手机传输服务（{e}）。请检查网络后点「重新检查」，或点「编辑地址」修改地址和端口。", e)
    }
}

fn start(w: Started, cx: &mut App) {
    let Some(state_dir) = settings::app_dir().map(|d| d.join("phone")) else {
        cx.global_mut::<Phone>().problem = Some(t!("找不到应用数据目录").to_string());
        return;
    };
    let custom_host = w.host.trim().to_string();
    let custom_address = !custom_host.is_empty();
    let auto_ip = rf_phone::local_ipv4().map(std::net::IpAddr::V4);
    let ip: std::net::IpAddr = if custom_address {
        match custom_host.parse::<std::net::Ipv4Addr>() {
            Ok(v4) => std::net::IpAddr::V4(v4),
            Err(_) => {
                let problem = zh("自定义配对地址不是有效的 IPv4 地址，请在「编辑地址」里修改。").to_string();
                cx.global_mut::<Phone>().problem = Some(problem);
                return;
            }
        }
    } else {
        // The phone feature is Wi-Fi only: the server never starts on Ethernet, mobile or loopback-only links.
        let link = rf_win::network::lan_link();
        if !matches!(link, Some((rf_win::network::LinkType::Wifi, _))) {
            let problem = t!("请先连接 Wi‑Fi（或手机热点），再开启手机传输；数据线 USB 传输不受影响。").to_string();
            cx.global_mut::<Phone>().problem = Some(problem);
            return;
        }
        let Some(auto) = auto_ip else {
            cx.global_mut::<Phone>().problem = Some(t!("找不到本机的 Wi‑Fi 地址").to_string());
            return;
        };
        auto
    };
    // A custom address is tried first. If that address is no longer on this machine (Wi-Fi changed, DHCP gave a new IP),
    // fall back to the current Wi-Fi address instead of leaving the feature dead with WSAEADDRNOTAVAIL (os error 10049),
    // and say so in a notice. The saved custom address is kept so it works again on that network.
    let mut addresses: Vec<std::net::IpAddr> = vec![ip];
    if custom_address {
        if let Some(auto) = auto_ip.filter(|auto| *auto != ip) {
            addresses.push(auto);
        }
    }
    // Keep the TCP port stable across restarts (the phone stores the address once). If the saved/default port is taken by
    // something else, try the nearby ports before falling back to an ephemeral one; LAN discovery still finds us either way.
    // A custom port is used exactly as chosen; when it is taken we report it instead of changing the address silently.
    let saved_port = std::fs::read_to_string(state_dir.join("port.txt")).ok().and_then(|t| t.trim().parse::<u16>().ok());
    let mut ports: Vec<u16> = Vec::new();
    if w.port != 0 {
        ports.push(w.port);
    } else {
        for p in [saved_port, Some(53369)].into_iter().flatten().chain(53370..53400) {
            if p != 0 && !ports.contains(&p) {
                ports.push(p);
            }
        }
        ports.push(0);
    }
    let mut last_problem: Option<String> = None;
    for candidate_ip in addresses {
        let mut unavailable = false;
        for &port in &ports {
            let config = Config {
                name: w.name.clone(),
                bind: std::net::SocketAddr::from((candidate_ip, port)),
                save_dir: PathBuf::from(&w.inbox),
                date_folders: w.date_folders,
                flat_inbox: w.flat_inbox,
                state_dir: state_dir.clone(),
                shared_roots: shared_roots(&w.shared),
            };
            match PhoneServer::start(config) {
                Ok(server) => {
                    let actual = server.addr().port();
                    if w.port == 0 {
                        let _ = std::fs::write(state_dir.join("port.txt"), actual.to_string());
                    }
                    let f = cx.global_mut::<Phone>();
                    f.signature = server_signature(&server);
                    f.server = Some(server);
                    f.started = Some(w);
                    f.problem = None;
                    if candidate_ip != ip {
                        f.notice = Some(zfmt!("自定义配对地址 {custom_host} 当前不可用，已自动使用本机 Wi‑Fi 地址 {candidate_ip}:{actual}；网络恢复后可在「编辑地址」改回。", custom_host, candidate_ip, actual));
                    }
                    return;
                }
                Err(e) => {
                    log::warn!("phone: cannot start on {candidate_ip}:{port}: {e}");
                    if bind_unavailable(&e) {
                        unavailable = true;
                        last_problem = Some(start_error_message(&custom_host, port, &e));
                        break;
                    }
                    if bind_in_use(&e) {
                        last_problem = Some(start_error_message(&custom_host, port, &e));
                    } else {
                        last_problem = Some(start_error_message(&custom_host, port, &e));
                    }
                }
            }
        }
        if !unavailable && custom_address && candidate_ip == ip {
            // Custom address is on this machine but its port could not be bound; no reason to retry on another address
            // for an address-specific error other than unavailability.
            break;
        }
    }
    let f = cx.global_mut::<Phone>();
    f.problem = Some(last_problem.unwrap_or_else(|| zh("无法启动手机传输服务").into()));
}

fn stop(cx: &mut App) {
    let f = cx.global_mut::<Phone>();
    f.server = None;
    f.started = None;
    f.problem = None;
    f.signature.clear();
    f.selected = None;
}

/// The phone section added at the end of Settings > Ferry.
/// The pairing QR, drawn once for both places that show it (Settings and the Ferry tab): a 4 px cell,
/// a white frame and the theme's small corner radius, so the square-corners setting reaches it too.
pub(crate) fn qr_view(url: &str, code: &str) -> AnyElement {
    let qr = rf_phone::qr_matrix(&format!("{url}?code={code}"));
    let mut grid = v_flex().gap_0();
    for row in &qr {
        let mut line = h_flex().gap_0();
        for &dark in row {
            line = line.child(div().size(px(4.)).bg(if dark { rgb(0x111111) } else { rgb(0xffffff) }));
        }
        grid = grid.child(line);
    }
    div().p_2().rounded(crate::theme::corner(px(6.))).bg(rgb(0xffffff)).child(grid).into_any_element()
}

pub(crate) fn page(p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    use crate::settings_view::{button, card, section, switch};
    let on = s.phone_enabled;
    let mut v = vec![section(p, t!("手机连接（Wi‑Fi）"))];
    v.push(card(
        p,
        L::Smartphone,
        t!("通过 Wi‑Fi 从手机传输文件"),
        Some(t!("手机和电脑连同一个 Wi‑Fi（或手机热点），用手机浏览器或 Android 伴侣 App 打开下面的地址即可传文件。传输不走移动数据、USB、蓝牙或云端；原有数据线 USB 传输继续保留。")),
        switch("phone-on", p, on, move |_, cx| settings::update(cx, |s| s.phone_enabled = !on)),
    ));
    if !on {
        return v;
    }
    let (server, problem) = cx.try_global::<Phone>().map(|f| (f.server.as_ref().map(|s| (s.url(), s.pair_code().to_string(), s.trusted())), f.problem.clone())).unwrap_or_default();
    if let Some(problem) = problem {
        v.push(card(p, L::TriangleAlert, t!("手机传输尚未启动"), Some(problem.as_str()), div().into_any_element()));
        return v;
    }
    let Some((url, code, trusted)) = server else {
        v.push(card(p, L::TriangleAlert, t!("手机传输尚未启动"), Some(t!("正在检查网络…")), div().into_any_element()));
        return v;
    };
    v.push(card(
        p,
        L::Wifi,
        t!("手机访问地址"),
        Some(t!("在手机浏览器里打开这个地址（手机需与电脑在同一 Wi‑Fi）。可在「闪传」页点「编辑地址」自定义 IP 和端口。")),
        h_flex()
            .gap_2()
            .items_center()
            .child(div().text_size(px(13.)).child(url.clone()))
            .child({
                let url = url.clone();
                button("phone-copy-url", p, t!("复制地址"), move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                })
            })
            .into_any_element(),
    ));
    v.push(card(
        p,
        L::ShieldCheck,
        t!("配对码"),
        Some(t!("第一次连接时在手机上输入这 6 位数字。配对成功后该手机会成为信任设备，之后不用再扫码或输入配对码。")),
        h_flex()
            .gap_2()
            .items_center()
            .child(div().text_size(px(22.)).child(code.clone()))
            .child({
                let code = code.clone();
                button("phone-copy-code", p, t!("复制配对码"), move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                })
            })
            .into_any_element(),
    ));
    v.push(card(
        p,
        L::QrCode,
        t!("扫码配对"),
        Some(t!("手机相机或浏览器扫描二维码，会打开配对页并自动填入配对码（手机需与电脑在同一 Wi‑Fi）。配对一次后即成为信任设备，下次直接打开地址即可，无需再扫码。")),
        qr_view(&url, &code),
    ));
    let inbox = inbox_of(s).to_string_lossy().into_owned();
    let custom = !s.phone_inbox.trim().is_empty();
    v.push(card(
        p,
        L::FolderDown,
        t!("手机文件保存位置"),
        Some(inbox.as_str()),
        h_flex()
            .gap_2()
            .children(custom.then(|| button("phone-inbox-reset", p, zh("恢复默认"), |_, cx| settings::update(cx, |s| s.phone_inbox.clear()))))
            .child(button("phone-inbox", p, zh("更改文件夹…"), |_, cx| pick_inbox(cx)))
            .into_any_element(),
    ));
    if !custom {
        let date = s.phone_date_folders;
        v.push(card(
            p,
            L::Folder,
            t!("按日期分目录"),
            Some(t!("照片和视频按年 / 月 / 日期 归档到保存位置下，方便查找。")),
            switch("phone-date", p, date, move |_, cx| settings::update(cx, |s| s.phone_date_folders = !date)),
        ));
    }
    let shared_custom = !s.phone_shared_dir.trim().is_empty();
    let shared_desc = if shared_custom {
        zfmt!("手机端「浏览电脑文件」只能看到这个文件夹：{}", s.phone_shared_dir.trim())
    } else {
        zh("默认共享电脑用户主文件夹（桌面、文档、下载都在其中）。可改为只共享某个文件夹，缩小手机可浏览的范围。").to_string()
    };
    v.push(card(
        p,
        L::Folder,
        t!("共享给手机浏览的文件夹"),
        Some(shared_desc.as_str()),
        h_flex()
            .gap_2()
            .children(shared_custom.then(|| button("phone-shared-reset", p, zh("恢复默认"), |_, cx| settings::update(cx, |s| s.phone_shared_dir.clear()))))
            .child(button("phone-shared", p, zh("更改文件夹…"), |_, cx| pick_shared(cx)))
            .into_any_element(),
    ));
    if trusted.is_empty() {
        v.push(card(p, L::Smartphone, t!("信任设备"), Some(t!("还没有信任设备。手机第一次输入配对码后会出现在这里。")), div().into_any_element()));
    } else {
        v.push(section(p, t!("信任设备")));
        for (i, dev) in trusted.iter().enumerate() {
            let id = dev.id.clone();
            let seen = if dev.last_seen > 0 { rf_core::format::datetime(dev.last_seen as i64 * 1000) } else { String::new() };
            let desc = if seen.is_empty() { t!("已信任，无需再次配对").to_string() } else { format!("{} · {}", t!("已信任，无需再次配对"), seen) };
            v.push(card(
                p,
                L::ShieldCheck,
                &dev.name,
                Some(desc.as_str()),
                button(("phone-revoke", i), p, t!("移除信任"), move |_, cx| {
                    let sig = cx.try_global::<Phone>().and_then(|f| f.server.as_ref()).map(|server| {
                        server.revoke(&id);
                        server_signature(server)
                    });
                    if let Some(sig) = sig {
                        cx.global_mut::<Phone>().signature = sig;
                    }
                    cx.refresh_windows();
                }),
            ));
        }
    }
    v
}

#[cfg(test)]
mod address_tests {
    use super::{bind_in_use, bind_unavailable, parse_address_fields, start_error_message};

    #[test]
    fn pairing_address_accepts_custom_ipv4_and_port_or_blanks() {
        assert_eq!(parse_address_fields("", "").unwrap(), (String::new(), 0));
        assert_eq!(parse_address_fields(" 192.168.1.20 ", " 54321 ").unwrap(), ("192.168.1.20".to_string(), 54321));
    }

    #[test]
    fn pairing_address_rejects_invalid_input() {
        assert!(parse_address_fields("not-an-ip", "").is_err());
        assert!(parse_address_fields("192.168.1.20", "70000").is_err());
        assert!(parse_address_fields("192.168.1.20", "0").is_err());
    }

    #[test]
    fn bind_errors_are_classified_and_explained() {
        crate::i18n::set(crate::i18n::Lang::from_code("zh-Hans"));
        let unavailable = std::io::Error::from_raw_os_error(10049);
        assert!(bind_unavailable(&unavailable));
        assert!(!bind_in_use(&unavailable));
        let msg = start_error_message("192.168.1.20", 53369, &unavailable);
        assert!(msg.contains("192.168.1.20") && msg.contains("编辑地址") && msg.contains("恢复默认"));
        let in_use = std::io::Error::from_raw_os_error(10048);
        assert!(bind_in_use(&in_use));
        let msg = start_error_message("", 53369, &in_use);
        assert!(msg.contains("53369") && msg.contains("已被占用"));
    }
}
