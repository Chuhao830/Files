//! Client used by the PC to talk to the Android companion app's HTTP server (pairing token, remote board and files).

use std::fs::File;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

use super::{FsEntry, FsListing, TrustedDevice};

fn endpoint(device: &TrustedDevice) -> Result<(String, u16), String> {
    let host = device.host.as_deref().filter(|h| !h.trim().is_empty()).ok_or_else(|| "这台手机还没有局域网地址，请让手机打开 Files 闪传 App".to_string())?;
    let port = device.recv_port.ok_or_else(|| "手机端还没有开启服务，请打开最新版 Files 闪传 App".to_string())?;
    Ok((host.to_string(), port))
}

fn encode_path(path: &str) -> String {
    let mut out = String::new();
    for b in path.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~' | b'/' | b'\\' | b':') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn http(device: &TrustedDevice, method: &str, path: &str, content_type: Option<&str>, body: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let (host, port) = endpoint(device)?;
    let addr = (host.as_str(), port).to_socket_addrs().map_err(|e| format!("找不到手机地址：{e}"))?.next().ok_or_else(|| "找不到手机地址".to_string())?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(10)).map_err(|e| format!("连接不到手机：{e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(120)));
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\n", device.token, body.len());
    if let Some(ct) = content_type {
        head.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).map_err(|e| format!("发送失败：{e}"))?;
    if !body.is_empty() {
        stream.write_all(body).map_err(|e| format!("发送失败：{e}"))?;
    }
    let mut out = Vec::new();
    stream.read_to_end(&mut out).map_err(|e| format!("读取手机回应失败：{e}"))?;
    let split = out.windows(4).position(|w| w == b"\r\n\r\n").ok_or_else(|| "手机回应无效".to_string())?;
    let head = String::from_utf8_lossy(&out[..split]);
    let status = head.lines().next().and_then(|l| l.split_whitespace().nth(1)).and_then(|s| s.parse::<u16>().ok()).ok_or_else(|| "手机回应无效".to_string())?;
    Ok((status, out[split + 4..].to_vec()))
}

fn json_or_error(status: u16, body: &[u8], what: &str) -> Result<serde_json::Value, String> {
    if status == 401 {
        return Err("手机已取消信任这台电脑，请在手机上重新配对".into());
    }
    if status != 200 {
        return Err(format!("{what}失败（{status}）{}", String::from_utf8_lossy(body).trim()));
    }
    serde_json::from_slice::<serde_json::Value>(body).map_err(|e| format!("{what}回应无效：{e}"))
}

/// Reads the shared whiteboard on the phone.
pub fn board_get(device: &TrustedDevice) -> Result<super::Board, String> {
    let (status, body) = http(device, "GET", "/api/board", None, &[])?;
    let v = json_or_error(status, &body, "读取白板")?;
    serde_json::from_value(v).map_err(|e| format!("白板数据无效：{e}"))
}

/// Replaces the shared whiteboard text on the phone with "电脑" as the author.
pub fn board_set(device: &TrustedDevice, text: &str) -> Result<super::Board, String> {
    let body = serde_json::json!({"text": text}).to_string();
    let (status, body) = http(device, "PUT", "/api/board", Some("application/json"), body.as_bytes())?;
    let v = json_or_error(status, &body, "更新白板")?;
    serde_json::from_value(v).map_err(|e| format!("白板数据无效：{e}"))
}

/// Lists a remote folder. An empty `path` lists the shared roots.
pub fn fs_list(device: &TrustedDevice, path: &str, show_hidden: bool) -> Result<FsListing, String> {
    let hidden = if show_hidden { "&show_hidden=1" } else { "" };
    let url = if path.is_empty() { format!("/api/fs/list?show_hidden={}", if show_hidden { 1 } else { 0 }) } else { format!("/api/fs/list?path={}{hidden}", encode_path(path)) };
    let (status, body) = http(device, "GET", &url, None, &[])?;
    let v = json_or_error(status, &body, "列出文件夹")?;
    serde_json::from_value(v).map_err(|e| format!("文件夹数据无效：{e}"))
}

/// Lists the shared roots on the phone.
pub fn fs_roots(device: &TrustedDevice) -> Result<Vec<FsEntry>, String> {
    let (status, body) = http(device, "GET", "/api/fs/roots", None, &[])?;
    let v = json_or_error(status, &body, "读取手机目录")?;
    serde_json::from_value(v.get("roots").cloned().unwrap_or_else(|| serde_json::json!([]))).map_err(|e| format!("目录数据无效：{e}"))
}

/// Copies or moves paths into a folder on the phone.
pub fn fs_transfer(device: &TrustedDevice, paths: &[String], to_dir: &str, cut: bool) -> Result<(), String> {
    let body = serde_json::json!({"paths": paths, "to_dir": to_dir, "cut": cut}).to_string();
    let (status, body) = http(device, "POST", "/api/fs/transfer", Some("application/json"), body.as_bytes())?;
    let v = json_or_error(status, &body, "粘贴文件")?;
    if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
        Ok(())
    } else {
        Err("有文件没能粘贴（可能目标文件夹不允许写入）".into())
    }
}

