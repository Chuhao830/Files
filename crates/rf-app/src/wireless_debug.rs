//! 无线调试：闪传连接自检（本机监听、局域网地址、Windows 防火墙规则）+ Android ADB 无线调试辅助
//! （配对、连接、设备列表、安装 APK、抓取 logcat），全部调用系统自带工具或 PATH 里的 adb。

use std::io::Write;
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::process::{Command, Stdio};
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

fn adb_bin() -> String {
    if let Ok(path) = std::env::var("ADB_PATH") {
        if !path.trim().is_empty() {
            return path;
        }
    }
    for key in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(root) = std::env::var(key) {
            let p = std::path::Path::new(&root).join("platform-tools").join(if cfg!(windows) { "adb.exe" } else { "adb" });
            if p.exists() {
                return p.to_string_lossy().into_owned();
            }
        }
    }
    "adb".to_string()
}

fn adb(args: &[&str], stdin_text: Option<&str>) -> String {
    let mut cmd = Command::new(adb_bin());
    cmd.args(args);
    hidden(&mut cmd);
    let out = run(cmd, stdin_text);
    if out.starts_with("无法启动命令") {
        return format!("{out}\n未找到 adb：请安装 Android Platform Tools，把 platform-tools 加入 PATH，或设置环境变量 ANDROID_HOME。");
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

pub(crate) fn adb_pair(addr: &str, code: &str) -> String {
    let addr = addr.trim();
    let code = code.trim();
    if addr.is_empty() || code.is_empty() {
        return "请填写手机的「IP:端口」和 6 位配对码（都在手机「无线调试 → 使用配对码配对设备」里）".to_string();
    }
    format!("$ adb pair {addr}\n{}", adb(&["pair", addr], Some(code)))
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
    if ver.starts_with("无法启动命令") || ver.contains("无法启动命令") {
        lines.push("⑤ ADB 无线调试：未找到 adb（不影响闪传；要用无线调试请安装 Android Platform Tools 并加入 PATH）".to_string());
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