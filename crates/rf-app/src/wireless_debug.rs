//! 无线调试：闪传连接自检（本机监听、局域网地址、Windows 防火墙规则）+ Android ADB 无线调试辅助
//! （配对、连接、设备列表、安装 APK、抓取 logcat），全部调用系统自带工具或 PATH 里的 adb。

use std::io::{BufRead as _, BufReader, Read as _, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

use crate::i18n::zh;
use crate::zfmt;

fn rule_name() -> &'static str {
    zh("Files 闪传")
}

fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn decode(bytes: &[u8]) -> String {
    if let Ok(s) = String::from_utf8(bytes.to_vec()) {
        return s;
    }
    #[cfg(windows)]
    {
        // 中文 Windows 下 command 输出通常是 GBK。
        let enc = unsafe { GetACP() };
        if enc == 936 || enc == 54936 {
            if let Some(s) = gbk_decode(bytes) {
                return s;
            }
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(windows)]
unsafe extern "system" {
    fn GetACP() -> u32;
}

#[cfg(windows)]
fn gbk_decode(bytes: &[u8]) -> Option<String> {
    // 系统自带的 MultiByteToWideChar，不额外引入依赖。
    unsafe extern "system" {
        fn MultiByteToWideChar(cp: u32, flags: u32, src: *const u8, src_len: i32, dst: *mut u16, dst_len: i32) -> i32;
    }
    let need = unsafe { MultiByteToWideChar(936, 0, bytes.as_ptr(), bytes.len() as i32, std::ptr::null_mut(), 0) };
    if need <= 0 {
        return None;
    }
    let mut buf = vec![0u16; need as usize];
    let n = unsafe { MultiByteToWideChar(936, 0, bytes.as_ptr(), bytes.len() as i32, buf.as_mut_ptr(), need) };
    if n <= 0 {
        return None;
    }
    buf.truncate(n as usize);
    Some(String::from_utf16_lossy(&buf))
}

/// 运行一条命令，返回合并后的输出（带退出码）。
fn run(mut cmd: Command, stdin_text: Option<&str>) -> String {
    if stdin_text.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut child = match cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => return zfmt!("无法启动命令：{e}", e),
    };
    if let Some(text) = stdin_text {
        if let Some(mut sin) = child.stdin.take() {
            let _ = sin.write_all(text.as_bytes());
            let _ = sin.write_all(b"\n");
        }
    }
    match child.wait_with_output() {
        Ok(out) => {
            let mut s = decode(&out.stdout);
            let err = decode(&out.stderr);
            if !err.trim().is_empty() {
                if !s.is_empty() {
                    s.push('\n');
                }
                s.push_str(&err);
            }
            let s = s.trim().to_string();
            if s.is_empty() {
                zfmt!("（无输出，退出码 {}）", out.status.code().unwrap_or(-1))
            } else {
                s
            }
        }
        Err(e) => zfmt!("命令执行失败：{e}", e),
    }
}

fn adb_name() -> &'static str {
    if cfg!(windows) { "adb.exe" } else { "adb" }
}

fn adb_install_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(|| std::env::temp_dir()).join("Files").join("platform-tools")
}

static FOUND_ADB: OnceLock<PathBuf> = OnceLock::new();

fn valid_adb(p: &Path) -> bool {
    p.is_file()
}

fn search_for_platform_tools(dir: &Path, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let direct = dir.join("platform-tools").join(adb_name());
    if valid_adb(&direct) {
        return Some(direct);
    }
    let direct2 = dir.join(adb_name());
    if valid_adb(&direct2) {
        return Some(direct2);
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return None };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if !ft.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let name: &str = &name;
        let skip = matches!(
            name,
            "Windows" | "WinSxS" | "Program Files" | "Program Files (x86)" | "ProgramData" | "$Recycle.Bin" | "System Volume Information" | "AppData" | "node_modules" | ".git" | "target"
        );
        if skip {
            continue;
        }
        if let Some(hit) = search_for_platform_tools(&entry.path(), depth - 1) {
            return Some(hit);
        }
    }
    None
}

/// Looks in ADB_PATH, Android SDK env vars, default Android Studio SDK installs, PATH and common tool folders.
fn find_existing_adb() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("ADB_PATH") {
        let p = PathBuf::from(path.trim().trim_matches('"'));
        if valid_adb(&p) {
            return Some(p);
        }
    }
    let mut sdk_roots: Vec<PathBuf> = Vec::new();
    for key in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(root) = std::env::var(key) {
            if !root.trim().is_empty() {
                sdk_roots.push(PathBuf::from(root));
            }
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        sdk_roots.push(PathBuf::from(&local).join("Android").join("Sdk"));
        let winget = PathBuf::from(&local).join("Microsoft").join("WinGet").join("Links");
        if valid_adb(&winget.join(adb_name())) {
            return Some(winget.join(adb_name()));
        }
    }
    if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        let home = PathBuf::from(home);
        sdk_roots.push(home.join("AppData").join("Local").join("Android").join("Sdk"));
        sdk_roots.push(home.join("Android").join("Sdk"));
        let candidate = home.join("platform-tools").join(adb_name());
        if valid_adb(&candidate) {
            return Some(candidate);
        }
    }
    for root in sdk_roots {
        let p = root.join("platform-tools").join(adb_name());
        if valid_adb(&p) {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for p in [dir.join(adb_name()), dir.join("platform-tools").join(adb_name())] {
                if valid_adb(&p) {
                    return Some(p);
                }
            }
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let p = dir.join(adb_name());
            if valid_adb(&p) {
                return Some(p);
            }
        }
    }
    let installed = adb_install_dir().join(adb_name());
    if valid_adb(&installed) {
        return Some(installed);
    }
    // Common manual extractions, then a bounded search of usual download/user folders.
    #[cfg(windows)]
    {
        for drive in ["C", "D", "E", "F"] {
            let root = PathBuf::from(format!("{drive}:\\"));
            for rel in ["platform-tools", "adb", "tools\\platform-tools", "Android\\Sdk\\platform-tools", "Android\\platform-tools"] {
                let p = root.join(rel).join(adb_name());
                if valid_adb(&p) {
                    return Some(p);
                }
            }
        }
        if let Ok(program_data) = std::env::var("ProgramData") {
            let p = PathBuf::from(program_data).join("chocolatey").join("bin").join(adb_name());
            if valid_adb(&p) {
                return Some(p);
            }
        }
        if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
            let home = PathBuf::from(home);
            for sub in ["Downloads", "Desktop", "Documents", ""] {
                let root = if sub.is_empty() { home.clone() } else { home.join(sub) };
                if let Some(hit) = search_for_platform_tools(&root, 4) {
                    return Some(hit);
                }
            }
        }
        for drive in ["C", "D", "E", "F"] {
            let root = PathBuf::from(format!("{drive}:\\"));
            if let Some(hit) = search_for_platform_tools(&root, 3) {
                return Some(hit);
            }
        }
    }
    None
}

