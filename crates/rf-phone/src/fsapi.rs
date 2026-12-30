//! Remote file browsing API, served on both the PC and the phone. Every path is resolved inside the configured shared
//! roots; requests that try to escape them (`..`, another drive, a symlink pointing outside) are rejected.

use std::fs;
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::json;

use super::{Inner, FsEntry, FsListing, query_param, respond_json, sanitize_name, unique_path};

pub(crate) fn roots(inner: &Inner) -> Vec<PathBuf> {
    let configured: Vec<PathBuf> = if inner.config.shared_roots.is_empty() {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .into_iter()
            .collect()
    } else {
        inner.config.shared_roots.clone()
    };
    configured.into_iter().filter_map(|p| fs::canonicalize(p).ok()).filter(|p| p.is_dir()).collect()
}

pub(crate) fn resolve_existing(inner: &Inner, raw: &str) -> Option<PathBuf> {
    if raw.trim().is_empty() {
        return None;
    }
    let path = fs::canonicalize(PathBuf::from(raw)).ok()?;
    roots(inner).iter().any(|r| path.starts_with(r)).then_some(path)
}

pub(crate) fn resolve_dir(inner: &Inner, raw: &str) -> Option<PathBuf> {
    let path = resolve_existing(inner, raw)?;
    path.is_dir().then_some(path)
}

fn modified_ms(meta: &fs::Metadata) -> u64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Hidden files: dot-prefixed everywhere, plus the Windows hidden attribute.
pub(crate) fn is_hidden(path: &Path, name: &str) -> bool {
    if name.starts_with('.') {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        if let Ok(meta) = fs::metadata(path) {
            // FILE_ATTRIBUTE_HIDDEN = 0x2
            if meta.file_attributes() & 0x2 != 0 {
                return true;
            }
        }
    }
    false
}

fn query_flag(query: &str, key: &str) -> bool {
    matches!(query_param(query, key).as_deref(), Some("1") | Some("true") | Some("yes"))
}

fn header_value<'a>(headers: &'a str, key: &str) -> Option<&'a str> {
    headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim().eq_ignore_ascii_case(key).then(|| value.trim())
    })
}

/// `Range: bytes=START-` or `bytes=START-END`, the one form the phone sends when it resumes a `.part` file.
fn parse_range(value: &str) -> Option<(u64, Option<u64>)> {
    let spec = value.trim().strip_prefix("bytes=")?;
    let (start, end) = spec.split_once('-')?;
    let start: u64 = start.trim().parse().ok()?;
    let end = end.trim();
    let end = if end.is_empty() { None } else { Some(end.parse::<u64>().ok()?) };
    Some((start, end))
}

/// Files under `dir`, each with the path relative to it (folders are implied by those paths). Symlinks are
/// skipped, hidden entries follow the phone's switch, and the walk stops at a depth and an entry cap so a
/// huge folder cannot stall the request.
fn tree_walk(base: &Path, dir: &Path, show_hidden: bool, depth: usize, out: &mut Vec<serde_json::Value>) {
    if depth > 24 || out.len() >= 20_000 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut children: Vec<_> = rd.flatten().collect();
    children.sort_by_key(|e| e.file_name());
    for ent in children {
        if out.len() >= 20_000 {
            return;
        }
        let path = ent.path();
        if ent.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
            continue;
        }
        if !show_hidden && is_hidden(&path, &ent.file_name().to_string_lossy()) {
            continue;
        }
        let Ok(rel) = path.strip_prefix(base) else { continue };
        let rel = rel.to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            tree_walk(base, &path, show_hidden, depth + 1, out);
        } else if let Some(e) = entry_of(&path) {
            out.push(json!({
                "name": e.name,
                "rel": rel,
                "path": e.path,
                "size": e.size,
            }));
        }
    }
}

/// Windows `canonicalize` returns verbatim paths (`\\?\C:\Users\...`); showing that prefix to the phone (or
/// sending it back as a folder name) looks like garbage. Strip it for everything returned through the API.
fn display_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_string()
    } else if let Some(rest) = s.strip_prefix(r"\\.\") {
        rest.to_string()
    } else {
        s.into_owned()
    }
}

fn entry_of(path: &Path) -> Option<FsEntry> {
    let meta = fs::metadata(path).ok()?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| display_path(path));
    Some(FsEntry { name, path: display_path(path), is_dir: meta.is_dir(), size: if meta.is_dir() { 0 } else { meta.len() }, modified_ms: modified_ms(&meta) })
}

fn root_entry(path: &Path) -> FsEntry {
    let shown = display_path(path);
    let fallback = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name = if cfg!(windows) { shown.clone() } else if fallback.is_empty() { shown.clone() } else { fallback };
    FsEntry { name, path: shown, is_dir: true, size: 0, modified_ms: 0 }
}

