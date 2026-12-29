//! 无线调试：闪传连接自检（本机监听、局域网地址、Windows 防火墙规则）+ Android ADB 无线调试辅助
//! （配对、连接、设备列表、安装 APK、抓取 logcat），全部调用系统自带工具或 PATH 里的 adb。

use std::io::{Read as _, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

const RULE_NAME: &str = "Files 闪传";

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
        Err(e) => return format!("无法启动命令：{e}"),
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
                format!("（无输出，退出码 {}）", out.status.code().unwrap_or(-1))
            } else {
                s
            }
        }
        Err(e) => format!("命令执行失败：{e}"),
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
    let resp = agent.get(url).call().map_err(|e| format!("无法连接 Google 下载服务器：{e}"))?;
    let status = resp.status().as_u16();
    if status != 200 {
        return Err(format!("下载返回 HTTP {status}"));
    }
    let mut bytes = Vec::new();
    resp.into_body().into_reader().take(64 * 1024 * 1024).read_to_end(&mut bytes).map_err(|e| format!("下载中断：{e}"))?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("下载包损坏：{e}"))?;
    let dir = dest.parent().ok_or_else(|| "无效的 adb 安装目录".to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| format!("无法创建目录 {}：{e}", dir.display()))?;
    let mut found = false;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|e| format!("解压失败：{e}"))?;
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
        let mut out = std::fs::File::create(&out_path).map_err(|e| format!("写入 {} 失败：{e}", out_path.display()))?;
        std::io::copy(&mut file, &mut out).map_err(|e| format!("写入 {} 失败：{e}", out_path.display()))?;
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
        return Err("下载包内没有找到 adb".to_string());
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
            return format!(
                "未找到 adb，自动下载也失败：{e}\n请检查网络后重试；也可以手动设置环境变量 ADB_PATH 指向 adb.exe，或安装 Android Platform Tools 后重新打开 Files。"
            );
        }
    };
    let mut cmd = Command::new(&bin);
    cmd.args(args);
    hidden(&mut cmd);
    let out = run(cmd, stdin_text);
    if out.starts_with("无法启动命令") {
        return format!("{out}\n无法运行 adb：{}", bin.display());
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
        return "请先填写手机的 IP:端口（在手机「开发者选项 → 无线调试」页面查看）".to_string();
    }
    format!("$ adb connect {addr}\n{}", adb(&["connect", addr], None))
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
            if services.starts_with("未找到 adb") || services.contains("无法启动命令") || services.contains("无法运行 adb") {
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
        log.push_str("已自动重启 adb server 重试（adb mDNS 无结果时）\n");
    }
    log.push_str(&format!("$ adb mdns services\n{adb_log}\n"));
    log.push_str(if hit.is_some() {
        "Files 内置 mDNS 发现：已找到服务\n"
    } else {
        "Files 内置 mDNS 发现：未发现服务\n"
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
        return "请先输入手机「无线调试 → 使用配对码配对设备」里显示的 6 位配对码".to_string();
    }
    let (pairing, log) = discover_target("_adb-tls-pairing", Duration::from_secs(10));
    let Some(pair_addr) = pairing else {
        if log.starts_with("未找到 adb") {
            return log;
        }
        return format!(
            "没有自动发现正在配对中的手机。请确认：\n1) 手机和电脑连同一个 Wi‑Fi；\n2) 手机停留在「无线调试 → 使用配对码配对设备」弹窗页面；\n3) Windows 防火墙未拦截 mDNS（UDP 5353），路由器未开启 AP 隔离。\n\n{log}"
        );
    };
    let pair_out = adb(&["pair", &pair_addr], Some(code));
    let mut out = format!("$ adb pair {pair_addr}（自动发现）\n{pair_out}");
    if !pair_out.to_lowercase().contains("successfully paired") {
        out.push_str("\n配对未成功：请确认手机上的 6 位配对码正确且未过期（关闭配对弹窗后配对码会失效）。");
        return out;
    }
    std::thread::sleep(Duration::from_millis(600));
    let (connect, log2) = discover_target("_adb-tls-connect", Duration::from_secs(10));
    match connect {
        Some(addr) => {
            out.push_str(&format!("\n\n$ adb connect {addr}（自动发现）\n{}", adb(&["connect", &addr], None)));
        }
        None => {
            out.push_str(&format!(
                "\n\n已配对，但暂未发现可连接的调试服务；请关闭配对弹窗、回到无线调试主页面后点「连接手机」。\n{log2}"
            ));
        }
    }
    out
}

/// 已配对过的手机：自动通过 mDNS 找到无线调试连接地址并连接。
pub(crate) fn adb_connect_auto() -> String {
    let (connect, log) = discover_target("_adb-tls-connect", Duration::from_secs(8));
    let Some(addr) = connect else {
        if log.starts_with("未找到 adb") {
            return log;
        }
        return format!(
            "没有自动发现已开启无线调试的手机。请确认手机和电脑在同一 Wi‑Fi，且手机停留在「开发者选项 → 无线调试」页面。\n\n{log}"
        );
    };
    format!("$ adb connect {addr}（自动发现）\n{}", adb(&["connect", &addr], None))
}