fn download_and_extract_adb(dest: &Path) -> Result<(), String> {
    let url = if cfg!(windows) {
        "https://dl.google.com/android/repository/platform-tools-latest-windows.zip"
    } else if cfg!(target_os = "macos") {
        "https://dl.google.com/android/repository/platform-tools-latest-darwin.zip"
    } else {
        "https://dl.google.com/android/repository/platform-tools-latest-linux.zip"
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(240)))
        .http_status_as_error(false)
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build()
        .into();
    let resp = agent.get(url).call().map_err(|e| zfmt!("无法连接 Google 下载服务器：{e}", e))?;
    let status = resp.status().as_u16();
    if status != 200 {
        return Err(zfmt!("下载返回 HTTP {status}", status));
    }
    let mut bytes = Vec::new();
    resp.into_body().into_reader().take(64 * 1024 * 1024).read_to_end(&mut bytes).map_err(|e| zfmt!("下载中断：{e}", e))?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| zfmt!("下载包损坏：{e}", e))?;
    let dir = dest.parent().ok_or_else(|| zh("无效的 adb 安装目录").to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| zfmt!("无法创建目录 {}：{e}", dir.display(), e))?;
    let mut found = false;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|e| zfmt!("解压失败：{e}", e))?;
        let Some(path) = file.enclosed_name().map(|p| p.to_path_buf()) else { continue };
        let base = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let keep = if cfg!(windows) {
            matches!(base.as_str(), "adb.exe" | "AdbWinApi.dll" | "AdbWinUsbApi.dll")
        } else {
            base == "adb"
        };
        if !keep {
            continue;
        }
        let out_path = dir.join(&base);
        let mut out = std::fs::File::create(&out_path).map_err(|e| zfmt!("写入 {} 失败：{e}", out_path.display(), e))?;
        std::io::copy(&mut file, &mut out).map_err(|e| zfmt!("写入 {} 失败：{e}", out_path.display(), e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&out_path, std::fs::Permissions::from_mode(0o755));
        }
        if base == adb_name() {
            found = true;
        }
    }
    if !found || !dest.is_file() {
        return Err(zh("下载包内没有找到 adb").to_string());
    }
    Ok(())
}

/// Finds adb on this machine; if it is missing, downloads Google's official platform-tools into the app's data folder.
fn ensure_adb() -> Result<PathBuf, String> {
    if let Some(p) = FOUND_ADB.get() {
        if valid_adb(p) {
            return Ok(p.clone());
        }
    }
    if let Some(p) = find_existing_adb() {
        let _ = FOUND_ADB.set(p.clone());
        return Ok(p);
    }
    let dest = adb_install_dir().join(adb_name());
    download_and_extract_adb(&dest)?;
    let _ = FOUND_ADB.set(dest.clone());
    Ok(dest)
}

fn adb(args: &[&str], stdin_text: Option<&str>) -> String {
    let bin = match ensure_adb() {
        Ok(p) => p,
        Err(e) => {
            return zfmt!(
                "未找到 adb，自动下载也失败：{e}\n请检查网络后重试；也可以手动设置环境变量 ADB_PATH 指向 adb.exe，或安装 Android Platform Tools 后重新打开 Files。", e);
        }
    };
    let mut cmd = Command::new(&bin);
    cmd.args(args);
    hidden(&mut cmd);
    let out = run(cmd, stdin_text);
    if out.starts_with(zh("无法启动命令")) {
        return zfmt!("{out}\n无法运行 adb：{}", bin.display(), out);
    }
    out
}

pub(crate) fn adb_devices() -> String {
    let mut s = adb(&["devices", "-l"], None);
    s.insert_str(0, "$ adb devices -l\n");
    s
}

pub(crate) fn adb_connect(addr: &str) -> String {
    let addr = addr.trim();
    if addr.is_empty() {
        return zh("请先填写手机的 IP:端口（在手机「开发者选项 → 无线调试」页面查看）").to_string();
    }
    let out = adb(&["connect", addr], None);
    if out.to_lowercase().contains("connected to") {
        remember_last_addr(addr);
    }
    format!("$ adb connect {addr}\n{out}")
}

// ---------------------------------------------------------------- target device selection

static TARGET_SERIAL: OnceLock<Mutex<String>> = OnceLock::new();

fn target_cell() -> &'static Mutex<String> {
    TARGET_SERIAL.get_or_init(|| Mutex::new(String::new()))
}

fn selected_target() -> String {
    target_cell().lock().map(|s| s.trim().to_string()).unwrap_or_default()
}

fn online_serials() -> Vec<String> {
    let out = adb(&["devices"], None);
    out.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let serial = parts.next()?;
            let state = parts.next()?;
            (state == "device").then(|| serial.to_string())
        })
        .collect()
}

fn resolved_serial() -> Option<String> {
    let chosen = selected_target();
    if !chosen.is_empty() {
        return Some(chosen);
    }
    online_serials().into_iter().next()
}

fn adb_dev(args: &[&str], stdin_text: Option<&str>) -> String {
    let Some(serial) = resolved_serial() else {
        return zh("没有已连接的安卓设备：请先完成无线调试配对/连接，或在“目标设备”里填写设备序列号").to_string();
    };
    let mut owned = vec!["-s".to_string(), serial];
    owned.extend(args.iter().map(|s| s.to_string()));
    let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
    adb(&refs, stdin_text)
}

fn adb_cmd(args: &[&str]) -> Result<Command, String> {
    let bin = ensure_adb()?;
    let mut cmd = Command::new(bin);
    if let Some(serial) = resolved_serial() {
        cmd.arg("-s").arg(serial);
    }
    cmd.args(args);
    hidden(&mut cmd);
    Ok(cmd)
}

pub(crate) fn adb_set_target(serial: &str) -> String {
    let serial = serial.trim().to_string();
    if let Ok(mut t) = target_cell().lock() {
        *t = serial.clone();
    }
    let auto = resolved_serial().unwrap_or_default();
    if serial.is_empty() {
        zfmt!("已切换为自动选择设备：{}\n\n{}", if auto.is_empty() { zh("当前没有在线设备").to_string() } else { auto }, adb_devices())
    } else {
        zfmt!("目标设备已设为：{serial}\n\n{}", adb_devices(), serial)
    }
}

pub(crate) fn adb_target_hint() -> String {
    let chosen = selected_target();
    if chosen.is_empty() {
        match resolved_serial() {
            Some(s) => zfmt!("当前自动选择：{s}", s),
            None => zh("当前没有已连接设备").to_string(),
        }
    } else {
        zfmt!("当前目标：{chosen}", chosen)
    }
}

fn data_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(|| std::env::temp_dir()).join("Files")
}

fn last_addr_path() -> PathBuf {
    data_dir().join("adb_last_addr.txt")
}

fn remember_last_addr(addr: &str) {
    let _ = std::fs::create_dir_all(data_dir());
    let _ = std::fs::write(last_addr_path(), addr.trim());
}