fn listing(inner: &Inner, raw_path: &str, show_hidden: bool) -> Option<FsListing> {
    let all_roots = roots(inner);
    if raw_path.trim().is_empty() {
        let entries = all_roots.iter().map(|r| root_entry(r)).collect();
        return Some(FsListing { path: String::new(), parent: None, entries });
    }
    let dir = resolve_existing(inner, raw_path)?;
    if !dir.is_dir() {
        return None;
    }
    let root = all_roots.iter().filter(|r| dir.starts_with(r)).max_by_key(|r| r.components().count())?;
    let parent = if &dir == root {
        None
    } else {
        dir.parent().filter(|p| p.starts_with(root)).map(display_path)
    };
    let mut entries: Vec<FsEntry> = fs::read_dir(&dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| show_hidden || !is_hidden(&e.path(), &e.file_name().to_string_lossy()))
        .filter_map(|e| entry_of(&e.path()))
        .collect();
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Some(FsListing { path: display_path(&dir), parent, entries })
}

fn safe_component(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." || trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains(':') {
        return None;
    }
    let clean = sanitize_name(trimmed);
    (clean != "." && clean != "..").then_some(clean)
}

fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    unique_path(dir, name)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let meta = fs::metadata(from)?;
    if meta.is_dir() {
        fs::create_dir_all(to)?;
        for ent in fs::read_dir(from)? {
            let ent = ent?;
            copy_tree(&ent.path(), &to.join(ent.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(from, to).map(|_| ())
    }
}

fn remove_any(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn search_dir(dir: &Path, q: &str, out: &mut Vec<FsEntry>, depth: usize, show_hidden: bool) {
    if depth > 8 || out.len() >= 200 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for ent in rd.flatten() {
        if out.len() >= 200 {
            return;
        }
        let path = ent.path();
        if ent.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
            continue;
        }
        if !show_hidden && is_hidden(&path, &ent.file_name().to_string_lossy()) {
            continue;
        }
        let Some(e) = entry_of(&path) else { continue };
        if e.name.to_lowercase().contains(q) {
            out.push(e);
        }
        if path.is_dir() {
            search_dir(&path, q, out, depth + 1, show_hidden);
        }
    }
}

fn zip_add_tree(zw: &mut zip::ZipWriter<fs::File>, base: &Path, rel: &Path, show_hidden: bool) -> io::Result<()> {
    let mut children: Vec<_> = fs::read_dir(base)?.filter_map(|e| e.ok()).collect();
    children.sort_by_key(|e| e.file_name());
    for ent in children {
        let path = ent.path();
        let name = ent.file_name();
        let name_str = name.to_string_lossy();
        if !show_hidden && is_hidden(&path, &name_str) {
            continue;
        }
        if ent.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
            continue;
        }
        let child_rel = rel.join(&name);
        let zip_name = child_rel.to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            zw.add_directory(format!("{zip_name}/"), zip::write::SimpleFileOptions::default())?;
            zip_add_tree(zw, &path, &child_rel, show_hidden)?;
        } else if path.is_file() {
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            zw.start_file(zip_name, opts)?;
            let mut f = fs::File::open(&path)?;
            io::copy(&mut f, zw)?;
        }
    }
    Ok(())
}

