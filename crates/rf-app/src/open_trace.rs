//! Open-time tracing marks kept for the main app: a gated wall-clock log line, written only when `RUSTYFILES_TRACE_OPEN` is set.
//! Moved out of the deleted Dock shell's desktop opener.

/// The environment variable that turns the time marks on.
pub const ENV_TRACE: &str = "RUSTYFILES_TRACE_OPEN";

pub(crate) fn tracing() -> bool {
    std::env::var_os(ENV_TRACE).is_some()
}

/// A time mark with the WALL CLOCK (milliseconds since 1970), so that marks of two processes line up in their two logs. Does nothing
/// unless `RUSTYFILES_TRACE_OPEN` is set. Names no place: only what happened.
pub(crate) fn mark(what: &str) {
    if tracing() {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        log::warn!("open-trace: {what} (wall clock {ms} ms)");
    }
}
