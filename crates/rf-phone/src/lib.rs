//! A tiny local HTTP server for the phone over Wi-Fi feature. Pure std networking and file I/O, so the crate also builds and is
//! tested on the Linux CI without Windows.
//!
//! Flow:
//! - The PC shows its Wi-Fi URL and a six-digit pairing code (Settings > Ferry > Phone over Wi-Fi).
//! - A phone browser (or the Android companion app) posts the code to `/api/pair`; it gets a bearer token.
//! - The token is remembered as a trusted device on the PC, so later visits skip the code/QR step. The PC can revoke it.
//! - Uploads are resumable chunks: start -> PUT at offset (409 returns how much arrived) -> finish. Finished files go to the
//!   chosen folder, optionally under `YYYY/MM/YYYY-MM-DD` based on the file's own last-modified time.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::{Datelike, Local, TimeZone};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

mod client;
mod fsapi;
mod qr;
mod send;
pub use client::{board_get, board_set, fs_delete, fs_list, fs_mkdir, fs_rename, fs_roots, fs_search, fs_transfer, get_to_file};
pub use qr::qr_matrix;
pub use send::{SendOutcome, send_file, send_file_into};

const MAX_BODY: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Config {
    /// Name shown on the phone page.
    pub name: String,
    /// Address to listen on (the Wi-Fi IPv4 address, or 127.0.0.1 in tests). Port 0 picks a free port.
    pub bind: SocketAddr,
    /// Where finished files are placed.
    pub save_dir: PathBuf,
    /// Put files under YYYY/MM/YYYY-MM-DD.
    pub date_folders: bool,
    /// The user chose the receive folder: save every file directly inside it, without date / sender subfolders.
    pub flat_inbox: bool,
    /// Directory for the trusted-device list.
    pub state_dir: PathBuf,
    /// Folders this device shares for remote browsing. Empty shares the user's home directory.
    pub shared_roots: Vec<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrustedDevice {
    pub id: String,
    pub name: String,
    pub token: String,
    pub last_seen: u64,
    /// Last LAN address the phone was seen from (its pairing/heartbeat connection).
    #[serde(default)]
    pub host: Option<String>,
    /// The port of the Android app's receive server, announced by the phone. `None` until the app supports receiving.
    #[serde(default)]
    pub recv_port: Option<u16>,
}

#[derive(Default, Serialize, Deserialize)]
struct TrustedFile {
    devices: Vec<TrustedDevice>,
}

struct Upload {
    name: String,
    rel: String,
    total: u64,
    mtime_ms: u64,
    temp: PathBuf,
    /// Absolute destination folder when the file is written into a shared folder chosen by remote browsing.
    dest: Option<PathBuf>,
}

/// One earlier version of the shared text board, kept so an accidental overwrite can be undone.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BoardEntry {
    pub text: String,
    pub updated_ms: u64,
    pub updated_by: String,
    pub version: u64,
}

/// The shared text board shown on both the PC and the phone.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Board {
    pub text: String,
    pub updated_ms: u64,
    pub updated_by: String,
    pub version: u64,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub history: Vec<BoardEntry>,
}

/// One entry in the remote file browser.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FsEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified_ms: u64,
}

/// The contents of one remote folder. `path` is empty when listing the shared roots.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FsListing {
    pub path: String,
    pub parent: Option<String>,
    pub entries: Vec<FsEntry>,
}

/// State of one incoming transfer. The JSON wire format stays the lowercase strings the phone app sends,
/// so `incoming.json` and the HTTP API are unchanged while the PC side gets a checked state instead of
/// freely-written strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecvState {
    Receiving,
    Done,
    Failed,
}

impl RecvState {
    pub fn as_str(self) -> &'static str {
        match self { RecvState::Receiving => "receiving", RecvState::Done => "done", RecvState::Failed => "failed" }
    }
    pub fn is_active(self) -> bool { self == RecvState::Receiving }
}

/// One transfer received from a phone, shown live on the PC's phone-transfer page.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IncomingTransfer {
    pub id: String,
    pub name: String,
    pub rel: String,
    pub total: u64,
    pub received: u64,
    /// `receiving`, `done` or `failed` on the wire.
    pub state: RecvState,
    /// Where the finished file was saved.
    pub path: String,
    /// Bytes per second, refreshed as chunks arrive.
    pub speed: u64,
    /// Total transfer time in milliseconds, filled in when the transfer finishes.
    pub elapsed_ms: u64,
    /// Average bytes per second over the whole transfer, filled in when it finishes.
    pub avg_bps: u64,
    /// Unix seconds of the last change.
    pub updated: u64,
    /// SHA-256 of the finished file (empty until it finishes), so the receive record proves what was written.
    #[serde(default)]
    pub sha256: String,
}

struct IncomingTracker {
    list: Vec<IncomingTransfer>,
    samples: HashMap<String, (Instant, u64)>,
    started: HashMap<String, Instant>,
}

impl Default for IncomingTracker {
    fn default() -> Self {
        Self { list: Vec::new(), samples: HashMap::new(), started: HashMap::new() }
    }
}

const MAX_INCOMING_RECORDS: usize = 40;
const INCOMING_SPEED_INTERVAL: Duration = Duration::from_millis(120);

/// Brute-force guard for `/api/pair`: five wrong codes lock pairing for a minute, and an unused code
/// rotates after 15 minutes so an old screenshot or QR photo cannot be replayed later.
struct PairGuard {
    fails: u32,
    locked_until: u64,
    issued: u64,
}

const PAIR_CODE_TTL_SECS: u64 = 15 * 60;
const PAIR_MAX_FAILS: u32 = 5;
const PAIR_LOCK_SECS: u64 = 60;

struct Inner {
    config: Config,
    addr: SocketAddr,
    pair_code: Mutex<String>,
    pair_guard: Mutex<PairGuard>,
    trusted: Mutex<Vec<TrustedDevice>>,
    uploads: Mutex<HashMap<String, Upload>>,
    incoming: Mutex<IncomingTracker>,
    board: Mutex<Board>,
}

/// The running server. Dropping it stops the accept loop.
pub struct PhoneServer {
    inner: Arc<Inner>,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    discovery: Option<JoinHandle<()>>,
}

impl Drop for PhoneServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        if let Some(join) = self.discovery.take() {
            let _ = join.join();
        }
    }
}

/// Fixed UDP port the Android app broadcasts to when looking for the PC on the local network.
pub const DISCOVERY_PORT: u16 = 53370;
pub const DISCOVERY_PROBE: &[u8] = b"FILES_DISCOVER_V1";

fn load_pair_code(state_dir: &Path) -> String {
    let file = state_dir.join("pair-code.txt");
    if let Ok(text) = fs::read_to_string(&file) {
        let code = text.trim();
        if code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()) {
            return code.to_string();
        }
    }
    let code = six_digits();
    let _ = fs::write(&file, &code);
    code
}

fn save_pair_code(state_dir: &Path, code: &str) {
    let _ = fs::write(state_dir.join("pair-code.txt"), code);
}

fn now_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn load_board(state_dir: &Path) -> Board {
    fs::read_to_string(state_dir.join("board.json")).ok().and_then(|t| serde_json::from_str::<Board>(&t).ok()).unwrap_or_default()
}

fn hash_file(path: &Path) -> String {
    use ring::digest::{Context, SHA256};
    let Ok(mut f) = fs::File::open(path) else { return String::new() };
    let mut ctx = Context::new(&SHA256);
    let mut buf = [0u8; 64 * 1024];
    loop {
        match std::io::Read::read(&mut f, &mut buf) {
            Ok(0) => break,
            Ok(n) => ctx.update(&buf[..n]),
            Err(_) => return String::new(),
        }
    }
    ctx.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn load_incoming(state_dir: &Path) -> Vec<IncomingTransfer> {
    let mut list: Vec<IncomingTransfer> = fs::read_to_string(state_dir.join("incoming.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    for item in &mut list {
        if item.state == RecvState::Receiving {
            item.state = RecvState::Failed;
            item.speed = 0;
        }
    }
    list.truncate(MAX_INCOMING_RECORDS);
    list
}

fn save_incoming(state_dir: &Path, list: &[IncomingTransfer]) {
    if let Ok(text) = serde_json::to_string(list) {
        let path = state_dir.join("incoming.json");
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(tmp, path);
        }
    }
}

fn save_board(state_dir: &Path, board: &Board) {
    if let Ok(text) = serde_json::to_string_pretty(board) {
        let path = state_dir.join("board.json");
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(tmp, path);
        }
    }
}