pub(crate) fn handle(method: &str, path: &str, query: &str, headers: &str, body: &[u8], stream: &mut std::net::TcpStream, inner: &Inner) -> io::Result<()> {
    match (method, path) {
        ("GET", "/api/fs/roots") => {
            let entries: Vec<FsEntry> = roots(inner).iter().map(|r| root_entry(r)).collect();
            respond_json(stream, 200, json!({"roots": entries}))
        }
        // Every file under a folder, with its path relative to that folder: the phone downloads a folder as
        // one file at a time instead of asking the PC to zip it first.
        ("GET", "/api/fs/tree") => {
            let raw = query_param(query, "path").unwrap_or_default();
            let show_hidden = query_flag(query, "show_hidden");
            let Some(dir) = resolve_existing(inner, &raw).filter(|p| p.is_dir()) else {
                return respond_json(stream, 404, json!({"error": "folder not found"}));
            };
            let mut entries = Vec::new();
            tree_walk(&dir, &dir, show_hidden, 0, &mut entries);
            respond_json(stream, 200, json!({
                "path": display_path(&dir),
                "entries": entries,
            }))
        }
        ("GET", "/api/fs/list") => {
            let raw = query_param(query, "path").unwrap_or_default();
            let show_hidden = query_flag(query, "show_hidden");
            // An empty path is valid (list roots); a non-empty path that cannot be resolved is forbidden, not "empty".
            match listing(inner, &raw, show_hidden) {
                Some(list) => respond_json(stream, 200, serde_json::to_value(list).unwrap_or_default()),
                None if raw.trim().is_empty() => respond_json(stream, 200, serde_json::to_value(FsListing { path: String::new(), parent: None, entries: roots(inner).iter().map(|r| root_entry(r)).collect() }).unwrap_or_default()),
                None => respond_json(stream, 403, json!({"error": "folder is outside the shared folders"})),
            }
        }
        ("GET", "/api/fs/download") => {
            let raw = query_param(query, "path").unwrap_or_default();
            let Some(file) = resolve_existing(inner, &raw).filter(|p| p.is_file()) else {
                return respond_json(stream, 404, json!({"error": "file not found"}));
            };
            let mut f = match fs::File::open(&file) {
                Ok(f) => f,
                Err(_) => return respond_json(stream, 404, json!({"error": "cannot open file"})),
            };
            let len = f.metadata().map(|m| m.len()).unwrap_or(0);
            // A resumed download asks for the rest of the file: answer 206 with the range, or 200 with the
            // whole file when the range starts past the end (the phone rewrites its `.part` from zero).
            let range = header_value(headers, "range").and_then(parse_range);
            let (start, end) = match range {
                Some((start, end)) if start < len => (start, Some(end.unwrap_or(len - 1).min(len - 1))),
                _ => (0, None),
            };
            match end {
                Some(end) => {
                    let count = end - start + 1;
                    let head = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: application/octet-stream\r\nContent-Length: {count}\r\nContent-Range: bytes {start}-{end}/{len}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
                    );
                    stream.write_all(head.as_bytes())?;
                    f.seek(io::SeekFrom::Start(start))?;
                    let mut left = count;
                    let mut buf = [0u8; 64 * 1024];
                    while left > 0 {
                        let want = (buf.len() as u64).min(left) as usize;
                        let n = f.read(&mut buf[..want])?;
                        if n == 0 {
                            break;
                        }
                        stream.write_all(&buf[..n])?;
                        left -= n as u64;
                    }
                    stream.flush()
                }
                None => {
                    let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {len}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n");
                    stream.write_all(head.as_bytes())?;
                    let mut buf = [0u8; 64 * 1024];
                    loop {
                        let n = f.read(&mut buf)?;
                        if n == 0 {
                            break;
                        }
                        stream.write_all(&buf[..n])?;
                    }
                    stream.flush()
                }
            }
        }
        ("GET", "/api/fs/download_zip") => {
            let raw = query_param(query, "path").unwrap_or_default();
            let show_hidden = query_flag(query, "show_hidden");
            let Some(dir) = resolve_existing(inner, &raw).filter(|p| p.is_dir()) else {
                return respond_json(stream, 404, json!({"error": "folder not found"}));
            };
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
            let tmp = std::env::temp_dir().join(format!("files-folder-{}-{stamp}.zip", std::process::id()));
            let build = (|| -> io::Result<()> {
                let file = fs::File::create(&tmp)?;
                let mut zw = zip::ZipWriter::new(file);
                zip_add_tree(&mut zw, &dir, Path::new(""), show_hidden)?;
                zw.finish()?;
                Ok(())
            })();
            if let Err(e) = build {
                let _ = fs::remove_file(&tmp);
                return respond_json(stream, 500, json!({"error": e.to_string()}));
            }
            let len = fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {len}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n");
            let send = (|| -> io::Result<()> {
                stream.write_all(head.as_bytes())?;
                let mut f = fs::File::open(&tmp)?;
                io::copy(&mut f, stream)?;
                stream.flush()
            })();
            let _ = fs::remove_file(&tmp);
            if let Err(e) = send {
                return Err(e);
            }
            Ok(())
        }
        ("POST", "/api/fs/mkdir") => {
            #[derive(Deserialize)]
            struct Req { dir: String, name: String }
            let Ok(req) = serde_json::from_slice::<Req>(body) else {
                return respond_json(stream, 400, json!({"error": "bad json"}));
            };
            let Some(dir) = resolve_dir(inner, &req.dir) else {
                return respond_json(stream, 403, json!({"error": "folder is outside the shared folders"}));
            };
            let Some(name) = safe_component(&req.name) else {
                return respond_json(stream, 400, json!({"error": "invalid name"}));
            };
            let target = dir.join(&name);
            if target.exists() {
                return respond_json(stream, 409, json!({"error": "already exists"}));
            }
            match fs::create_dir(&target) {
                Ok(()) => respond_json(stream, 200, json!({"entry": entry_of(&target)})),
                Err(e) => respond_json(stream, 500, json!({"error": e.to_string()})),
            }
        }
        ("POST", "/api/fs/rename") => {
            #[derive(Deserialize)]
            struct Req { path: String, name: String }
            let Ok(req) = serde_json::from_slice::<Req>(body) else {
                return respond_json(stream, 400, json!({"error": "bad json"}));
            };
            let Some(from) = resolve_existing(inner, &req.path) else {
                return respond_json(stream, 403, json!({"error": "outside the shared folders"}));
            };
            if roots(inner).iter().any(|r| r == &from) {
                return respond_json(stream, 403, json!({"error": "cannot rename a shared root"}));
            }
            let Some(name) = safe_component(&req.name) else {
                return respond_json(stream, 400, json!({"error": "invalid name"}));
            };
            let Some(parent) = from.parent() else {
                return respond_json(stream, 400, json!({"error": "no parent"}));
            };
            let dest = parent.join(&name);
            if dest == from {
                return respond_json(stream, 200, json!({"entry": entry_of(&from)}));
            }
            if dest.exists() {
                return respond_json(stream, 409, json!({"error": "already exists"}));
            }
            match fs::rename(&from, &dest) {
                Ok(()) => respond_json(stream, 200, json!({"entry": entry_of(&dest)})),
                Err(e) => respond_json(stream, 500, json!({"error": e.to_string()})),
            }
        }
        ("GET", "/api/fs/search") => {
            let raw_dir = query_param(query, "path").unwrap_or_default();
            let show_hidden = query_flag(query, "show_hidden");
            let q = query_param(query, "q").unwrap_or_default().trim().to_lowercase();
            let all_roots = roots(inner);
            let dirs: Vec<PathBuf> = if raw_dir.trim().is_empty() { all_roots.clone() } else { resolve_dir(inner, &raw_dir).into_iter().collect() };
            if dirs.is_empty() {
                return respond_json(stream, 403, json!({"error": "folder is outside the shared folders"}));
            }
            let mut out: Vec<FsEntry> = Vec::new();
            if !q.is_empty() {
                for d in &dirs {
                    search_dir(d, &q, &mut out, 0, show_hidden);
                    if out.len() >= 200 { break; }
                }
            }
            let dir = if raw_dir.trim().is_empty() { String::new() } else { dirs[0].to_string_lossy().into_owned() };
            let root = all_roots.iter().filter(|r| !dir.is_empty() && Path::new(&dir).starts_with(r)).max_by_key(|r| r.components().count());
            let parent = root.and_then(|r| Path::new(&dir).parent().filter(|p| p.starts_with(r))).map(|p| p.to_string_lossy().into_owned());
            respond_json(stream, 200, serde_json::to_value(FsListing { path: dir, parent, entries: out }).unwrap_or_default())
        }
        ("POST", "/api/fs/delete") => {
            #[derive(Deserialize)]
            struct Req { paths: Vec<String> }
            let Ok(req) = serde_json::from_slice::<Req>(body) else {
                return respond_json(stream, 400, json!({"error": "bad json"}));
            };
            let all_roots = roots(inner);
            let mut deleted = 0usize;
            let mut failed = Vec::new();
            for raw in req.paths {
                let Some(p) = resolve_existing(inner, &raw) else {
                    failed.push(raw);
                    continue;
                };
                if all_roots.iter().any(|r| &p == r) {
                    failed.push(raw);
                    continue;
                }
                match remove_any(&p) {
                    Ok(()) => deleted += 1,
                    Err(_) => failed.push(raw),
                }
            }
            respond_json(stream, 200, json!({"deleted": deleted, "failed": failed}))
        }
        ("POST", "/api/fs/transfer") => {
            #[derive(Deserialize)]
            struct Req { paths: Vec<String>, to_dir: String, #[serde(default)] cut: bool }
            let Ok(req) = serde_json::from_slice::<Req>(body) else {
                return respond_json(stream, 400, json!({"error": "bad json"}));
            };
            let Some(to_dir) = resolve_dir(inner, &req.to_dir) else {
                return respond_json(stream, 403, json!({"error": "folder is outside the shared folders"}));
            };
            let mut done = Vec::new();
            let mut failed = Vec::new();
            for raw in req.paths {
                let Some(from) = resolve_existing(inner, &raw) else {
                    failed.push(raw);
                    continue;
                };
                if from.is_dir() && to_dir.starts_with(&from) {
                    failed.push(raw);
                    continue;
                }
                let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
                let dest = unique_dest(&to_dir, &name);
                let ok = if req.cut {
                    fs::rename(&from, &dest).or_else(|_| copy_tree(&from, &dest).and_then(|_| remove_any(&from)))
                } else {
                    copy_tree(&from, &dest)
                };
                if ok.is_ok() {
                    done.push(dest.to_string_lossy().into_owned());
                } else {
                    failed.push(raw);
                }
            }
            respond_json(stream, 200, json!({"ok": failed.is_empty(), "done": done, "failed": failed}))
        }
        _ => respond_json(stream, 404, json!({"error": "not found"})),
    }
}