fn last_addr() -> Option<String> {
    std::fs::read_to_string(last_addr_path()).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Native mDNS browse layered under adb's own `adb mdns services`, so an empty adb list (common on Windows) does not
/// block wireless debugging. Uses mdns-sd (already in the app for nearby devices).
fn native_mdns_scan(service: &str, timeout: Duration) -> Vec<String> {
    static DAEMON: OnceLock<Option<mdns_sd::ServiceDaemon>> = OnceLock::new();
    let Some(daemon) = DAEMON.get_or_init(|| mdns_sd::ServiceDaemon::new().ok()).as_ref() else {
        return Vec::new();
    };
    let Ok(rx) = daemon.browse(service) else {
        return Vec::new();
    };
    let deadline = std::time::Instant::now() + timeout;
    let mut out = Vec::new();
    loop {
        let now = std::time::Instant::now();
        if now >= deadline {
            break;
        }
        match rx.recv_timeout(deadline - now) {
            Ok(mdns_sd::ServiceEvent::ServiceResolved(info)) => {
                let port = info.get_port();
                if port == 0 {
                    continue;
                }
                let mut addrs: Vec<std::net::IpAddr> = info.get_addresses().iter().copied().collect();
                addrs.sort_by_key(|a| !a.is_ipv4());
                if let Some(ip) = addrs.into_iter().next() {
                    let addr = format!("{ip}:{port}");
                    if !out.contains(&addr) {
                        out.push(addr);
                    }
                }
            }
            Ok(mdns_sd::ServiceEvent::SearchStopped(_)) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = daemon.stop_browse(service);
    out
}

/// Finds one wireless-debug service (`_adb-tls-pairing` or `_adb-tls-connect`). Polls `adb mdns services` for a few
/// seconds, restarts the adb server once when the list stays empty, and simultaneously browses mDNS natively.
/// Returns `(address, diagnostic_log)`.
fn discover_target(kind: &str, timeout: Duration) -> (Option<String>, String) {
    let service = format!("{kind}._tcp.local.");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(native_mdns_scan(&service, timeout));
    });
    let start = std::time::Instant::now();
    let deadline = start + timeout;
    let mut adb_log = String::new();
    let mut adb_hit: Option<String> = None;
    let mut native_hit: Option<String> = None;
    let mut restarted = false;
    let mut attempts = 0;
    let mut rx_open = Some(rx);
    loop {
        if adb_hit.is_none() {
            let services = adb(&["mdns", "services"], None);
            if services.starts_with(zh("未找到 adb")) || services.contains(zh("无法启动命令")) || services.contains(zh("无法运行 adb")) {
                return (None, services);
            }
            adb_log = services.clone();
            let (pairing, connect) = parse_mdns(&services);
            let hit = if kind.contains("pairing") { pairing } else { connect };
            if hit.is_some() {
                adb_hit = hit;
            }
        }
        if native_hit.is_none() {
            if let Some(r) = &rx_open {
                match r.try_recv() {
                    Ok(addrs) => {
                        native_hit = addrs.into_iter().next();
                        rx_open = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(_) => rx_open = None,
                }
            }
        }
        if adb_hit.is_some() || native_hit.is_some() {
            break;
        }
        attempts += 1;
        if attempts == 3 && !restarted && start.elapsed() >= Duration::from_millis(700) {
            restarted = true;
            let _ = adb(&["kill-server"], None);
            let _ = adb(&["start-server"], None);
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let hit = adb_hit.or(native_hit);
    let mut log = String::new();
    if restarted {
        log.push_str(zh("已自动重启 adb server 重试（adb mDNS 无结果时）\n"));
    }
    log.push_str(&format!("$ adb mdns services\n{adb_log}\n"));
    log.push_str(if hit.is_some() {
        zh("Files 内置 mDNS 发现：已找到服务\n")
    } else {
        zh("Files 内置 mDNS 发现：未发现服务\n")
    });
    (hit, log)
}

/// 从 `adb mdns services` 输出里找配对服务和连接服务的 IP:端口。
fn parse_mdns(output: &str) -> (Option<String>, Option<String>) {
    let mut pairing = None;
    let mut connect = None;
    for line in output.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let Some(last) = parts.last() else { continue };
        if !last.contains(':') || last.starts_with("_") {
            continue;
        }
        if line.contains("_adb-tls-pairing") {
            pairing = Some(last.to_string());
        } else if line.contains("_adb-tls-connect") {
            connect = Some(last.to_string());
        }
    }
    (pairing, connect)
}

/// 只输入配对码：自动通过 mDNS 找到手机的配对地址，配对后自动找连接地址并连接。
pub(crate) fn adb_pair(code: &str) -> String {
    let code = code.trim();
    if code.is_empty() {
        return zh("请先输入手机「无线调试 → 使用配对码配对设备」里显示的 6 位配对码").to_string();
    }
    let (pairing, log) = discover_target("_adb-tls-pairing", Duration::from_secs(10));
    let Some(pair_addr) = pairing else {
        if log.starts_with(zh("未找到 adb")) {
            return log;
        }
        return zfmt!(
            "没有自动发现正在配对中的手机。请确认：\n1) 手机和电脑连同一个 Wi‑Fi；\n2) 手机停留在「无线调试 → 使用配对码配对设备」弹窗页面；\n3) Windows 防火墙未拦截 mDNS（UDP 5353），路由器未开启 AP 隔离。\n\n{log}", log);
    };
    let pair_out = adb(&["pair", &pair_addr], Some(code));
    let mut out = zfmt!("$ adb pair {pair_addr}（自动发现）\n{pair_out}", pair_addr, pair_out);
    if !pair_out.to_lowercase().contains("successfully paired") {
        out.push_str(zh("\n配对未成功：请确认手机上的 6 位配对码正确且未过期（关闭配对弹窗后配对码会失效）。"));
        return out;
    }
    std::thread::sleep(Duration::from_millis(600));
    let (connect, log2) = discover_target("_adb-tls-connect", Duration::from_secs(10));
    match connect {
        Some(addr) => {
            let c = adb(&["connect", &addr], None);
            if c.to_lowercase().contains("connected to") {
                remember_last_addr(&addr);
            }
            out.push_str(&zfmt!("\n\n$ adb connect {addr}（自动发现）\n{c}", addr, c));
        }
        None => {
            out.push_str(&zfmt!(
                "\n\n已配对，但暂未发现可连接的调试服务；请关闭配对弹窗、回到无线调试主页面后点「连接手机」。\n{log2}", log2));
        }
    }
    out
}

/// 已配对过的手机：自动通过 mDNS 找到无线调试连接地址并连接。
pub(crate) fn adb_connect_auto() -> String {
    let (connect, log) = discover_target("_adb-tls-connect", Duration::from_secs(8));
    let Some(addr) = connect else {
        if log.starts_with(zh("未找到 adb")) {
            return log;
        }
        return zfmt!(
            "没有自动发现已开启无线调试的手机。请确认手机和电脑在同一 Wi‑Fi，且手机停留在「开发者选项 → 无线调试」页面。\n\n{log}", log);
    };
    let out = adb(&["connect", &addr], None);
    if out.to_lowercase().contains("connected to") {
        remember_last_addr(&addr);
    }
    zfmt!("$ adb connect {addr}（自动发现）\n{out}", addr, out)
}

/// Reconnects the last known wireless-debug address first, then falls back to fresh mDNS discovery.
pub(crate) fn adb_reconnect_saved() -> String {
    let mut out = String::new();
    if let Some(addr) = last_addr() {
        let c = adb(&["connect", &addr], None);
        out.push_str(&zfmt!("$ adb connect {addr}（上次地址）\n{c}\n", addr, c));
        if c.to_lowercase().contains("connected to") {
            out.push_str(zh("\n已重新连接。\n"));
            out.push_str(&adb_devices());
            return out;
        }
    }
    let (connect, log) = discover_target("_adb-tls-connect", Duration::from_secs(8));
    match connect {
        Some(addr) => {
            let c = adb(&["connect", &addr], None);
            if c.to_lowercase().contains("connected to") {
                remember_last_addr(&addr);
            }
            out.push_str(&zfmt!("$ adb connect {addr}（mDNS 重新发现）\n{c}", addr, c));
            out
        }
        None => zfmt!("{}未能自动重连：请确认手机已开启无线调试并停留在「开发者选项 → 无线调试」页面。\n{log}", out, log),
    }
}

pub(crate) fn adb_disconnect() -> String {
    format!("$ adb disconnect\n{}", adb(&["disconnect"], None))
}

pub(crate) fn adb_install(path: &str) -> String {
    adb_install_mode(path, "normal")
}

fn axml_u16(data: &[u8], off: usize) -> Option<u16> {
    data.get(off..off + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn axml_u32(data: &[u8], off: usize) -> Option<u32> {
    data.get(off..off + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn axml_strings(data: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let Some(pool_type) = axml_u16(data, 8) else { return out };
    if pool_type != 0x0001 {
        return out;
    }
    let Some(header_size) = axml_u16(data, 10) else { return out };
    let Some(count) = axml_u32(data, 16) else { return out };
    let Some(flags) = axml_u32(data, 24) else { return out };
    let Some(strings_start) = axml_u32(data, 28) else { return out };
    let utf8 = flags & 0x100 != 0;
    let offsets = 8usize.saturating_add(header_size as usize);
    let data_start = 8usize.saturating_add(strings_start as usize);
    for i in 0..count as usize {
        let Some(rel) = axml_u32(data, offsets + i * 4) else { break };
        let mut pos = data_start.saturating_add(rel as usize);
        if utf8 {
            let Some(&b0) = data.get(pos) else { break };
            pos += if b0 & 0x80 != 0 { 2 } else { 1 };
            let start = pos;
            while pos < data.len() && data[pos] != 0 {
                pos += 1;
            }
            out.push(String::from_utf8_lossy(&data[start..pos.min(data.len())]).into_owned());
        } else {
            let Some(v) = axml_u16(data, pos) else { break };
            let len = if v & 0x8000 != 0 {
                let Some(lo) = axml_u16(data, pos + 2) else { break };
                pos += 4;
                (((v & 0x7fff) as usize) << 16) | lo as usize
            } else {
                pos += 2;
                v as usize
            };
            let end = (pos + len * 2).min(data.len());
            let mut units = Vec::with_capacity(len);
            let mut p = pos;
            while p + 1 < end {
                units.push(u16::from_le_bytes([data[p], data[p + 1]]));
                p += 2;
            }
            out.push(String::from_utf16_lossy(&units));
        }
    }
    out
}

/// Public wrapper: read the package name from an APK path (for drag-and-drop path recognition).
pub(crate) fn apk_package_name(path: &str) -> Option<String> {
    apk_package(Path::new(path))
}

/// Reads the `package` attribute from AndroidManifest.xml inside an APK (handles binary AXML string pool).
fn apk_package(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut manifest = archive.by_name("AndroidManifest.xml").ok()?;
    let mut data = Vec::new();
    manifest.read_to_end(&mut data).ok()?;
    let strings = axml_strings(&data);
    let mut off = 8usize;
    while off + 8 <= data.len() {
        let ctype = axml_u16(&data, off)?;
        let header_size = axml_u16(&data, off + 2)? as usize;
        let size = axml_u32(&data, off + 4)? as usize;
        if size < 8 {
            break;
        }
        if ctype == 0x0102 {
            let name_idx = axml_u32(&data, off + 20)? as usize;
            let attr_start = axml_u16(&data, off + 24)? as usize;
            let attr_size = axml_u16(&data, off + 26)? as usize;
            let attr_count = axml_u16(&data, off + 28)? as usize;
            if strings.get(name_idx).map(String::as_str) == Some("manifest") {
                let base = off + 16 + attr_start;
                for i in 0..attr_count {
                    let a = base + i * attr_size.max(20);
                    let aname_idx = axml_u32(&data, a + 4)? as usize;
                    if strings.get(aname_idx).map(String::as_str) == Some("package") {
                        let raw_idx = axml_u32(&data, a + 8)? as i32;
                        let data_type = *data.get(a + 15)?;
                        let data_val = axml_u32(&data, a + 16)? as usize;
                        if data_type == 0x03 {
                            if let Some(v) = strings.get(data_val) {
                                if !v.is_empty() {
                                    return Some(v.clone());
                                }
                            }
                        }
                        if raw_idx >= 0 {
                            if let Some(v) = strings.get(raw_idx as usize) {
                                if !v.is_empty() {
                                    return Some(v.clone());
                                }
                            }
                        }
                    }
                }
            }
        }
        off = off.saturating_add(size);
    }
    None
}

/// mode: normal / keep / reinstall / launch
pub(crate) fn adb_install_mode(path: &str, mode: &str) -> String {
    let path = path.trim().trim_matches('"');
    if path.is_empty() {
        return zh("请先填写 APK 文件路径").to_string();
    }
    if !Path::new(path).exists() {
        return zfmt!("APK 文件不存在：{path}", path);
    }
    let pkg = apk_package(Path::new(path));
    let mut out = String::new();
    match mode {
        "reinstall" => {
            let Some(pkg) = pkg.clone() else {
                return zh("无法从 APK 解析包名，不能卸载后重装；可改用“覆盖安装”或先填写包名卸载。").to_string();
            };
            out.push_str(&format!("$ adb uninstall {pkg}\n{}\n", adb_dev(&["uninstall", &pkg], None)));
            out.push_str(&format!("$ adb install {path}\n{}", adb_dev(&["install", path], None)));
        }
        "keep" => {
            out.push_str(&zfmt!("$ adb install -r -d {path}（覆盖并保留数据）\n{}", adb_dev(&["install", "-r", "-d", path], None), path));
        }
        "launch" => {
            out.push_str(&format!("$ adb install -r {path}\n{}\n", adb_dev(&["install", "-r", path], None)));
            if let Some(pkg) = pkg {
                out.push_str(&format!("$ adb shell monkey -p {pkg} -c android.intent.category.LAUNCHER 1\n{}", adb_dev(&["shell", "monkey", "-p", &pkg, "-c", "android.intent.category.LAUNCHER", "1"], None)));
            } else {
                out.push_str(zh("\n安装完成，但未能解析包名，未自动启动。"));
            }
        }
        _ => {
            out.push_str(&format!("$ adb install -r {path}\n{}", adb_dev(&["install", "-r", path], None)));
        }
    }
    out
}

/// Split a typed adb command into arguments. Supports single/double quotes; keeps backslashes untouched so Windows
/// paths such as `D:\\Files\\app.apk` work without escaping.
fn split_adb_args(input: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has = false;
    for ch in input.chars() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else {
                    cur.push(ch);
                    has = true;
                }
            }
            None => {
                if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                    has = true;
                } else if ch.is_whitespace() {
                    if has {
                        args.push(std::mem::take(&mut cur));
                        has = false;
                    }
                } else {
                    cur.push(ch);
                    has = true;
                }
            }
        }
    }
    if quote.is_some() {
        return Err(zh("命令里的引号没有闭合").to_string());
    }
    if has {
        args.push(cur);
    }
    Ok(args)
}

/// 手动执行一条 adb 命令（开头的 `adb` 可写可不写），输出与内置按钮共用同一个输出框。
pub(crate) fn adb_custom_command(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return zh("请输入 adb 命令，例如：devices -l、mdns services、shell getprop ro.product.model").to_string();
    }
    let mut args = match split_adb_args(trimmed) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if args.first().is_some_and(|a| a.eq_ignore_ascii_case("adb")) {
        args.remove(0);
    }
    if args.is_empty() {
        return zh("请输入 adb 后面要执行的命令，例如：devices -l").to_string();
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = adb(&refs, None);
    format!("$ adb {}\n{out}", refs.join(" "))
}

pub(crate) fn adb_logcat() -> String {
    format!("$ adb logcat -d -t 200\n{}", adb(&["logcat", "-d", "-t", "200"], None))
}

pub(crate) fn adb_version() -> String {
    adb(&["version"], None)
}

fn local_ipv4() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    sock.local_addr().ok().map(|a| a.ip().to_string())
}

fn firewall_rule_present() -> bool {
    let mut cmd = Command::new("netsh");
    cmd.args(["advfirewall", "firewall", "show", "rule", &format!("name={}", rule_name())]);
    hidden(&mut cmd);
    let out = run(cmd, None);
    !out.contains("没有与指定标准相匹配的规则") && !out.to_ascii_lowercase().contains("no rules match") && !out.starts_with(zh("无法启动命令")) && !out.contains(zh("退出码 1"))
}

/// 闪传连接自检：本机监听、局域网地址、防火墙规则、ADB 是否可用。
pub(crate) fn diagnose(url: &str, port: u16, running: bool) -> String {
    let mut lines = Vec::new();
    lines.push(zfmt!("① 闪传服务：{}", if running { zfmt!("已启动  {url}", url) } else { zh("未启动（请先打开顶部开关或检查提示）").to_string() }));
    if port > 0 {
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        let ok = TcpStream::connect_timeout(&addr, Duration::from_millis(600)).is_ok();
        lines.push(zfmt!("② 本机端口 {port}：{}", if ok { zh("监听正常，本机可连通") } else { zh("无法连通（端口未监听或被拦截）") }, port));
        if let Some(ip) = local_ipv4() {
            let lan_ok = TcpStream::connect_timeout(&SocketAddr::new(ip.parse().unwrap(), port), Duration::from_millis(800)).is_ok();
            lines.push(zfmt!("③ 局域网地址：{ip}  →  {ip}:{port} {}", if lan_ok { zh("可连通（请让手机连同一个 Wi‑Fi 后访问）") } else { zh("本机不可达，检查是否被防火墙拦截") }, ip, port));
        } else {
            lines.push(zh("③ 局域网地址：未检测到可用 IPv4（请确认已连 Wi‑Fi 或网线）").to_string());
        }
    }
    let fw = firewall_rule_present();
    let rule = rule_name();
    lines.push(zfmt!("④ Windows 防火墙：{}", if fw { zfmt!("已存在放行规则「{rule}」", rule) } else { zfmt!("未检测到「{rule}」放行规则；如果手机打不开地址，点右侧「放行防火墙端口」", rule) }));
    let ver = adb_version();
    if ver.starts_with(zh("无法启动命令")) || ver.contains(zh("无法启动命令")) || ver.starts_with(zh("未找到 adb")) || ver.contains(zh("无法运行 adb")) {
        lines.push(zh("⑤ ADB 无线调试：未找到 adb（不影响闪传；点「配对」时会自动下载官方 Platform Tools，失败时检查网络或手动设置 ADB_PATH）").to_string());
    } else {
        let first = ver.lines().next().unwrap_or("").trim().to_string();
        lines.push(zfmt!("⑤ ADB 无线调试：可用（{first}）", first));
    }
    lines.join("\n")
}

/// 用 UAC 提权添加 Windows 入站放行规则（TCP 指定端口）。
pub(crate) fn allow_firewall(port: u16) -> String {
    if port == 0 {
        return zh("闪传服务尚未启动，无法确定端口").to_string();
    }
    let rule = rule_name();
    let inner = format!(
        "New-NetFirewallRule -DisplayName '{rule}' -Direction Inbound -Protocol TCP -LocalPort {port} -Action Allow -Profile Any -Force | Out-Null"
    );
    let script = format!(
        "$p = Start-Process powershell -Verb RunAs -Wait -PassThru -ArgumentList '-NoProfile','-Command',\"{inner}\"; if ($null -eq $p) {{ exit 1 }}; exit $p.ExitCode"
    );
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]);
    let out = run(cmd, None);
    if out.contains("退出码 0") || out.contains(zh("退出码 0")) || out.trim().is_empty() {
        zfmt!("已添加入站放行规则「{rule}」TCP {port}（若已存在会覆盖更新）。如手机仍打不开，请确认路由器没有开启 AP 隔离。", rule, port)
    } else if out.contains("退出码 1") || out.contains(zh("退出码 1")) || out.contains("canceled") || out.contains("取消") {
        zfmt!("未获得管理员授权，未修改防火墙。可右键以管理员身份运行 Files 后重试。\n{out}", out)
    } else {
        zfmt!("放行结果：\n{out}", out)
    }
}