/// Creates a new folder inside `dir` on the phone.
pub fn fs_mkdir(device: &TrustedDevice, dir: &str, name: &str) -> Result<(), String> {
    let body = serde_json::json!({"dir": dir, "name": name}).to_string();
    let (status, body) = http(device, "POST", "/api/fs/mkdir", Some("application/json"), body.as_bytes())?;
    json_or_error(status, &body, "新建文件夹").map(|_| ())
}

/// Renames one path on the phone; `name` is the new leaf name (not a full path).
pub fn fs_rename(device: &TrustedDevice, path: &str, name: &str) -> Result<(), String> {
    let body = serde_json::json!({"path": path, "name": name}).to_string();
    let (status, body) = http(device, "POST", "/api/fs/rename", Some("application/json"), body.as_bytes())?;
    json_or_error(status, &body, "重命名").map(|_| ())
}

/// Searches names under `dir` on the phone (empty `dir` searches the shared roots).
pub fn fs_search(device: &TrustedDevice, dir: &str, q: &str, show_hidden: bool) -> Result<FsListing, String> {
    let url = format!("/api/fs/search?path={}&q={}&show_hidden={}", encode_path(dir), encode_path(q), if show_hidden { 1 } else { 0 });
    let (status, body) = http(device, "GET", &url, None, &[])?;
    let v = json_or_error(status, &body, "搜索文件")?;
    serde_json::from_value(v).map_err(|e| format!("搜索结果无效：{e}"))
}

/// Deletes paths on the phone.
pub fn fs_delete(device: &TrustedDevice, paths: &[String]) -> Result<(), String> {
    let body = serde_json::json!({"paths": paths}).to_string();
    let (status, body) = http(device, "POST", "/api/fs/delete", Some("application/json"), body.as_bytes())?;
    let v = json_or_error(status, &body, "删除文件")?;
    if v.get("failed").and_then(|x| x.as_array()).is_some_and(|a| !a.is_empty()) {
        Err("有文件没能删除".into())
    } else {
        Ok(())
    }
}

/// Streams one remote file to a local path (used by "下载到电脑"). Reads the socket straight to disk so large files are
/// never held in memory.
pub fn get_to_file(device: &TrustedDevice, remote_path: &str, local: &Path) -> Result<u64, String> {
    let (host, port) = endpoint(device)?;
    let addr = (host.as_str(), port).to_socket_addrs().map_err(|e| format!("找不到手机地址：{e}"))?.next().ok_or_else(|| "找不到手机地址".to_string())?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(10)).map_err(|e| format!("连接不到手机：{e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(300)));
    let url = format!("/api/fs/download?path={}", encode_path(remote_path));
    let head = format!("GET {url} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\nAuthorization: Bearer {}\r\n\r\n", device.token);
    stream.write_all(head.as_bytes()).map_err(|e| format!("发送失败：{e}"))?;
    let mut pre = Vec::new();
    let mut tmp = [0u8; 8192];
    let split;
    loop {
        let n = stream.read(&mut tmp).map_err(|e| format!("读取手机回应失败：{e}"))?;
        if n == 0 {
            return Err("手机没有回应".into());
        }
        pre.extend_from_slice(&tmp[..n]);
        if let Some(pos) = pre.windows(4).position(|w| w == b"\r\n\r\n") {
            split = pos;
            break;
        }
        if pre.len() > 64 * 1024 {
            return Err("手机回应头过大".into());
        }
    }
    let head = String::from_utf8_lossy(&pre[..split]).into_owned();
    let status = head.lines().next().and_then(|l| l.split_whitespace().nth(1)).and_then(|s| s.parse::<u16>().ok()).unwrap_or(0);
    if status == 401 {
        return Err("手机已取消信任这台电脑，请在手机上重新配对".into());
    }
    if status != 200 {
        return Err(format!("下载失败（{status}）"));
    }
    if let Some(parent) = local.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut file = File::create(local).map_err(|e| format!("无法写入本地文件：{e}"))?;
    let rest = &pre[split + 4..];
    file.write_all(rest).map_err(|e| format!("写入失败：{e}"))?;
    let mut total = rest.len() as u64;
    loop {
        let n = stream.read(&mut tmp).map_err(|e| format!("下载中断：{e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&tmp[..n]).map_err(|e| format!("写入失败：{e}"))?;
        total += n as u64;
    }
    Ok(total)
}