impl PhoneServer {
    pub fn start(config: Config) -> std::io::Result<Self> {
        fs::create_dir_all(&config.save_dir)?;
        fs::create_dir_all(&config.state_dir)?;
        // Keep partial uploads in the app's own data folder, never as a subfolder inside the user's receive folder.
        fs::create_dir_all(config.state_dir.join("uploads"))?;
        let trusted = load_trusted(&config.state_dir);
        let pair_code = load_pair_code(&config.state_dir);
        let board = load_board(&config.state_dir);
        let incoming_history = load_incoming(&config.state_dir);
        let listener = TcpListener::bind(config.bind)?;
        let addr = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let inner = Arc::new(Inner {
            config,
            addr,
            pair_code: Mutex::new(pair_code),
            pair_guard: Mutex::new(PairGuard { fails: 0, locked_until: 0, issued: now_secs() }),
            trusted: Mutex::new(trusted),
            uploads: Mutex::new(HashMap::new()),
            incoming: Mutex::new(IncomingTracker { list: incoming_history, ..IncomingTracker::default() }),
            board: Mutex::new(board),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let loop_inner = inner.clone();
        let loop_stop = stop.clone();
        let join = thread::Builder::new().name("rf-phone-server".into()).spawn(move || {
            while !loop_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let inner = loop_inner.clone();
                        thread::spawn(move || {
                            let _ = handle_conn(stream, &inner);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(30)),
                    Err(e) => {
                        log::warn!("phone: accept failed: {e}");
                        thread::sleep(Duration::from_millis(200));
                    }
                }
            }
        })?;
        // LAN discovery responder: the Android app broadcasts DISCOVERY_PROBE and gets this PC's name and HTTP port back,
        // so a changing IP or a fresh install does not need the address typed in by hand. If the UDP port is taken (another
        // instance or a test), discovery is simply unavailable; the server itself still runs.
        let disc_inner = inner.clone();
        let disc_stop = stop.clone();
        let discovery = thread::Builder::new().name("rf-phone-discovery".into()).spawn(move || {
            let socket = match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) {
                Ok(s) => s,
                Err(e) => {
                    log::warn!("phone: discovery responder unavailable: {e}");
                    return;
                }
            };
            let _ = socket.set_read_timeout(Some(Duration::from_millis(500)));
            let mut buf = [0u8; 128];
            while !disc_stop.load(Ordering::Relaxed) {
                match socket.recv_from(&mut buf) {
                    Ok((n, peer)) => {
                        if buf[..n].starts_with(DISCOVERY_PROBE) {
                            let reply = serde_json::json!({"service": "files-phone", "name": disc_inner.config.name, "port": disc_inner.addr.port()}).to_string();
                            let _ = socket.send_to(reply.as_bytes(), peer);
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(_) => thread::sleep(Duration::from_millis(100)),
                }
            }
        }).ok();
        Ok(Self { inner, stop, join: Some(join), discovery })
    }

    pub fn addr(&self) -> SocketAddr {
        self.inner.addr
    }

    pub fn url(&self) -> String {
        format!("http://{}/", display_addr(self.inner.addr))
    }

    pub fn pair_code(&self) -> String {
        self.inner.pair_code.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// Replaces the six-digit pairing code and remembers it. Trusted devices keep working with their tokens.
    pub fn rotate_pair_code(&self) -> String {
        let code = six_digits();
        if let Ok(mut c) = self.inner.pair_code.lock() {
            *c = code.clone();
        }
        if let Ok(mut g) = self.inner.pair_guard.lock() {
            g.issued = now_secs();
            g.fails = 0;
        }
        save_pair_code(&self.inner.config.state_dir, &code);
        code
    }

    pub fn trusted(&self) -> Vec<TrustedDevice> {
        self.inner.trusted.lock().map(|v| v.clone()).unwrap_or_default()
    }

    /// In-progress and recently finished uploads from phones, newest first.
    pub fn incoming(&self) -> Vec<IncomingTransfer> {
        self.inner.incoming.lock().map(|t| t.list.clone()).unwrap_or_default()
    }

    /// The current shared whiteboard text.
    pub fn board(&self) -> Board {
        self.inner.board.lock().map(|b| b.clone()).unwrap_or_default()
    }

    /// Replaces the shared whiteboard text and persists it. `by` is the device name shown on the other side.
    pub fn set_board(&self, text: &str, by: &str) -> Board {
        self.inner.set_board_checked(text, by, None, None).unwrap_or_else(|b| b)
    }

    /// Like [`set_board`](Self::set_board), but refuses to overwrite a newer version when `expected` is given.
    /// Returns the current board either way; `.0 == false` means a conflict and nothing was written.
    pub fn set_board_versioned(&self, text: &str, by: &str, expected: Option<u64>, pinned: Option<bool>) -> (bool, Board) {
        let current = self.board();
        let conflict = expected.is_some_and(|v| v != current.version) && text != current.text;
        if conflict {
            return (false, current);
        }
        (true, self.inner.set_board_checked(text, by, None, pinned).unwrap_or_else(|b| b))
    }

    /// Clears every saved earlier version from the board's history. The current text and its version
    /// are untouched (the version is used for conflict detection), but the "last updated by" badge
    /// goes with the history: without this the PC kept showing "电脑刚刚更新 · 版本 N" after the
    /// history had been wiped, which reads as left-over history that was not cleaned up.
    pub fn clear_board_history(&self) -> Board {
        let mut b = self.inner.board.lock().unwrap();
        if !b.history.is_empty() || !b.updated_by.is_empty() || b.updated_ms != 0 {
            b.history.clear();
            b.updated_by.clear();
            b.updated_ms = 0;
            save_board(&self.inner.config.state_dir, &b);
        }
        b.clone()
    }

    /// Deletes one saved earlier version from the board's history. The current text is untouched.
    pub fn delete_board_history(&self, version: u64) -> Board {
        let mut b = self.inner.board.lock().unwrap();
        let before = b.history.len();
        b.history.retain(|h| h.version != version);
        if b.history.len() != before {
            save_board(&self.inner.config.state_dir, &b);
        }
        b.clone()
    }

    /// Pins or unpins the board without changing its text.
    pub fn set_board_pinned(&self, pinned: bool) -> Board {
        let mut b = self.inner.board.lock().unwrap();
        if b.pinned != pinned {
            b.pinned = pinned;
            b.version = b.version.saturating_add(1);
            b.updated_ms = now_millis();
            save_board(&self.inner.config.state_dir, &b);
        }
        b.clone()
    }

    /// Removes finished/failed receive records; active transfers stay.
    pub fn clear_finished_incoming(&self) {
        if let Ok(mut t) = self.inner.incoming.lock() {
            t.list.retain(|x| x.state.is_active());
            let alive: std::collections::HashSet<String> = t.list.iter().map(|x| x.id.clone()).collect();
            t.samples.retain(|id, _| alive.contains(id));
            t.started.retain(|id, _| alive.contains(id));
        }
    }

    pub fn revoke(&self, id: &str) {
        if let Ok(mut v) = self.inner.trusted.lock() {
            v.retain(|d| d.id != id);
            save_trusted(&self.inner.config.state_dir, &v);
        }
    }

    /// Updates a trusted phone's last-seen time and LAN address; returns the device as it is now.
    pub fn touch(&self, id: &str, host: Option<String>, recv_port: Option<u16>) -> Option<TrustedDevice> {
        let mut v = self.inner.trusted.lock().ok()?;
        let d = v.iter_mut().find(|d| d.id == id)?;
        d.last_seen = now_secs();
        if let Some(h) = host.filter(|h| !h.is_empty()) { d.host = Some(h); }
        if let Some(p) = recv_port { d.recv_port = Some(p); }
        let out = d.clone();
        save_trusted(&self.inner.config.state_dir, &v);
        Some(out)
    }

    /// Looks a trusted device up by its id.
    pub fn device(&self, id: &str) -> Option<TrustedDevice> {
        self.inner.trusted.lock().ok()?.iter().find(|d| d.id == id).cloned()
    }

    pub fn trusted_path(&self) -> PathBuf {
        self.inner.config.state_dir.join("trusted.json")
    }
}

fn display_addr(addr: SocketAddr) -> String {
    match addr.ip() {
        std::net::IpAddr::V4(v4) if v4.is_unspecified() => format!("127.0.0.1:{}", addr.port()),
        ip => format!("{ip}:{}", addr.port()),
    }
}

/// The IPv4 address this machine uses to reach the local network (the Wi-Fi adapter when Wi-Fi is the active route).
/// A UDP socket connect only asks the routing table; no packet is sent.
pub fn local_ipv4() -> Option<std::net::Ipv4Addr> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_unspecified() => Some(v4),
        _ => None,
    }
}

fn six_digits() -> String {
    let rng = SystemRandom::new();
    let mut b = [0u8; 4];
    let _ = rng.fill(&mut b);
    let n = u32::from_le_bytes(b) % 1_000_000;
    format!("{n:06}")
}

fn token_hex() -> String {
    let rng = SystemRandom::new();
    let mut b = [0u8; 32];
    let _ = rng.fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn id_hex() -> String {
    let rng = SystemRandom::new();
    let mut b = [0u8; 12];
    let _ = rng.fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn load_trusted(dir: &Path) -> Vec<TrustedDevice> {
    let path = dir.join("trusted.json");
    let Ok(text) = fs::read_to_string(path) else { return Vec::new() };
    serde_json::from_str::<TrustedFile>(&text).map(|f| f.devices).unwrap_or_default()
}

fn save_trusted(dir: &Path, devices: &[TrustedDevice]) {
    let path = dir.join("trusted.json");
    let file = TrustedFile { devices: devices.to_vec() };
    match serde_json::to_string_pretty(&file) {
        Ok(text) => {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, text).is_ok() {
                let _ = fs::rename(tmp, path);
            }
        }
        Err(e) => log::warn!("phone: cannot encode trusted devices: {e}"),
    }
}

fn sanitize_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let mut out: String = base
        .chars()
        .map(|c| if c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect();
    if out.trim().is_empty() || out == "." || out == ".." {
        out = "phone-file".into();
    }
    let trimmed = out.trim_end_matches([' ', '.']);
    if trimmed.is_empty() {
        out = "phone-file".into();
    } else {
        out = trimmed.to_string();
    }
    // Windows reserved device names.
    let stem = out.split('.').next().unwrap_or("").to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9") {
        out = format!("_{out}");
    }
    out
}

/// A folder path inside the save directory from a phone: each component cleaned, no `..`, at most 32 levels.
fn sanitize_rel(rel: &str) -> String {
    let parts: Vec<String> = rel
        .split(['/', '\\'])
        .filter(|p| !p.trim().is_empty() && *p != "." && *p != "..")
        .take(32)
        .map(sanitize_name)
        .collect();
    parts.join(std::path::MAIN_SEPARATOR_STR)
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext = path.extension().and_then(|s| s.to_str());
    for i in 1..10_000 {
        let candidate = match ext {
            Some(ext) => format!("{stem} ({i}).{ext}"),
            None => format!("{stem} ({i})"),
        };
        let p = dir.join(candidate);
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{stem} ({})", now_secs()))
}

fn upload_dir(inner: &Inner, mtime_ms: u64) -> PathBuf {
    if !inner.config.date_folders {
        return inner.config.save_dir.clone();
    }
    let secs = if mtime_ms == 0 { now_secs() } else { mtime_ms / 1000 };
    let dt = Local.timestamp_opt(secs as i64, 0).single().unwrap_or_else(Local::now);
    inner.config.save_dir.join(format!("{:04}", dt.year())).join(format!("{:02}", dt.month())).join(format!("{:04}-{:02}-{:02}", dt.year(), dt.month(), dt.day()))
}

fn header_value<'a>(headers: &'a str, key: &str) -> Option<&'a str> {
    headers.lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        k.trim().eq_ignore_ascii_case(key).then(|| v.trim())
    })
}