// ---------------------------------------------------------------- advanced ADB toolkit

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

static ADB_SAVE_DIR: OnceLock<Mutex<String>> = OnceLock::new();

fn adb_save_dir_cell() -> &'static Mutex<String> {
    ADB_SAVE_DIR.get_or_init(|| Mutex::new(String::new()))
}

/// Sets the user-configured directory used by screenshots, screen recordings, exported logs, crash zips and
/// default pull targets. Empty restores the per-kind Pictures/Video/Desktop `FilesADB` folders.
pub(crate) fn set_adb_save_dir(dir: &str) {
    if let Ok(mut d) = adb_save_dir_cell().lock() {
        *d = dir.trim().to_string();
    }
}

fn custom_save_dir() -> Option<PathBuf> {
    let dir = adb_save_dir_cell().lock().ok().map(|s| s.trim().to_string()).unwrap_or_default();
    if dir.is_empty() {
        None
    } else {
        Some(PathBuf::from(dir))
    }
}

fn out_folder(kind: &str) -> PathBuf {
    if let Some(dir) = custom_save_dir() {
        let _ = std::fs::create_dir_all(&dir);
        return dir;
    }
    let base = match kind {
        "pictures" => dirs::picture_dir(),
        "videos" => dirs::video_dir(),
        "downloads" => dirs::download_dir(),
        "desktop" => dirs::desktop_dir(),
        _ => None,
    }
    .or_else(dirs::home_dir)
    .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("FilesADB");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn tail_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].join("\n")
}

