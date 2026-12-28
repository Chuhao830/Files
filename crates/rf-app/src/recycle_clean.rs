//! Automatic cleanup of old Recycle Bin items (`Settings › Advanced › Files deletion › 回收站自动清理`).
//! Runs once at startup: items whose deletion time is older than the configured number of days are removed permanently.

use gpui_kit::*;

use crate::settings::Settings;

/// Starts the background cleanup when the setting is on. Never blocks the UI thread.
pub fn start(cx: &mut App) {
    let days = cx.global::<Settings>().recycle_auto_clean_days;
    if days == 0 {
        return;
    }
    let cutoff = chrono::Local::now().timestamp_millis() - i64::from(days) * 24 * 3600 * 1000;
    cx.background_spawn(async move {
        rf_win::shell::ensure_com();
        let Ok(items) = rf_win::recycle::list() else { return };
        let keys: Vec<String> = items
            .into_iter()
            .filter(|it| it.deleted_ms > 0 && it.deleted_ms < cutoff && !it.parsing_path.is_empty())
            .map(|it| it.parsing_path)
            .collect();
        if keys.is_empty() {
            return;
        }
        log::info!("recycle auto-clean: removing {} item(s) older than {days} days", keys.len());
        if let Err(e) = rf_win::recycle::delete_by_keys(&keys) {
            log::warn!("recycle auto-clean failed: {e:#}");
        }
    })
    .detach();
}