fn bearer(headers: &str, query: &str) -> Option<String> {
    if let Some(h) = header_value(headers, "authorization") {
        if let Some(tok) = h.strip_prefix("Bearer ").or_else(|| h.strip_prefix("bearer ")) {
            return Some(tok.trim().to_string());
        }
    }
    query_param(query, "token")
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        if k == key { Some(percent_decode(v)) } else { None }
    })
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hi = (bytes[i + 1] as char).to_digit(16);
                let lo = (bytes[i + 2] as char).to_digit(16);
                if let (Some(hi), Some(lo)) = (hi, lo) {
                    out.push((hi * 16 + lo) as u8);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A reader that first drains bytes already read together with the headers, then the socket.
struct Prefixed<'a> {
    prefix: Vec<u8>,
    pos: usize,
    stream: &'a mut TcpStream,
}

impl Read for Prefixed<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.pos < self.prefix.len() {
            let n = (self.prefix.len() - self.pos).min(out.len());
            out[..n].copy_from_slice(&self.prefix[self.pos..self.pos + n]);
            self.pos += n;
            return Ok(n);
        }
        self.stream.read(out)
    }
}

fn read_chunked_body(stream: &mut TcpStream, leftover: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut src = Prefixed { prefix: leftover.to_vec(), pos: 0, stream };
    let mut out = Vec::new();
    let mut line = Vec::new();
    loop {
        line.clear();
        let mut byte = [0u8; 1];
        loop {
            src.read_exact(&mut byte)?;
            if byte[0] == b'\n' {
                break;
            }
            line.push(byte[0]);
            if line.len() > 1024 {
                return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "chunk header too long"));
            }
        }
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        let text = String::from_utf8_lossy(&line);
        let size = usize::from_str_radix(text.split(';').next().unwrap_or("").trim(), 16).unwrap_or(0);
        if size == 0 {
            // Consume optional trailers up to the closing blank line.
            loop {
                line.clear();
                loop {
                    src.read_exact(&mut byte)?;
                    if byte[0] == b'\n' {
                        break;
                    }
                    line.push(byte[0]);
                }
                if line == b"\r" || line.is_empty() {
                    break;
                }
            }
            break;
        }
        if out.len().saturating_add(size) > MAX_BODY {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "chunked body too large"));
        }
        let mut chunk = vec![0u8; size];
        src.read_exact(&mut chunk)?;
        out.extend_from_slice(&chunk);
        let mut crlf = [0u8; 2];
        src.read_exact(&mut crlf)?;
    }
    Ok(out)
}