/// Lists third-party apps installed on the phone.
pub(crate) fn adb_app_list() -> String {
    if resolved_serial().is_none() {
        return zh("没有已连接的安卓设备：请先完成无线调试配对/连接").to_string();
    }
    let out = adb_dev(&["shell", "pm", "list", "packages", "-3"], None);
    let mut apps = Vec::new();
    for line in out.lines() {
        let line = line.trim();
        if let Some(pkg) = line.strip_prefix("package:") {
            if !pkg.is_empty() {
                apps.push(pkg.to_string());
            }
        }
    }
    if apps.is_empty() {
        return zfmt!("没有读取到第三方应用。原始输出：\n{out}", out);
    }
    apps.sort();
    zfmt!("已安装第三方应用（{} 个）：\n{}", apps.len(), apps.join("\n"))
}

/// action: force-stop / clear / uninstall.
pub(crate) fn adb_app_action(package: &str, action: &str) -> String {
    let package = package.trim();
    if package.is_empty() {
        return zh("请先填写应用包名（可点「应用列表」查看）").to_string();
    }
    if resolved_serial().is_none() {
        return zh("没有已连接的安卓设备：请先完成无线调试配对/连接").to_string();
    }
    match action {
        "force-stop" => format!("$ adb shell am force-stop {package}\n{}", adb_dev(&["shell", "am", "force-stop", package], None)),
        "clear" => format!("$ adb shell pm clear {package}\n{}", adb_dev(&["shell", "pm", "clear", package], None)),
        "uninstall" => format!("$ adb uninstall {package}\n{}", adb_dev(&["uninstall", package], None)),
        _ => zh("未知应用操作").to_string(),
    }
}

