//! Video container detection helpers used by the retained thumbnail/preview path.

/// MPEG-TS: 188-byte (or 192-byte with a 4-byte timestamp) packets begin with `0x47`.
pub(crate) fn is_transport_stream(head: &[u8]) -> bool {
    let synced = |start: usize, step: usize| (0..3).all(|k| head.get(start + k * step) == Some(&0x47));
    synced(0, 188) || synced(4, 192)
}