fn handle_conn(mut stream: TcpStream, inner: &Arc<Inner>) -> std::io::Result<()> {
    // The listener is non-blocking, and on Windows accepted sockets inherit that mode. Small requests (headers + body in
    // one TCP segment) happened to work, but a 4 MiB upload hit WouldBlock on the first body read, the handler exited and
    // closed the socket, and the phone reported "Broken pipe". Make every accepted socket blocking explicitly.
    let _ = stream.set_nonblocking(false);
    let peer_ip = stream.peer_addr().ok().map(|a| a.ip().to_string()).filter(|ip| ip != "127.0.0.1" && ip != "::1");
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
    let mut buf = Vec::with_capacity(8192);
    let mut tmp = [0u8; 4096];
    let head_end;
    loop {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            head_end = pos;
            break;
        }
        if buf.len() > 64 * 1024 {
            return respond_json(&mut stream, 431, serde_json::json!({"error": "headers too large"}));
        }
    }
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.lines();
    let Some(first) = lines.next() else { return Ok(()) };
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let target = parts.next().unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let headers = lines.collect::<Vec<_>>().join("\n");
    let content_length = header_value(&headers, "content-length").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    if content_length > MAX_BODY {
        return respond_json(&mut stream, 413, serde_json::json!({"error": "body too large"}));
    }
    // Android's HttpURLConnection sends `Expect: 100-continue` on larger PUTs and waits for this reply before sending the
    // body. Without it the server waits for the body and the client waits for 100 until the read timeout closes the socket
    // (the app reported "Broken pipe" after three retries).
    if header_value(&headers, "expect").is_some_and(|v| v.eq_ignore_ascii_case("100-continue")) {
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
        stream.flush()?;
    }
    let leftover = &buf[head_end + 4..];
    let chunked = header_value(&headers, "transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
    let body = if chunked {
        read_chunked_body(&mut stream, leftover)?
    } else {
        let mut body = leftover.to_vec();
        while body.len() < content_length {
            let need = (content_length - body.len()).min(tmp.len());
            let n = stream.read(&mut tmp[..need])?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&tmp[..n]);
        }
        body.truncate(content_length);
        body
    };

    match (method.as_str(), path) {
        ("GET", "/") | ("GET", "/index.html") => respond_html(&mut stream, page_html(inner)),
        ("GET", "/favicon.ico") => respond(&mut stream, 204, "text/plain", &[]),
        ("GET", "/api/me") => match auth(inner, &headers, query) {
            Some(dev) => {
                if let Some(d) = inner.touch_device(&dev.id, peer_ip.as_deref(), None) {
                    respond_json(&mut stream, 200, serde_json::json!({"name": inner.config.name, "device": d.name, "date_folders": inner.config.date_folders, "recv_port": d.recv_port}))
                } else {
                    respond_json(&mut stream, 401, serde_json::json!({"error": "pair first"}))
                }
            }
            None => respond_json(&mut stream, 401, serde_json::json!({"error": "pair first"})),
        },
        ("POST", "/api/device") => match auth(inner, &headers, query) {
            Some(dev) => handle_device(&mut stream, inner, &dev.id, peer_ip.as_deref(), &body),
            None => respond_json(&mut stream, 401, serde_json::json!({"error": "pair first"})),
        },
        ("GET", "/api/board") => match auth(inner, &headers, query) {
            Some(_) => respond_json(&mut stream, 200, serde_json::to_value(inner.board()).unwrap_or_default()),
            None => respond_json(&mut stream, 401, serde_json::json!({"error": "pair first"})),
        },
        ("PUT", "/api/board") | ("POST", "/api/board") => match auth(inner, &headers, query) {
            Some(dev) => {
                #[derive(Deserialize)]
                struct Req { text: String, #[serde(default)] version: Option<u64>, #[serde(default)] pinned: Option<bool> }
                match serde_json::from_slice::<Req>(&body) {
                    Ok(req) => {
                        let current = inner.board();
                        let conflict = req.version.is_some_and(|v| v != current.version) && req.text != current.text;
                        if conflict {
                            respond_json(&mut stream, 409, serde_json::to_value(current).unwrap_or_default())
                        } else {
                            let b = inner.set_board_checked(&req.text, &dev.name, None, req.pinned).unwrap_or_else(|b| b);
                            respond_json(&mut stream, 200, serde_json::to_value(b).unwrap_or_default())
                        }
                    }
                    Err(_) => respond_json(&mut stream, 400, serde_json::json!({"error": "bad json"})),
                }
            }
            None => respond_json(&mut stream, 401, serde_json::json!({"error": "pair first"})),
        },
        ("POST", "/api/board/history/delete") => match auth(inner, &headers, query) {
            Some(_) => {
                #[derive(Deserialize)]
                struct Req { version: u64 }
                match serde_json::from_slice::<Req>(&body) {
                    Ok(req) => {
                        let b = inner.delete_board_history(req.version);
                        respond_json(&mut stream, 200, serde_json::to_value(b).unwrap_or_default())
                    }
                    Err(_) => respond_json(&mut stream, 400, serde_json::json!({"error": "bad json"})),
                }
            }
            None => respond_json(&mut stream, 401, serde_json::json!({"error": "pair first"})),
        },
        ("POST", "/api/board/history/clear") => match auth(inner, &headers, query) {
            Some(_) => {
                let b = inner.clear_board_history();
                respond_json(&mut stream, 200, serde_json::to_value(b).unwrap_or_default())
            }
            None => respond_json(&mut stream, 401, serde_json::json!({"error": "pair first"})),
        },
        ("POST", "/api/pair") => handle_pair(&mut stream, inner, peer_ip.as_deref(), &body),
        ("POST", "/api/upload/start") => match auth(inner, &headers, query) {
            Some(_) => handle_start(&mut stream, inner, &body),
            None => respond_json(&mut stream, 401, serde_json::json!({"error": "pair first"})),
        },
        _ if path.starts_with("/api/fs/") => {
            if auth(inner, &headers, query).is_none() {
                return respond_json(&mut stream, 401, serde_json::json!({"error": "pair first"}));
            }
            fsapi::handle(&method, path, query, &headers, &body, &mut stream, inner)
        }
        _ if path.starts_with("/api/upload/") => {
            let rest = &path["/api/upload/".len()..];
            let (id, action) = match rest.split_once('/') {
                Some((id, action)) => (id, Some(action)),
                None => (rest, None),
            };
            let authed = auth(inner, &headers, query).is_some();
            if !authed {
                return respond_json(&mut stream, 401, serde_json::json!({"error": "pair first"}));
            }
            match (method.as_str(), action) {
                ("GET", None) => handle_status(&mut stream, inner, id),
                ("PUT", None) => {
                    let offset = query_param(query, "offset").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
                    handle_put(&mut stream, inner, id, offset, &body)
                }
                ("POST", Some("finish")) => handle_finish(&mut stream, inner, id),
                ("POST", Some("abort")) => {
                    if let Ok(mut uploads) = inner.uploads.lock() {
                        if let Some(u) = uploads.remove(id) {
                            let _ = fs::remove_file(u.temp);
                            inner.incoming_fail(id);
                        }
                    }
                    respond_json(&mut stream, 200, serde_json::json!({"ok": true}))
                }
                _ => respond_json(&mut stream, 404, serde_json::json!({"error": "not found"})),
            }
        }
        _ => respond_json(&mut stream, 404, serde_json::json!({"error": "not found"})),
    }
}

fn auth(inner: &Inner, headers: &str, query: &str) -> Option<TrustedDevice> {
    let token = bearer(headers, query)?;
    inner.trusted.lock().ok()?.iter().find(|d| d.token == token).cloned()
}

impl Inner {
    pub(crate) fn board(&self) -> Board {
        self.board.lock().map(|b| b.clone()).unwrap_or_default()
    }

    pub(crate) fn set_board(&self, text: &str, by: &str) -> Board {
        self.set_board_checked(text, by, None, None).unwrap_or_else(|b| b)
    }

    /// Writes a new board text, keeping the previous value in `history`; returns `Err(current)` if an
    /// optional expected version does not match and the text differs (another side edited it).
    pub(crate) fn set_board_checked(&self, text: &str, by: &str, expected: Option<u64>, pinned: Option<bool>) -> Result<Board, Board> {
        let mut b = self.board.lock().unwrap();
        if let Some(v) = expected {
            if v != b.version && text != b.text {
                return Err(b.clone());
            }
        }
        let mut changed = false;
        if b.text != text {
            if !b.text.is_empty() {
                let prev = BoardEntry { text: b.text.clone(), updated_ms: b.updated_ms, updated_by: b.updated_by.clone(), version: b.version };
                b.history.insert(0, prev);
                b.history.truncate(20);
            }
            b.text = text.to_string();
            b.version = b.version.saturating_add(1);
            changed = true;
        }
        if let Some(p) = pinned {
            if b.pinned != p {
                b.pinned = p;
                b.version = b.version.saturating_add(1);
                changed = true;
            }
        }
        if changed {
            b.updated_ms = now_millis();
            b.updated_by = by.to_string();
            save_board(&self.config.state_dir, &b);
        }
        Ok(b.clone())
    }

    fn clear_board_history(&self) -> Board {
        let mut b = self.board.lock().unwrap();
        if !b.history.is_empty() || !b.updated_by.is_empty() || b.updated_ms != 0 {
            b.history.clear();
            b.updated_by.clear();
            b.updated_ms = 0;
            save_board(&self.config.state_dir, &b);
        }
        b.clone()
    }

    fn delete_board_history(&self, version: u64) -> Board {
        let mut b = self.board.lock().unwrap();
        let before = b.history.len();
        b.history.retain(|h| h.version != version);
        if b.history.len() != before {
            save_board(&self.config.state_dir, &b);
        }
        b.clone()
    }

    fn incoming_start(&self, id: &str, name: &str, rel: &str, total: u64) {
        if let Ok(mut t) = self.incoming.lock() {
            while t.list.len() >= MAX_INCOMING_RECORDS {
                // Drop the oldest finished record first, keeping any transfer still in progress.
                if let Some(pos) = t.list.iter().rposition(|x| !x.state.is_active()) {
                    let removed = t.list.remove(pos);
                    t.samples.remove(&removed.id);
                    t.started.remove(&removed.id);
                } else {
                    break;
                }
            }
            t.list.insert(0, IncomingTransfer {
                id: id.to_string(),
                name: name.to_string(),
                rel: rel.to_string(),
                total,
                received: 0,
                state: RecvState::Receiving,
                path: String::new(),
                speed: 0,
                elapsed_ms: 0,
                avg_bps: 0,
                updated: now_secs(),
                sha256: String::new(),
            });
            let started = Instant::now();
            t.samples.insert(id.to_string(), (started, 0));
            t.started.insert(id.to_string(), started);
            save_incoming(&self.config.state_dir, &t.list);
        }
    }

    fn incoming_progress(&self, id: &str, received: u64) {
        if let Ok(mut t) = self.incoming.lock() {
            let now = Instant::now();
            let sample = t.samples.get(id).copied();
            let speed = match sample {
                Some((then, bytes)) => {
                    let dt = now.duration_since(then);
                    if dt >= INCOMING_SPEED_INTERVAL {
                        let bps = (received.saturating_sub(bytes) as f64 / dt.as_secs_f64().max(0.001)) as u64;
                        t.samples.insert(id.to_string(), (now, received));
                        bps
                    } else {
                        t.list.iter().find(|x| x.id == id).map(|x| x.speed).unwrap_or(0)
                    }
                }
                None => {
                    t.samples.insert(id.to_string(), (now, received));
                    0
                }
            };
            if let Some(item) = t.list.iter_mut().find(|x| x.id == id) {
                item.received = received;
                item.speed = speed;
                item.updated = now_secs();
            }
            if t.list.iter().all(|x| x.id != id) {
                t.samples.remove(id);
            }
        }
    }