/// Collects basic hardware/software/battery/storage/screen info of the target device.
pub(crate) fn adb_device_info() -> String {
    if resolved_serial().is_none() {
        return zh("没有已连接的安卓设备：请先完成无线调试配对/连接").to_string();
    }
    let mut out = String::new();
    let props: &[(&str, &str)] = &[
        (zh("厂商"), "ro.product.manufacturer"),
        (zh("型号"), "ro.product.model"),
        (zh("设备名"), "ro.product.device"),
        (zh("Android 版本"), "ro.build.version.release"),
        ("SDK", "ro.build.version.sdk"),
        (zh("序列号"), "ro.serialno"),
        ("ABI", "ro.product.cpu.abi"),
    ];
    for (label, key) in props {
        let v = adb_dev(&["shell", "getprop", key], None);
        out.push_str(&format!("{label}: {}\n", v.trim()));
    }
    let battery = adb_dev(&["shell", "dumpsys battery | grep -E 'level|status|temperature'"], None);
    out.push_str(&zfmt!("电池:\n{}\n", battery.trim()));
    let storage = adb_dev(&["shell", "df -h /data | tail -n 1"], None);
    out.push_str(&zfmt!("数据分区: {}\n", storage.trim()));
    let size = adb_dev(&["shell", "wm size"], None);
    let density = adb_dev(&["shell", "wm density"], None);
    out.push_str(&zfmt!("屏幕: {} / {}\n", size.trim(), density.trim()));
    out.push_str(&zfmt!("目标设备: {}", resolved_serial().unwrap_or_default()));
    out
}

/// Takes a screenshot directly to PNG on the PC (no path escaping issues).
pub(crate) fn adb_screenshot() -> String {
    if resolved_serial().is_none() {
        return zh("没有已连接的安卓设备：请先完成无线调试配对/连接").to_string();
    }
    let mut cmd = match adb_cmd(&["exec-out", "screencap", "-p"]) {
        Ok(c) => c,
        Err(e) => return e,
    };
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    match cmd.output() {
        Ok(o) if o.status.success() => {
            if !o.stdout.starts_with(&[0x89, 0x50, 0x4e, 0x47]) {
                let err = String::from_utf8_lossy(&o.stderr);
                return zfmt!("截图失败：返回的不是 PNG 数据。\n{err}", err);
            }
            let dir = out_folder("pictures");
            let dest = dir.join(format!("screenshot-{}.png", now_ms()));
            match std::fs::write(&dest, &o.stdout) {
                Ok(_) => zfmt!("截图已保存（{} KB）：\n{}", o.stdout.len() / 1024, dest.display()),
                Err(e) => zfmt!("保存截图失败：{e}", e),
            }
        }
        Ok(o) => zfmt!("截图失败：{}", String::from_utf8_lossy(&o.stderr)),
        Err(e) => zfmt!("截图失败：{e}", e),
    }
}

pub(crate) fn adb_screenrecord_start() -> String {
    if resolved_serial().is_none() {
        return zh("没有已连接的安卓设备：请先完成无线调试配对/连接").to_string();
    }
    let mut cmd = match adb_cmd(&["shell", "screenrecord", "--time-limit", "180", "/sdcard/files-record.mp4"]) {
        Ok(c) => c,
        Err(e) => return e,
    };
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    match cmd.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            zh("已开始录屏（最长 180 秒，最长 3 分钟会自动停止）。点「停止并保存录屏」把视频拉回电脑。").to_string()
        }
        Err(e) => zfmt!("启动录屏失败：{e}", e),
    }
}

pub(crate) fn adb_screenrecord_stop() -> String {
    if resolved_serial().is_none() {
        return zh("没有已连接的安卓设备：请先完成无线调试配对/连接").to_string();
    }
    let _ = adb_dev(&["shell", "pkill", "-INT", "screenrecord"], None);
    std::thread::sleep(Duration::from_millis(1200));
    let dir = out_folder("videos");
    let dest = dir.join(format!("screenrecord-{}.mp4", now_ms()));
    let out = adb_dev(&["pull", "/sdcard/files-record.mp4", &dest.to_string_lossy()], None);
    let ok = dest.is_file();
    let mut msg = format!("$ adb pull /sdcard/files-record.mp4\n{}\n", out.trim());
    if ok {
        let kb = std::fs::metadata(&dest).map(|m| m.len() / 1024).unwrap_or(0);
        msg.push_str(&zfmt!("录屏已保存（{kb} KB）：\n{}", dest.display(), kb));
    } else {
        msg.push_str(zh("未取到录屏文件：可能还没开始录，或手机未授予录屏权限。"));
    }
    msg
}

/// Lists files under /sdcard on the phone through ADB.
pub(crate) fn adb_remote_ls(path: &str) -> String {
    if resolved_serial().is_none() {
        return zh("没有已连接的安卓设备：请先完成无线调试配对/连接").to_string();
    }
    let path = path.trim();
    let path = if path.is_empty() { "/sdcard" } else { path };
    let out = adb_dev(&["shell", "ls", "-la", path], None);
    format!("$ adb shell ls -la {path}\n{}", out.trim())
}

