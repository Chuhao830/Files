//! Persistent operation log behind the Undo/Redo stack: copy, move, rename, delete, extract, organize, attributes/timestamps…
//! One JSON line per operation in `data/history/operations.jsonl`; read by the History & Undo Center window and exported as text.

use std::io::Write;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    /// Unix milliseconds when the operation was recorded.
    pub time_ms: i64,
    /// Short operation kind ("Kopyalama", "Taşıma", …).
    pub action: String,
    /// Affected paths, separated by newlines.
    pub detail: String,
    /// What happened ("已执行", "已撤销", "已重做").
    pub result: String,
}

fn file() -> Option<PathBuf> {
    crate::settings::app_dir().map(|d| d.join("history").join("operations.jsonl"))
}

/// Adds one line to the log. Failures are logged and ignored: history must never break a file operation.
pub fn record(action: &str, detail: String, result: &str) {
    let Some(path) = file() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let entry = Entry {
        time_ms: chrono::Local::now().timestamp_millis(),
        action: action.to_string(),
        detail,
        result: result.to_string(),
    };
    let Ok(mut line) = serde_json::to_string(&entry) else { return };
    line.push('\n');
    match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        Ok(mut f) => {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
        }
        Err(e) => log::warn!("operation history: cannot write {}: {e}", path.display()),
    }
}

/// Reads the log, newest first. Unreadable lines are skipped.
pub fn load() -> Vec<Entry> {
    let Some(path) = file() else { return Vec::new() };
    let Ok(text) = std::fs::read_to_string(&path) else { return Vec::new() };
    let mut out: Vec<Entry> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    out.reverse();
    out
}

/// Writes a readable text export next to the log and returns its path.
pub fn export() -> anyhow::Result<PathBuf> {
    let dir = crate::settings::app_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?.join("history");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("operations-{}.txt", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    let mut text = String::new();
    for e in load().into_iter().rev() {
        text.push_str(&format!(
            "[{}] {} — {}\n{}\n\n",
            rf_core::format::datetime_full(e.time_ms),
            e.action,
            e.result,
            e.detail
        ));
    }
    std::fs::write(&path, text)?;
    Ok(path)
}