    fn incoming_finish(&self, id: &str, path: &str, total: u64, ok: bool) {
        let sha256 = if ok && !path.is_empty() { hash_file(Path::new(path)) } else { String::new() };
        if let Ok(mut t) = self.incoming.lock() {
            let started = t.started.get(id).copied();
            if let Some(item) = t.list.iter_mut().find(|x| x.id == id) {
                if ok {
                    item.state = RecvState::Done;
                    item.received = total;
                    item.path = path.to_string();
                    item.sha256 = sha256;
                } else {
                    item.state = RecvState::Failed;
                }
                if let Some(start) = started {
                    let elapsed = start.elapsed();
                    item.elapsed_ms = (elapsed.as_millis() as u64).max(1);
                    item.avg_bps = (item.received as f64 / elapsed.as_secs_f64().max(0.001)) as u64;
                }
                item.speed = 0;
                item.updated = now_secs();
            }
            t.samples.remove(id);
            t.started.remove(id);
            save_incoming(&self.config.state_dir, &t.list);
        }
    }

    fn incoming_fail(&self, id: &str) {
        if let Ok(mut t) = self.incoming.lock() {
            if let Some(item) = t.list.iter_mut().find(|x| x.id == id) {
                item.state = RecvState::Failed;
                item.speed = 0;
                item.updated = now_secs();
            }
            t.samples.remove(id);
            t.started.remove(id);
            save_incoming(&self.config.state_dir, &t.list);
        }
    }

    fn touch_device(&self, id: &str, host: Option<&str>, recv_port: Option<u16>) -> Option<TrustedDevice> {
        let mut v = self.trusted.lock().ok()?;
        let d = v.iter_mut().find(|d| d.id == id)?;
        d.last_seen = now_secs();
        if let Some(h) = host.filter(|h| !h.is_empty()) { d.host = Some(h.to_string()); }
        if let Some(p) = recv_port { d.recv_port = Some(p); }
        let out = d.clone();
        save_trusted(&self.config.state_dir, &v);
        Some(out)
    }
}

fn handle_device(stream: &mut TcpStream, inner: &Inner, device_id: &str, peer_ip: Option<&str>, body: &[u8]) -> std::io::Result<()> {
    #[derive(Deserialize)]
    struct Req { recv_port: u16, name: Option<String> }
    let Ok(req) = serde_json::from_slice::<Req>(body) else {
        return respond_json(stream, 400, serde_json::json!({"error": "bad json"}));
    };
    if req.recv_port == 0 {
        return respond_json(stream, 400, serde_json::json!({"error": "bad port"}));
    }
    let Some(dev) = inner.touch_device(device_id, peer_ip, Some(req.recv_port)) else {
        return respond_json(stream, 404, serde_json::json!({"error": "unknown device"}));
    };
    if let Some(name) = req.name.filter(|n| !n.trim().is_empty()) {
        if let Ok(mut v) = inner.trusted.lock() {
            if let Some(d) = v.iter_mut().find(|d| d.id == device_id) {
                d.name = name.trim().chars().take(64).collect();
                save_trusted(&inner.config.state_dir, &v);
            }
        }
    }
    respond_json(stream, 200, serde_json::json!({"ok": true, "device_id": dev.id, "name": dev.name}))
}

impl Inner {
    fn rotate_code_from_pair(&self) {
        let code = six_digits();
        if let Ok(mut c) = self.pair_code.lock() {
            *c = code.clone();
        }
        if let Ok(mut g) = self.pair_guard.lock() {
            g.issued = now_secs();
            g.fails = 0;
        }
        save_pair_code(&self.config.state_dir, &code);
    }
}

fn handle_pair(stream: &mut TcpStream, inner: &Inner, peer_ip: Option<&str>, body: &[u8]) -> std::io::Result<()> {
    #[derive(Deserialize)]
    struct Req {
        code: String,
        name: Option<String>,
        device_id: Option<String>,
    }
    let Ok(req) = serde_json::from_slice::<Req>(body) else {
        return respond_json(stream, 400, serde_json::json!({"error": "bad json"}));
    };
    let now = now_secs();
    {
        let Ok(mut guard) = inner.pair_guard.lock() else {
            return respond_json(stream, 500, serde_json::json!({"error": "lock"}));
        };
        if guard.locked_until > now {
            let wait = guard.locked_until - now;
            return respond_json(stream, 429, serde_json::json!({"error": format!("too many attempts, retry in {wait}s"), "retry_after": wait}));
        }
        if now.saturating_sub(guard.issued) > PAIR_CODE_TTL_SECS {
            drop(guard);
            inner.rotate_code_from_pair();
            return respond_json(stream, 403, serde_json::json!({"error": "pairing code expired; the PC has shown a new code"}));
        }
        let expected = inner.pair_code.lock().map(|c| c.clone()).unwrap_or_default();
        if req.code.trim() != expected {
            guard.fails += 1;
            if guard.fails >= PAIR_MAX_FAILS {
                guard.fails = 0;
                guard.locked_until = now + PAIR_LOCK_SECS;
                return respond_json(stream, 429, serde_json::json!({"error": "too many attempts, retry in 60s"}));
            }
            return respond_json(stream, 403, serde_json::json!({"error": "wrong code"}));
        }
        guard.fails = 0;
    }
    let id = req.device_id.filter(|s| !s.trim().is_empty()).unwrap_or_else(id_hex);
    let name = req.name.unwrap_or_else(|| "Android 手机".into()).trim().chars().take(64).collect::<String>();
    let mut devices = inner.trusted.lock().unwrap();
    let token = if let Some(d) = devices.iter_mut().find(|d| d.id == id) {
        d.name = if name.is_empty() { d.name.clone() } else { name.clone() };
        d.last_seen = now_secs();
        if let Some(h) = peer_ip.filter(|h| !h.is_empty()) { d.host = Some(h.to_string()); }
        d.token.clone()
    } else {
        let d = TrustedDevice { id: id.clone(), name: name.clone(), token: token_hex(), last_seen: now_secs(), host: peer_ip.map(str::to_string), recv_port: None };
        let token = d.token.clone();
        devices.push(d);
        token
    };
    save_trusted(&inner.config.state_dir, &devices);
    respond_json(stream, 200, serde_json::json!({"token": token, "device_id": id, "name": name}))
}

fn handle_start(stream: &mut TcpStream, inner: &Inner, body: &[u8]) -> std::io::Result<()> {
    #[derive(Deserialize)]
    struct Req {
        name: String,
        size: u64,
        mtime: Option<u64>,
        rel: Option<String>,
        dest_dir: Option<String>,
    }
    let Ok(req) = serde_json::from_slice::<Req>(body) else {
        return respond_json(stream, 400, serde_json::json!({"error": "bad json"}));
    };
    let name = sanitize_name(&req.name);
    let dest = match req.dest_dir.as_deref().filter(|d| !d.trim().is_empty()) {
        Some(dir) => match fsapi::resolve_dir(inner, dir) {
            Some(path) => Some(path),
            None => return respond_json(stream, 403, serde_json::json!({"error": "folder is outside the shared folders"})),
        },
        None => None,
    };
    let id = id_hex();
    let temp = inner.config.state_dir.join("uploads").join(format!("{id}.part"));
    if let Err(e) = File::create(&temp) {
        log::warn!("phone: cannot create upload temp: {e}");
        return respond_json(stream, 500, serde_json::json!({"error": "cannot create temp file"}));
    }
    let rel = sanitize_rel(req.rel.as_deref().unwrap_or(""));
    inner.incoming_start(&id, &name, &rel, req.size);
    inner.uploads.lock().unwrap().insert(id.clone(), Upload { name, rel, total: req.size, mtime_ms: req.mtime.unwrap_or(0), temp, dest });
    respond_json(stream, 200, serde_json::json!({"id": id, "received": 0}))
}

fn handle_status(stream: &mut TcpStream, inner: &Inner, id: &str) -> std::io::Result<()> {
    let uploads = inner.uploads.lock().unwrap();
    let Some(u) = uploads.get(id) else {
        return respond_json(stream, 404, serde_json::json!({"error": "unknown upload"}));
    };
    let received = fs::metadata(&u.temp).map(|m| m.len()).unwrap_or(0);
    respond_json(stream, 200, serde_json::json!({"received": received, "total": u.total}))
}