/// Pulls a file or folder from the phone to the PC (defaults to Downloads/FilesADB).
pub(crate) fn adb_remote_pull(remote: &str, local: &str) -> String {
    if resolved_serial().is_none() {
        return zh("没有已连接的安卓设备：请先完成无线调试配对/连接").to_string();
    }
    let remote = remote.trim().trim_matches('"');
    if remote.is_empty() {
        return zh("请先填写手机上的文件或文件夹路径（如 /sdcard/DCIM）").to_string();
    }
    let local = local.trim().trim_matches('"');
    let dest = if local.is_empty() { out_folder("downloads").to_string_lossy().into_owned() } else { local.to_string() };
    if local.is_empty() {
        if let Some(parent) = Path::new(&dest).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let out = adb_dev(&["pull", remote, &dest], None);
    format!("$ adb pull {remote} {dest}\n{}", out.trim())
}

/// Pushes a file from the PC to the phone (defaults to /sdcard/Download/).
pub(crate) fn adb_remote_push(local: &str, remote: &str) -> String {
    if resolved_serial().is_none() {
        return zh("没有已连接的安卓设备：请先完成无线调试配对/连接").to_string();
    }
    let local = local.trim().trim_matches('"');
    if local.is_empty() {
        return zh("请先填写电脑上的文件路径").to_string();
    }
    if !Path::new(local).exists() {
        return zfmt!("文件不存在：{local}", local);
    }
    let remote = remote.trim().trim_matches('"');
    let remote = if remote.is_empty() { "/sdcard/Download/" } else { remote };
    let out = adb_dev(&["push", local, remote], None);
    format!("$ adb push {local} {remote}\n{}", out.trim())
}

/// One-click crash report package: logcat (3000 lines) + device info + installed packages in a zip.
pub(crate) fn adb_collect_crash() -> String {
    if resolved_serial().is_none() {
        return zh("没有已连接的安卓设备：请先完成无线调试配对/连接").to_string();
    }
    let dir = out_folder("desktop");
    let dest = dir.join(format!("crash-report-{}.zip", now_ms()));
    let file = match std::fs::File::create(&dest) {
        Ok(f) => f,
        Err(e) => return zfmt!("创建压缩包失败：{e}", e),
    };
    let logcat = adb_dev(&["logcat", "-d", "-v", "time", "-t", "3000"], None);
    let info = adb_device_info();
    let apps = adb_app_list();
    let crash_guess = adb_dev(&["shell", "logcat -d -v time -t 3000 | grep -E 'FATAL EXCEPTION|ANR in|AndroidRuntime' | tail -n 80"], None);
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, body) in [
        ("logcat.txt", logcat.as_str()),
        ("device.txt", info.as_str()),
        ("apps.txt", apps.as_str()),
        ("crash-lines.txt", crash_guess.as_str()),
    ] {
        if zip.start_file(name, opts).is_ok() {
            let _ = zip.write_all(body.as_bytes());
        }
    }
    match zip.finish() {
        Ok(_) => zfmt!("崩溃日志已打包：\n{}\n（内含 logcat.txt / device.txt / apps.txt / crash-lines.txt）", dest.display()),
        Err(e) => zfmt!("写入压缩包失败：{e}", e),
    }
}

/// Performance snapshot: top processes, memory, resumed activity, optional gfxinfo for a package.
pub(crate) fn adb_perf(package: &str) -> String {
    if resolved_serial().is_none() {
        return zh("没有已连接的安卓设备：请先完成无线调试配对/连接").to_string();
    }
    let mut out = String::new();
    let top = adb_dev(&["shell", "top -b -n 1 | head -n 25"], None);
    out.push_str(zh("== 进程 TOP ==\n"));
    out.push_str(&top);
    let mem = adb_dev(&["shell", "cat /proc/meminfo | head -n 10"], None);
    out.push_str(zh("\n\n== 内存 ==\n"));
    out.push_str(&mem);
    let act = adb_dev(&["shell", "dumpsys activity activities | grep -E 'ResumedActivity|mFocusedApp' | head -n 5"], None);
    out.push_str(zh("\n\n== 前台 Activity ==\n"));
    out.push_str(&act);
    let pkg = package.trim();
    if !pkg.is_empty() {
        let gfx = adb_dev(&["shell", "dumpsys", "gfxinfo", pkg], None);
        let picked: Vec<&str> = gfx
            .lines()
            .filter(|l| l.contains("Total frames") || l.contains("Janky frames") || l.contains("50th percentile") || l.contains("90th percentile") || l.contains("95th percentile") || l.contains("99th percentile"))
            .collect();
        out.push_str(&zfmt!("\n\n== 渲染性能 {pkg} ==\n", pkg));
        if picked.is_empty() {
            out.push_str(zh("（没有读取到 gfxinfo；请确认包名正确且应用有绘制过界面）"));
        } else {
            out.push_str(&picked.join("\n"));
        }
    }
    tail_lines(&out, 80)
}

fn parse_two_ports(text: &str) -> Option<(String, String)> {
    let nums: Vec<&str> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .collect();
    if nums.len() >= 2 {
        Some((nums[0].to_string(), nums[1].to_string()))
    } else {
        None
    }
}

fn parse_first_port(text: &str) -> Option<String> {
    text.split(|c: char| !c.is_ascii_digit()).find(|s| !s.is_empty()).map(|s| s.to_string())
}

/// action: list / forward / reverse / remove_forward / remove_reverse. For forward/reverse ports are "PC端口 手机端口".
pub(crate) fn adb_ports(action: &str, ports: &str) -> String {
    match action {
        "list" => {
            let list = adb_dev(&["forward", "--list"], None);
            let rev = adb_dev(&["reverse", "--list"], None);
            format!("$ adb forward --list\n{}\n\n$ adb reverse --list\n{}", list.trim(), rev.trim())
        }
        "forward" => {
            let Some((a, b)) = parse_two_ports(ports) else {
                return zh("请填写两个端口，例如：8080 8080（电脑端口 手机端口）").to_string();
            };
            let la = format!("tcp:{a}");
            let lb = format!("tcp:{b}");
            format!("$ adb forward {la} {lb}\n{}", adb_dev(&["forward", &la, &lb], None))
        }
        "reverse" => {
            let Some((a, b)) = parse_two_ports(ports) else {
                return zh("请填写两个端口，例如：8080 8080（手机端口 电脑端口）").to_string();
            };
            let la = format!("tcp:{a}");
            let lb = format!("tcp:{b}");
            format!("$ adb reverse {la} {lb}\n{}", adb_dev(&["reverse", &la, &lb], None))
        }
        "remove_forward" => {
            let Some(a) = parse_first_port(ports) else { return zh("请填写要删除的电脑端口（取输入里的第一个数字）").to_string() };
            let la = format!("tcp:{a}");
            format!("$ adb forward --remove {la}\n{}", adb_dev(&["forward", "--remove", &la], None))
        }
        "remove_reverse" => {
            let Some(a) = parse_first_port(ports) else { return zh("请填写要删除的手机端口（取输入里的第一个数字）").to_string() };
            let la = format!("tcp:{a}");
            format!("$ adb reverse --remove {la}\n{}", adb_dev(&["reverse", "--remove", &la], None))
        }
        _ => zh("未知端口操作").to_string(),
    }
}

// ---------------------------------------------------------------- saved command favorites

#[derive(Clone)]
pub(crate) struct AdbFavorite {
    pub name: String,
    pub command: String,
}

fn favorites_path() -> PathBuf {
    data_dir().join("adb_favorites.json")
}

