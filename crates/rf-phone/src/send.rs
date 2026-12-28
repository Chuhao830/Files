//! Sends a file from the PC to the Android companion app's receive server (`/api/recv/...`).
//! Plain TCP/HTTP: each chunk is a 4 MiB PUT, and the phone appends it to its temp file at the offset in the query.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

use super::TrustedDevice;

const CHUNK: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendOutcome {
    Done { path: String },
    Paused,
}

fn request(host: &str, port: u16, method: &str, path: &str, token: Option<&str>, content_type: Option<&str>, body: &[u8]) -> Result<(u16, String), String> {
    let addr = (host, port).to_socket_addrs().map_err(|e| format!("找不到手机地址：{e}"))?.next().ok_or_else(|| "找不到手机地址".to_string())?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(10)).map_err(|e| format!("连接不到手机：{e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(120)));
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
    if let Some(t) = token {
        head.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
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
    let text = String::from_utf8_lossy(&out[split + 4..]).into_owned();
    Ok((status, text))
}

/// Sends one file. `rel` is the folder path (relative to the phone's 闪传 folder) to keep for folders; empty for a single file.
/// `should_continue` is polled between chunks: when it returns false the transfer is aborted and `Paused` is returned.
pub fn send_file(
    device: &TrustedDevice,
    file: &Path,
    rel: &str,
    should_continue: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<SendOutcome, String> {
    send_file_inner(device, file, rel, None, should_continue, progress)
}

/// Sends one file into an absolute folder on the phone (used by the remote browser's paste). The phone only accepts
/// folders inside its shared storage root.
pub fn send_file_into(
    device: &TrustedDevice,
    file: &Path,
    dest_dir: &str,
    should_continue: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<SendOutcome, String> {
    send_file_inner(device, file, "", Some(dest_dir), should_continue, progress)
}

fn send_file_inner(
    device: &TrustedDevice,
    file: &Path,
    rel: &str,
    dest_dir: Option<&str>,
    should_continue: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<SendOutcome, String> {
    let host = device.host.as_deref().filter(|h| !h.trim().is_empty()).ok_or_else(|| "还没有这台手机的局域网地址，请让手机打开一次 Files 闪传 App".to_string())?;
    let port = device.recv_port.ok_or_else(|| "手机端还没有开启接收服务，请在手机上打开最新版 Files 闪传 App".to_string())?;
    let meta = std::fs::metadata(file).map_err(|e| format!("无法读取文件：{e}"))?;
    if !meta.is_file() {
        return Err("只能发送文件".into());
    }
    let size = meta.len();
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or_else(|| "文件名无效".to_string())?;
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
    let mut start = serde_json::json!({"name": name, "size": size, "mtime": mtime, "rel": rel});
    if let Some(dir) = dest_dir {
        start["dest_dir"] = serde_json::Value::String(dir.to_string());
    }
    let start_body = start.to_string();
    let (status, text) = request(host, port, "POST", "/api/recv/start", Some(&device.token), Some("application/json"), start_body.as_bytes())?;
    if status == 401 {
        return Err("手机已取消信任这台电脑，请在手机上重新配对".into());
    }
    if status != 200 {
        return Err(format!("手机拒绝接收（{status}）{}", text.trim()));
    }
    let id = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v.get("id").and_then(|x| x.as_str()).map(str::to_string)).ok_or_else(|| "手机回应缺少传输编号".to_string())?;
    let abort = |id: &str| {
        let _ = request(host, port, "POST", &format!("/api/recv/{id}/abort"), Some(&device.token), None, &[]);
    };
    let mut file_read = File::open(file).map_err(|e| format!("无法打开文件：{e}"))?;
    let mut offset = 0u64;
    progress(0, size);
    while offset < size {
        if !should_continue() {
            abort(&id);
            return Ok(SendOutcome::Paused);
        }
        let want = (size - offset).min(CHUNK) as usize;
        let mut buf = vec![0u8; want];
        file_read.seek(SeekFrom::Start(offset)).map_err(|e| format!("读取文件失败：{e}"))?;
        let mut got = 0usize;
        while got < want {
            let n = file_read.read(&mut buf[got..]).map_err(|e| format!("读取文件失败：{e}"))?;
            if n == 0 {
                break;
            }
            got += n;
        }
        if got == 0 {
            abort(&id);
            return Err("文件读取中断".into());
        }
        buf.truncate(got);
        let (status, text) = request(host, port, "PUT", &format!("/api/recv/{id}?offset={offset}"), Some(&device.token), Some("application/octet-stream"), &buf)?;
        if status == 401 {
            abort(&id);
            return Err("手机已取消信任这台电脑，请在手机上重新配对".into());
        }
        if status == 409 {
            let received = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v.get("received").and_then(|x| x.as_u64())).unwrap_or(offset);
            if received == offset {
                abort(&id);
                return Err("手机分片位置不一致".into());
            }
            offset = received;
            progress(offset, size);
            continue;
        }
        if status != 200 {
            abort(&id);
            return Err(format!("发送失败（{status}）{}", text.trim()));
        }
        offset = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v.get("received").and_then(|x| x.as_u64())).unwrap_or(offset + got as u64);
        progress(offset, size);
    }
    if !should_continue() {
        abort(&id);
        return Ok(SendOutcome::Paused);
    }
    let (status, text) = request(host, port, "POST", &format!("/api/recv/{id}/finish"), Some(&device.token), None, &[])?;
    if status == 401 {
        return Err("手机已取消信任这台电脑，请在手机上重新配对".into());
    }
    if status != 200 {
        return Err(format!("手机保存失败（{status}）{}", text.trim()));
    }
    let path = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v.get("path").and_then(|x| x.as_str()).map(str::to_string)).unwrap_or_default();
    Ok(SendOutcome::Done { path })
}