fn handle_put(stream: &mut TcpStream, inner: &Inner, id: &str, offset: u64, body: &[u8]) -> std::io::Result<()> {
    let upload = {
        let uploads = inner.uploads.lock().unwrap();
        let Some(u) = uploads.get(id) else {
            return respond_json(stream, 404, serde_json::json!({"error": "unknown upload"}));
        };
        Upload { name: u.name.clone(), rel: u.rel.clone(), total: u.total, mtime_ms: u.mtime_ms, temp: u.temp.clone(), dest: u.dest.clone() }
    };
    let mut file = match OpenOptions::new().read(true).write(true).open(&upload.temp) {
        Ok(f) => f,
        Err(_) => return respond_json(stream, 404, serde_json::json!({"error": "unknown upload"})),
    };
    let received = file.metadata().map(|m| m.len()).unwrap_or(0);
    if offset != received {
        return respond_json(stream, 409, serde_json::json!({"received": received, "total": upload.total}));
    }
    if upload.total > 0 && offset.saturating_add(body.len() as u64) > upload.total {
        return respond_json(stream, 413, serde_json::json!({"error": "chunk exceeds declared size", "received": received}));
    }
    let _ = file.seek(SeekFrom::Start(offset));
    if let Err(e) = file.write_all(body) {
        log::warn!("phone: write chunk failed: {e}");
        return respond_json(stream, 500, serde_json::json!({"error": "write failed", "received": received}));
    }
    let received = offset + body.len() as u64;
    inner.incoming_progress(id, received);
    respond_json(stream, 200, serde_json::json!({"received": received}))
}

fn handle_finish(stream: &mut TcpStream, inner: &Inner, id: &str) -> std::io::Result<()> {
    let upload = inner.uploads.lock().unwrap().remove(id);
    let Some(upload) = upload else {
        return respond_json(stream, 404, serde_json::json!({"error": "unknown upload"}));
    };
    let rel_parent = Path::new(&upload.rel).parent().map(Path::to_path_buf).unwrap_or_default();
    let dir = if let Some(dest) = upload.dest.clone() {
        dest
    } else if inner.config.flat_inbox || upload.rel.is_empty() || rel_parent.as_os_str().is_empty() {
        upload_dir(inner, upload.mtime_ms)
    } else {
        inner.config.save_dir.join(rel_parent)
    };
    if let Err(e) = fs::create_dir_all(&dir) {
        log::warn!("phone: cannot make upload dir: {e}");
        inner.incoming_finish(id, "", upload.total, false);
        return respond_json(stream, 500, serde_json::json!({"error": "cannot create folder"}));
    }
    let dest = unique_path(&dir, &upload.name);
    let moved = match fs::rename(&upload.temp, &dest) {
        Ok(()) => true,
        // The temp file lives on the app-data volume: across drives, copy and remove it instead.
        Err(_) => match fs::copy(&upload.temp, &dest) {
            Ok(_) => {
                let _ = fs::remove_file(&upload.temp);
                true
            }
            Err(_) => false,
        },
    };
    if !moved {
        log::warn!("phone: cannot finish upload into {}", dest.display());
        let _ = fs::remove_file(&upload.temp);
        inner.incoming_finish(id, "", upload.total, false);
        return respond_json(stream, 500, serde_json::json!({"error": "cannot move file"}));
    }
    if upload.mtime_ms > 0 {
        if let Ok(file) = OpenOptions::new().write(true).open(&dest) {
            let _ = file.set_modified(UNIX_EPOCH + Duration::from_millis(upload.mtime_ms));
        }
    }
    inner.incoming_finish(id, &dest.to_string_lossy(), upload.total, true);
    respond_json(stream, 200, serde_json::json!({"path": dest.to_string_lossy(), "name": upload.name}))
}

fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn respond(stream: &mut TcpStream, status: u16, content_type: &str, body: &[u8]) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        _ => "OK",
    };
    let head = format!("HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn respond_json(stream: &mut TcpStream, status: u16, value: serde_json::Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(&value).unwrap_or_else(|_| b"{}".to_vec());
    respond(stream, status, "application/json; charset=utf-8", &body)
}