pub(crate) fn adb_favorites() -> Vec<AdbFavorite> {
    let Ok(text) = std::fs::read_to_string(favorites_path()) else { return Vec::new() };
    let Ok(arr) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    arr.as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|o| {
                    Some(AdbFavorite {
                        name: o.get("name")?.as_str()?.to_string(),
                        command: o.get("command")?.as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn write_favorites(list: &[AdbFavorite]) -> Result<(), String> {
    let _ = std::fs::create_dir_all(data_dir());
    let arr: Vec<serde_json::Value> = list
        .iter()
        .map(|f| serde_json::json!({ "name": f.name, "command": f.command }))
        .collect();
    let text = serde_json::to_string_pretty(&arr).map_err(|e| e.to_string())?;
    std::fs::write(favorites_path(), text).map_err(|e| e.to_string())
}

pub(crate) fn adb_favorite_save(name: &str, command: &str) -> String {
    let name = name.trim();
    let command = command.trim();
    if command.is_empty() {
        return zh("请先填写要收藏的 adb 命令").to_string();
    }
    let name = if name.is_empty() { command.chars().take(22).collect::<String>() } else { name.to_string() };
    let mut list = adb_favorites();
    if let Some(item) = list.iter_mut().find(|f| f.name == name) {
        item.command = command.to_string();
    } else {
        list.push(AdbFavorite { name: name.clone(), command: command.to_string() });
    }
    match write_favorites(&list) {
        Ok(_) => zfmt!("已收藏命令「{name}」", name),
        Err(e) => zfmt!("保存收藏失败：{e}", e),
    }
}

pub(crate) fn adb_favorite_delete(name: &str) -> String {
    let mut list = adb_favorites();
    let before = list.len();
    list.retain(|f| f.name != name);
    if list.len() == before {
        return zfmt!("没有找到收藏「{name}」", name);
    }
    match write_favorites(&list) {
        Ok(_) => zfmt!("已删除收藏「{name}」", name),
        Err(e) => zfmt!("删除收藏失败：{e}", e),
    }
}

// ---------------------------------------------------------------- live logcat stream

pub(crate) struct LogcatStream {
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    filter: Arc<Mutex<String>>,
    buffer: Arc<Mutex<String>>,
    child: Arc<Mutex<Option<std::process::Child>>>,
}

impl LogcatStream {
    pub(crate) fn snapshot(&self) -> String {
        self.buffer.lock().map(|b| b.clone()).unwrap_or_default()
    }
    pub(crate) fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }
    pub(crate) fn set_filter(&self, filter: String) {
        if let Ok(mut f) = self.filter.lock() {
            *f = filter.trim().to_string();
        }
    }
    pub(crate) fn clear(&self) {
        if let Ok(mut b) = self.buffer.lock() {
            b.clear();
        }
    }
    pub(crate) fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut slot) = self.child.lock() {
            if let Some(mut c) = slot.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
    pub(crate) fn export(&self) -> String {
        let text = self.snapshot();
        if text.trim().is_empty() {
            return zh("当前还没有日志内容可导出").to_string();
        }
        let dir = out_folder("desktop");
        let dest = dir.join(format!("logcat-{}.txt", now_ms()));
        match std::fs::write(&dest, text) {
            Ok(_) => zfmt!("日志已导出：\n{}", dest.display()),
            Err(e) => zfmt!("导出日志失败：{e}", e),
        }
    }
}

pub(crate) fn logcat_start(filter: String) -> Result<Arc<LogcatStream>, String> {
    if resolved_serial().is_none() {
        return Err(zh("没有已连接的安卓设备：请先完成无线调试配对/连接").to_string());
    }
    let mut cmd = adb_cmd(&["logcat", "-v", "time"])?;
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| zfmt!("启动 logcat 失败：{e}", e))?;
    let stdout = child.stdout.take().ok_or_else(|| zh("无法读取 logcat 输出").to_string())?;
    let stream = Arc::new(LogcatStream {
        stop: Arc::new(AtomicBool::new(false)),
        paused: Arc::new(AtomicBool::new(false)),
        filter: Arc::new(Mutex::new(filter.trim().to_string())),
        buffer: Arc::new(Mutex::new(String::new())),
        child: Arc::new(Mutex::new(Some(child))),
    });
    let stop = stream.stop.clone();
    let paused = stream.paused.clone();
    let filter = stream.filter.clone();
    let buffer = stream.buffer.clone();
    let child_slot = stream.child.clone();
    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if paused.load(Ordering::Relaxed) {
                continue;
            }
            let f = filter.lock().map(|s| s.clone()).unwrap_or_default();
            if !f.is_empty() && !line.to_lowercase().contains(&f.to_lowercase()) {
                continue;
            }
            if let Ok(mut b) = buffer.lock() {
                b.push_str(&line);
                b.push('\n');
                if b.len() > 300_000 {
                    let cut = b.len().saturating_sub(250_000);
                    let idx = b.char_indices().find(|(i, _)| *i >= cut).map(|(i, _)| i).unwrap_or(0);
                    b.drain(..idx);
                }
            }
        }
        // Clear the child if the stream ended on its own.
        if let Ok(mut g) = child_slot.lock() {
            if let Some(mut c) = g.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    });
    Ok(stream)
}

// ---------------------------------------------------------------- scrcpy

fn find_scrcpy() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("scrcpy").join("scrcpy.exe"));
            candidates.push(dir.join("scrcpy.exe"));
            if let Some(up) = dir.parent() {
                candidates.push(up.join("scrcpy").join("scrcpy.exe"));
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("scrcpy").join("scrcpy.exe"));
    }
    if let Some(local) = dirs::data_local_dir() {
        candidates.push(local.join("Files").join("scrcpy").join("scrcpy.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Launches the bundled scrcpy mirror window for the selected device.
pub(crate) fn adb_start_scrcpy() -> String {
    let Some(exe) = find_scrcpy() else {
        return zh("未找到内置 scrcpy。请使用安装版/便携版（内含 scrcpy 文件夹），或把 scrcpy-win64 解压到程序目录下的 scrcpy 文件夹后重试。").to_string();
    };
    let mut cmd = Command::new(&exe);
    if let Some(serial) = resolved_serial() {
        cmd.arg("-s").arg(serial);
    }
    cmd.arg("--window-title").arg(zh("Files 手机投屏"));
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // scrcpy.exe is a console executable: without CREATE_NO_WINDOW Windows opens an extra black console
    // window beside the mirror window. Suppress only that console; SDL still creates the mirror window.
    hidden(&mut cmd);
    match cmd.spawn() {
        Ok(mut child) => {
            let pid = child.id();
            #[cfg(windows)]
            {
                let adb_run: crate::scrcpy_text::AdbRun = std::sync::Arc::new(|args: &str| {
                    let parts: Vec<&str> = args.split_whitespace().collect();
                    adb_dev(&parts, None)
                });
                crate::scrcpy_text::install(pid, adb_run);
            }
            std::thread::spawn(move || {
                let _ = child.wait();
                #[cfg(windows)]
                crate::scrcpy_text::remove_for_pid(pid);
            });
            zfmt!(
                "已启动 scrcpy 投屏：{}\nAlt + 鼠标左键拖动可选中手机文字，松手自动复制到电脑剪贴板；投屏窗口里 Ctrl+V 可把电脑剪贴板文字粘贴到手机当前输入框（普通拖动仍是触控滑动）。",
                exe.display()
            )
        }
        Err(e) => zfmt!("启动 scrcpy 失败：{e}", e),
    }
}