pub(crate) fn adb_disconnect() -> String {
    format!("$ adb disconnect\n{}", adb(&["disconnect"], None))
}

pub(crate) fn adb_install(path: &str) -> String {
    let path = path.trim().trim_matches('"');
    if path.is_empty() {
        return "请先填写 APK 文件路径".to_string();
    }
    if !std::path::Path::new(path).exists() {
        return format!("APK 文件不存在：{path}");
    }
    format!("$ adb install -r {path}\n{}", adb(&["install", "-r", path], None))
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
        return Err("命令里的引号没有闭合".to_string());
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
        return "请输入 adb 命令，例如：devices -l、mdns services、shell getprop ro.product.model".to_string();
    }
    let mut args = match split_adb_args(trimmed) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if args.first().is_some_and(|a| a.eq_ignore_ascii_case("adb")) {
        args.remove(0);
    }
    if args.is_empty() {
        return "请输入 adb 后面要执行的命令，例如：devices -l".to_string();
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
    cmd.args(["advfirewall", "firewall", "show", "rule", &format!("name={RULE_NAME}")]);
    hidden(&mut cmd);
    let out = run(cmd, None);
    !out.contains("没有与指定标准相匹配的规则") && !out.to_ascii_lowercase().contains("no rules match") && !out.starts_with("无法启动命令") && !out.contains("退出码 1")
}

/// 闪传连接自检：本机监听、局域网地址、防火墙规则、ADB 是否可用。
pub(crate) fn diagnose(url: &str, port: u16, running: bool) -> String {
    let mut lines = Vec::new();
    lines.push(format!("① 闪传服务：{}", if running { format!("已启动  {url}") } else { "未启动（请先打开顶部开关或检查提示）".to_string() }));
    if port > 0 {
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        let ok = TcpStream::connect_timeout(&addr, Duration::from_millis(600)).is_ok();
        lines.push(format!("② 本机端口 {port}：{}", if ok { "监听正常，本机可连通" } else { "无法连通（端口未监听或被拦截）" }));
        if let Some(ip) = local_ipv4() {
            let lan_ok = TcpStream::connect_timeout(&SocketAddr::new(ip.parse().unwrap(), port), Duration::from_millis(800)).is_ok();
            lines.push(format!("③ 局域网地址：{ip}  →  {ip}:{port} {}", if lan_ok { "可连通（请让手机连同一个 Wi‑Fi 后访问）" } else { "本机不可达，检查是否被防火墙拦截" }));
        } else {
            lines.push("③ 局域网地址：未检测到可用 IPv4（请确认已连 Wi‑Fi 或网线）".to_string());
        }
    }
    let fw = firewall_rule_present();
    lines.push(format!("④ Windows 防火墙：{}", if fw { format!("已存在放行规则「{RULE_NAME}」") } else { format!("未检测到「{RULE_NAME}」放行规则；如果手机打不开地址，点右侧「放行防火墙端口」") }));
    let ver = adb_version();
    if ver.starts_with("无法启动命令") || ver.contains("无法启动命令") || ver.starts_with("未找到 adb") || ver.contains("无法运行 adb") {
        lines.push("⑤ ADB 无线调试：未找到 adb（不影响闪传；点「配对」时会自动下载官方 Platform Tools，失败时检查网络或手动设置 ADB_PATH）".to_string());
    } else {
        let first = ver.lines().next().unwrap_or("").trim().to_string();
        lines.push(format!("⑤ ADB 无线调试：可用（{first}）"));
    }
    lines.join("\n")
}

/// 用 UAC 提权添加 Windows 入站放行规则（TCP 指定端口）。
pub(crate) fn allow_firewall(port: u16) -> String {
    if port == 0 {
        return "闪传服务尚未启动，无法确定端口".to_string();
    }
    let inner = format!(
        "New-NetFirewallRule -DisplayName '{RULE_NAME}' -Direction Inbound -Protocol TCP -LocalPort {port} -Action Allow -Profile Any -Force | Out-Null"
    );
    let script = format!(
        "$p = Start-Process powershell -Verb RunAs -Wait -PassThru -ArgumentList '-NoProfile','-Command',\"{inner}\"; if ($null -eq $p) {{ exit 1 }}; exit $p.ExitCode"
    );
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]);
    let out = run(cmd, None);
    if out.contains("退出码 0") || out.trim().is_empty() {
        format!("已添加入站放行规则「{RULE_NAME}」TCP {port}（若已存在会覆盖更新）。如手机仍打不开，请确认路由器没有开启 AP 隔离。")
    } else if out.contains("退出码 1") || out.contains("canceled") || out.contains("取消") {
        format!("未获得管理员授权，未修改防火墙。可右键以管理员身份运行 Files 后重试。\n{out}")
    } else {
        format!("放行结果：\n{out}")
    }
}