fn respond_html(stream: &mut TcpStream, html: String) -> std::io::Result<()> {
    respond(stream, 200, "text/html; charset=utf-8", html.as_bytes())
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn page_html(inner: &Inner) -> String {
    let name = html_escape(&inner.config.name);
    let template = r##"<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Files · 手机传输</title>
<style>
:root{color-scheme:light dark}body{margin:0;font-family:system-ui,"Segoe UI",sans-serif;background:#f3f5f9;color:#1b1f27}
main{max-width:560px;margin:0 auto;padding:22px 18px 40px}
h1{font-size:22px;margin:0 0 6px}p{line-height:1.55;color:#5a6473}
.card{background:#fff;border:1px solid #dfe4ee;border-radius:14px;padding:18px;margin:14px 0;box-shadow:0 2px 8px #0000000d}
label{display:block;font-size:13px;font-weight:600;margin:10px 0 4px}
input[type=text],input[type=password]{width:100%;box-sizing:border-box;padding:11px 12px;border:1px solid #cfd6e3;border-radius:9px;font-size:16px}
button{border:0;border-radius:9px;padding:11px 16px;font-size:15px;font-weight:600;background:#2563eb;color:#fff;cursor:pointer}
button.secondary{background:#e8edf7;color:#243044}button:disabled{opacity:.5}
.row{display:flex;gap:10px;align-items:center;flex-wrap:wrap}.grow{flex:1}
.file{border:1px solid #e2e7f0;border-radius:10px;padding:10px 12px;margin-top:9px;font-size:13px}
.bar{height:6px;border-radius:99px;background:#e7ecf5;overflow:hidden;margin-top:7px}.bar>div{height:100%;background:#2563eb;width:0}
.small{font-size:12px;color:#778295}.ok{color:#15803d}.err{color:#b91c1c}
@media(prefers-color-scheme:dark){body{background:#0e1116;color:#e7ebf2}.card{background:#161b23;border-color:#28303d;box-shadow:none}p,.small{color:#9aa6b8}input{background:#0e1116;color:#e7ebf2;border-color:#344052}button.secondary{background:#232c39;color:#dce4f2}.file{border-color:#2a3340}.bar{background:#273140}}
</style></head><body><main>
<h1>Files · 手机传输</h1>
<p id="hint">正在连接 <b>__PC_NAME__</b> …</p>
<div id="pairCard" class="card" style="display:none">
  <p>第一次连接需要输入电脑上显示的 6 位配对码。配对成功后，这台手机会被记住为信任设备，以后不用再输入。</p>
  <label>配对码</label><input id="code" type="password" inputmode="numeric" maxlength="6" placeholder="6 位数字">
  <label>设备名称</label><input id="deviceName" type="text" placeholder="例如：我的 Android 手机">
  <div class="row" style="margin-top:14px"><button id="pairBtn">配对并信任</button><span id="pairMsg" class="small"></span></div>
</div>
<div id="uploadCard" class="card" style="display:none">
  <div class="row"><span class="grow" id="who"></span><button class="secondary" id="forgetBtn" style="padding:7px 11px;font-size:13px">取消信任</button></div>
  <div class="row" style="margin-top:14px">
    <button id="pickBtn">选择文件发送到电脑</button>
    <input id="picker" type="file" multiple style="display:none">
  </div>
  <p class="small" style="margin:10px 0 0">可以一次选择照片、视频或任意文件。传输中锁屏或切换应用也会继续，失败后重新打开可续传。</p>
  <div id="list"></div>
</div>
</main>
<script>
const pcName = "__PC_NAME__";
const CHUNK = 4 * 1024 * 1024;
let token = localStorage.getItem('filesPhoneToken') || '';
const $ = id => document.getElementById(id);
function setToken(t){ token = t || ''; if(token) localStorage.setItem('filesPhoneToken', token); else localStorage.removeItem('filesPhoneToken'); }
async function api(path, opts={}){
  opts.headers = Object.assign({}, opts.headers || {}, token ? {Authorization: 'Bearer ' + token} : {});
  const r = await fetch(path, opts);
  if (r.status === 401) { setToken(''); showPair(); throw new Error('需要重新配对'); }
  return r;
}
function showPair(){ $('pairCard').style.display='block'; $('uploadCard').style.display='none'; $('hint').textContent='请先配对。电脑上：设置 → 闪传 → 手机连接（Wi‑Fi）。'; }
async function boot(){
  const params = new URLSearchParams(location.search);
  if(params.get('code')) $('code').value = params.get('code');
  $('deviceName').value = localStorage.getItem('filesPhoneDeviceName') || 'Android 手机';
  if(!token){ showPair(); return; }
  try {
    const r = await fetch('/api/me', {headers:{Authorization:'Bearer '+token}});
    if(!r.ok) throw new Error();
    const me = await r.json();
    $('hint').textContent = '已连接 ' + me.name + '，文件会保存到电脑的「手机传输」目录。';
    $('who').textContent = '信任设备：' + (me.device || 'Android 手机');
    $('pairCard').style.display='none'; $('uploadCard').style.display='block';
  } catch(e) { setToken(''); showPair(); }
}
$('pairBtn').onclick = async () => {
  $('pairMsg').textContent = '正在配对…';
  try {
    const name = $('deviceName').value.trim() || 'Android 手机';
    const r = await fetch('/api/pair', {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify({code: $('code').value.trim(), name, device_id: localStorage.getItem('filesPhoneDeviceId') || (localStorage.setItem('filesPhoneDeviceId', crypto.randomUUID ? crypto.randomUUID() : String(Date.now())), localStorage.getItem('filesPhoneDeviceId'))})});
    const j = await r.json();
    if(!r.ok) throw new Error(j.error || '配对失败');
    setToken(j.token); localStorage.setItem('filesPhoneDeviceId', j.device_id); localStorage.setItem('filesPhoneDeviceName', name);
    $('pairMsg').textContent = '配对成功';
    await boot();
  } catch(e) { $('pairMsg').textContent = e.message || '配对失败'; }
};
$('forgetBtn').onclick = () => { setToken(''); location.reload(); };
$('pickBtn').onclick = () => $('picker').click();
$('picker').onchange = async e => {
  const files = Array.from(e.target.files || []);
  $('picker').value = '';
  for (const file of files) { await uploadOne(file); }
};
function itemEl(file){
  const d = document.createElement('div'); d.className = 'file';
  d.innerHTML = '<div class="row"><span class="grow"></span><span class="small pct">0%</span></div><div class="bar"><div></div></div><div class="small status">准备中…</div>';
  d.querySelector('.grow').textContent = file.name;
  $('list').prepend(d); return d;
}
function showProgress(el, got, total){
  const pct = total ? Math.min(100, Math.round(got * 100 / total)) : 0;
  el.querySelector('.pct').textContent = pct + '%';
  el.querySelector('.bar>div').style.width = pct + '%';
}
async function uploadOne(file){
  const el = itemEl(file), status = el.querySelector('.status');
  try {
    let start;
    if (file.size === 0) {
      const r = await api('/api/upload/start', {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify({name:file.name, size:0, mtime:file.lastModified})});
      start = await r.json(); if(!r.ok) throw new Error(start.error || '开始失败');
    } else {
      const r = await api('/api/upload/start', {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify({name:file.name, size:file.size, mtime:file.lastModified})});
      start = await r.json(); if(!r.ok) throw new Error(start.error || '开始失败');
    }
    const id = start.id;
    let offset = 0;
    while (offset < file.size) {
      const end = Math.min(file.size, offset + CHUNK);
      const chunk = file.slice(offset, end);
      const r = await api('/api/upload/' + id + '?offset=' + offset, {method:'PUT', body: chunk});
      const j = await r.json();
      if (r.status === 409 && typeof j.received === 'number') { offset = j.received; showProgress(el, offset, file.size); continue; }
      if (!r.ok) throw new Error(j.error || '传输失败');
      offset = j.received; showProgress(el, offset, file.size);
    }
    const fin = await api('/api/upload/' + id + '/finish', {method:'POST'});
    const fj = await fin.json(); if(!fin.ok) throw new Error(fj.error || '完成失败');
    status.textContent = '已保存：' + fj.path; status.className = 'small status ok';
    el.querySelector('.pct').textContent = '完成';
  } catch(e) { status.textContent = e.message || '传输失败'; status.className = 'small status err'; }
}
boot();
</script></body></html>"##;
    template.replace("__PC_NAME__", &name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;
    use std::net::TcpStream;

    fn call(addr: SocketAddr, method: &str, path: &str, token: Option<&str>, body: &[u8]) -> (u16, String, Vec<u8>) {
        let mut s = TcpStream::connect(addr).unwrap();
        let mut req = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
        if let Some(t) = token {
            req.push_str(&format!("Authorization: Bearer {t}\r\n"));
        }
        if !body.is_empty() {
            req.push_str("Content-Type: application/octet-stream\r\n");
        }
        req.push_str("\r\n");
        s.write_all(req.as_bytes()).unwrap();
        s.write_all(body).unwrap();
        let mut reader = std::io::BufReader::new(s);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let status = line.split_whitespace().nth(1).unwrap().parse::<u16>().unwrap();
        let mut headers = String::new();
        let mut len = 0usize;
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" || line.is_empty() { break; }
            headers.push_str(&line);
            if let Some((k, v)) = line.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") { len = v.trim().parse().unwrap_or(0); }
            }
        }
        let mut body = vec![0u8; len];
        reader.read_exact(&mut body).unwrap();
        (status, headers, body)
    }

    fn config(dir: &Path) -> Config {
        Config {
            name: "Test PC".into(),
            bind: "127.0.0.1:0".parse().unwrap(),
            save_dir: dir.join("save"),
            date_folders: true,
            flat_inbox: false,
            state_dir: dir.join("state"),
            shared_roots: vec![dir.to_path_buf()],
        }
    }

    #[test]
    fn pair_attempts_are_rate_limited() {
        let tmp = tempfile::tempdir().unwrap();
        let server = PhoneServer::start(config(tmp.path())).unwrap();
        let addr = server.addr();
        let wrong = br#"{"code":"000000","name":"Phone"}"#;
        for _ in 0..4 {
            let (st, _, _) = call(addr, "POST", "/api/pair", None, wrong);
            assert_eq!(st, 403);
        }
        let (st, _, _) = call(addr, "POST", "/api/pair", None, wrong);
        assert_eq!(st, 429);
        let good = format!(r#"{{"code":"{}","name":"Android 手机"}}"#, server.pair_code());
        let (st, _, _) = call(addr, "POST", "/api/pair", None, good.as_bytes());
        assert_eq!(st, 429, "even the right code waits while locked");
    }

    #[test]
    fn pair_remember_upload_resume_and_trusted_persists() {
        let tmp = tempfile::tempdir().unwrap();
        let server = PhoneServer::start(config(tmp.path())).unwrap();
        let addr = server.addr();
        let code = server.pair_code().to_string();
        let body = br#"{"code":"000000","name":"Phone"}"#;
        let (st, _, _) = call(addr, "POST", "/api/pair", None, body);
        assert_eq!(st, 403);
        let good = format!(r#"{{"code":"{code}","name":"Android 手机","device_id":"phone-1"}}"#);
        let (st, _, body) = call(addr, "POST", "/api/pair", None, good.as_bytes());
        assert_eq!(st, 200);
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let token = v["token"].as_str().unwrap().to_string();
        assert_eq!(server.trusted().len(), 1);

        // Trusted token works without the code.
        let (st, _, _) = call(addr, "GET", "/api/me", Some(&token), &[]);
        assert_eq!(st, 200);

        // Chunked upload, a repeated offset returns 409 with how much arrived, then finishes in date folders.
        let start = format!(r#"{{"name":"photo.jpg","size":5,"mtime":1767000000000}}"#);
        let (st, _, body) = call(addr, "POST", "/api/upload/start", Some(&token), start.as_bytes());
        assert_eq!(st, 200);
        let id = serde_json::from_slice::<serde_json::Value>(&body).unwrap()["id"].as_str().unwrap().to_string();
        let incoming = server.incoming();
        assert_eq!(incoming.len(), 1);
        assert_eq!(incoming[0].state, RecvState::Receiving);
        assert_eq!(incoming[0].name, "photo.jpg");
        assert_eq!(incoming[0].received, 0);
        let (st, _, body) = call(addr, "PUT", &format!("/api/upload/{id}?offset=0"), Some(&token), b"abc");
        assert_eq!(st, 200);
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&body).unwrap()["received"], 3);
        let incoming = server.incoming();
        assert_eq!(incoming[0].received, 3);
        assert_eq!(incoming[0].state, RecvState::Receiving);
        let (st, _, body) = call(addr, "PUT", &format!("/api/upload/{id}?offset=0"), Some(&token), b"abc");
        assert_eq!(st, 409);
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&body).unwrap()["received"], 3);
        let (st, _, _) = call(addr, "PUT", &format!("/api/upload/{id}?offset=3"), Some(&token), b"de");
        assert_eq!(st, 200);
        let (st, _, body) = call(addr, "POST", &format!("/api/upload/{id}/finish"), Some(&token), &[]);
        assert_eq!(st, 200);
        let path = serde_json::from_slice::<serde_json::Value>(&body).unwrap()["path"].as_str().unwrap().to_string();
        assert_eq!(fs::read(&path).unwrap(), b"abcde");
        assert!(Path::new(&path).starts_with(tmp.path().join("save")));
        assert!(path.contains("photo.jpg"));
        let incoming = server.incoming();
        assert_eq!(incoming.len(), 1);
        assert_eq!(incoming[0].state, RecvState::Done);
        assert_eq!(incoming[0].received, 5);
        assert_eq!(incoming[0].path, path);
        assert_eq!(incoming[0].speed, 0);
        server.clear_finished_incoming();
        assert!(server.incoming().is_empty());
        drop(server);

        // The trusted device survives a restart and still needs no pairing.
        let server = PhoneServer::start(config(tmp.path())).unwrap();
        assert_eq!(server.trusted().len(), 1);
        let (st, _, _) = call(server.addr(), "GET", "/api/me", Some(&token), &[]);
        assert_eq!(st, 200);
        server.revoke("phone-1");
        assert!(server.trusted().is_empty());
        let (st, _, _) = call(server.addr(), "GET", "/api/me", Some(&token), &[]);
        assert_eq!(st, 401);
    }

    #[test]
    fn expect_100_continue_is_answered_before_body() {
        use std::io::{BufRead, BufReader, Write};
        let tmp = tempfile::tempdir().unwrap();
        let server = PhoneServer::start(config(tmp.path())).unwrap();
        let stream = std::net::TcpStream::connect(server.addr()).unwrap();
        let body = br#"{"code":"000000","name":"Phone"}"#;
        let head = format!("POST /api/pair HTTP/1.1\r\nHost: x\r\nExpect: 100-continue\r\nContent-Length: {}\r\n\r\n", body.len());
        let mut reader = BufReader::new(stream);
        reader.get_mut().write_all(head.as_bytes()).unwrap();
        reader.get_mut().flush().unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "HTTP/1.1 100 Continue\r\n");
        line.clear();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "\r\n");
        reader.get_mut().write_all(body).unwrap();
        reader.get_mut().flush().unwrap();
        line.clear();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("HTTP/1.1 403"), "{line}");
    }

    #[test]
    fn page_has_pair_and_upload_controls() {
        let tmp = tempfile::tempdir().unwrap();
        let server = PhoneServer::start(config(tmp.path())).unwrap();
        let (st, _, body) = call(server.addr(), "GET", "/", None, &[]);
        assert_eq!(st, 200);
        let html = String::from_utf8_lossy(&body);
        assert!(html.contains("配对并信任"));
        assert!(html.contains("选择文件发送到电脑"));
        assert!(html.contains("filesPhoneToken"));
    }
    #[test]
    fn pair_code_survives_restart_and_chunked_put_works() {
        let tmp = tempfile::tempdir().unwrap();
        let server = PhoneServer::start(config(tmp.path())).unwrap();
        let code = server.pair_code();
        server.rotate_pair_code();
        let rotated = server.pair_code();
        drop(server);
        let server = PhoneServer::start(config(tmp.path())).unwrap();
        assert_eq!(server.pair_code(), rotated);
        assert_ne!(rotated, code);

        let addr = server.addr();
        let good = format!(r#"{{"code":"{}","name":"Phone","device_id":"phone-chunk"}}"#, server.pair_code());
        let (st, _, body) = call(addr, "POST", "/api/pair", None, good.as_bytes());
        assert_eq!(st, 200);
        let token = serde_json::from_slice::<serde_json::Value>(&body).unwrap()["token"].as_str().unwrap().to_string();
        let start = br#"{"name":"chunked.bin","size":5}"#;
        let (st, _, body) = call(addr, "POST", "/api/upload/start", Some(&token), start);
        assert_eq!(st, 200);
        let id = serde_json::from_slice::<serde_json::Value>(&body).unwrap()["id"].as_str().unwrap().to_string();

        // Transfer-Encoding: chunked body (no Content-Length), the shape the phone may fall back to.
        let mut stream = TcpStream::connect(addr).unwrap();
        let head = format!("PUT /api/upload/{id}?offset=0 HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {token}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n");
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(b"3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n").unwrap();
        stream.flush().unwrap();
        let mut out = String::new();
        stream.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        assert!(out.contains("\"received\":5"), "{out}");
        let (st, _, body) = call(addr, "POST", &format!("/api/upload/{id}/finish"), Some(&token), &[]);
        assert_eq!(st, 200);
        let path = serde_json::from_slice::<serde_json::Value>(&body).unwrap()["path"].as_str().unwrap().to_string();
        assert_eq!(fs::read(path).unwrap(), b"abcde");
    }

    #[test]
    fn slow_large_body_is_read_across_multiple_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let server = PhoneServer::start(config(tmp.path())).unwrap();
        let addr = server.addr();
        let good = format!(r#"{{"code":"{}","name":"Phone","device_id":"phone-slow"}}"#, server.pair_code());
        let (st, _, body) = call(addr, "POST", "/api/pair", None, good.as_bytes());
        assert_eq!(st, 200);
        let token = serde_json::from_slice::<serde_json::Value>(&body).unwrap()["token"].as_str().unwrap().to_string();
        let data = vec![b'x'; 256 * 1024];
        let start = format!(r#"{{"name":"slow.bin","size":{}}}"#, data.len());
        let (st, _, body) = call(addr, "POST", "/api/upload/start", Some(&token), start.as_bytes());
        assert_eq!(st, 200);
        let id = serde_json::from_slice::<serde_json::Value>(&body).unwrap()["id"].as_str().unwrap().to_string();

        let mut stream = TcpStream::connect(addr).unwrap();
        let head = format!("PUT /api/upload/{id}?offset=0 HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {token}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", data.len());
        stream.write_all(head.as_bytes()).unwrap();
        stream.flush().unwrap();
        // Delay between blocks so the server needs more than one read call to get the whole body.
        for block in data.chunks(32 * 1024) {
            std::thread::sleep(Duration::from_millis(20));
            stream.write_all(block).unwrap();
            stream.flush().unwrap();
        }
        let mut out = String::new();
        stream.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        assert!(out.contains(&format!("\"received\":{}", data.len())), "{out}");
        let (st, _, body) = call(addr, "POST", &format!("/api/upload/{id}/finish"), Some(&token), &[]);
        assert_eq!(st, 200);
        let path = serde_json::from_slice::<serde_json::Value>(&body).unwrap()["path"].as_str().unwrap().to_string();
        assert_eq!(fs::read(path).unwrap().len(), data.len());
    }


    #[test]
    fn board_history_can_be_deleted_from_the_api() {
        let tmp = tempfile::tempdir().unwrap();
        let server = PhoneServer::start(config(tmp.path())).unwrap();
        let good = format!(r#"{{"code":"{}","name":"Android 手机","device_id":"phone-board"}}"#, server.pair_code());
        let (st, _, body) = call(server.addr(), "POST", "/api/pair", None, good.as_bytes());
        assert_eq!(st, 200);
        let token = serde_json::from_slice::<serde_json::Value>(&body).unwrap()["token"].as_str().unwrap().to_string();
        let put = |text: &str| {
            let payload = format!(r#"{{"text":"{text}"}}"#);
            let (st, _, body) = call(server.addr(), "PUT", "/api/board", Some(&token), payload.as_bytes());
            assert_eq!(st, 200);
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()
        };
        put("one");
        put("two");
        let latest = put("three");
        assert_eq!(latest["history"].as_array().unwrap().len(), 2);
        let oldest = latest["history"].as_array().unwrap()[1]["version"].as_u64().unwrap();
        let (st, _, body) = call(server.addr(), "POST", "/api/board/history/delete", Some(&token), format!(r#"{{"version":{oldest}}}"#).as_bytes());
        assert_eq!(st, 200);
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["text"], "three");
        assert_eq!(v["history"].as_array().unwrap().len(), 1);
        assert!(v["history"].as_array().unwrap().iter().all(|h| h["version"].as_u64() != Some(oldest)));
        let (st, _, body) = call(server.addr(), "POST", "/api/board/history/clear", Some(&token), &[]);
        assert_eq!(st, 200);
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["text"], "three");
        assert_eq!(v["history"].as_array().unwrap().len(), 0);
        drop(server);
        let server = PhoneServer::start(config(tmp.path())).unwrap();
        assert_eq!(server.board().history.len(), 0);
        assert_eq!(server.board().text, "three");
    }

}
