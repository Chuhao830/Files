//! Per-folder layout memory (Settings → Layout → "Sync layout across folders" off): each
//! folder remembers its view, sort and grouping, like Files. Stored in
//! `%APPDATA%\files\folder-layouts.json`, written in the background after a change.
//!
//! The obsolete `layouts.json` name is physically deleted on load. Geometry indexes in the
//! current per-folder file are reset once when their stored version predates Explorer metrics.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{OnceLock, mpsc};

use gpui_kit::*;
use serde::{Deserialize, Serialize};

/// In memory a layout holds any sort key. On disk (`FolderLayoutFile`) the keys added later (tag,
/// path, sync) are written as `sort = "Name"` plus `sort_x = "tag"` etc., so that an OLDER build,
/// which has no such variants, still parses the whole file and sorts that folder by name; a
/// layout file written before `sort_x` existed has none and reads as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "FolderLayoutFile", into = "FolderLayoutFile")]
pub struct FolderLayout {
    /// Legacy numeric layout code retained for older builds and old files.
    pub view: u8,
    /// Current flat [`ViewKind`](crate::folder_view::ViewKind) discriminant. `u8::MAX` means
    /// the file predates the nine-view model and `view` should be used.
    #[serde(default = "legacy_view_kind")]
    pub view_kind: u8,
    pub sort: rf_core::SortKey,
    pub desc: bool,
    pub dirs_first: bool,
    #[serde(default)]
    pub files_first: bool,
    /// "Size" slider: Details row height / grid tile size (indices).
    #[serde(default = "default_row")]
    pub row_size: u8,
    #[serde(default = "default_grid")]
    pub grid_size: u8,
    /// "Spacing" slider: gaps / padding between entries (index of the spacing steps).
    #[serde(default = "default_spacing")]
    pub spacing: u8,
    /// 0 none, 1 name, 2 type, 3 modified, 4 size
    pub group: u8,
    /// The keys after `sort` when the list is sorted by several columns (Shift+click on headers).
    pub then: rf_core::SortThen,
    /// Per-view icon / text / weight overrides for this folder, keyed by `ViewKind`. Missing
    /// fields fall back to the global `Settings::view_prefs` (field-by-field merge).
    #[serde(default)]
    pub view_prefs: crate::settings::ViewPrefTable,
    /// Version of the Explorer metric geometry. Old card/tile row and spacing indexes are reset
    /// once while sorting, columns, names and per-view appearance remain.
    #[serde(default = "geometry_version")]
    pub geometry_version: u8,
    /// Version of the per-folder name-weight override rules. Older files stored an automatic
    /// `weight = 0` in every folder slot, which hid the global Settings weight.
    #[serde(default)]
    pub view_prefs_version: u8,
}

/// The shape in the file. `sort` is always a key every build knows; `sort_x` names a newer one.
#[derive(Serialize, Deserialize)]
struct FolderLayoutFile {
    view: u8,
    #[serde(default = "legacy_view_kind")]
    view_kind: u8,
    sort: rf_core::SortKey,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sort_x: Option<String>,
    desc: bool,
    dirs_first: bool,
    #[serde(default)]
    files_first: bool,
    #[serde(default = "default_row")]
    row_size: u8,
    #[serde(default = "default_grid")]
    grid_size: u8,
    #[serde(default = "default_spacing")]
    spacing: u8,
    group: u8,
    /// The keys after `sort` (Details sorted by several columns). An older build does not know
    /// the field and sorts by the first key alone; a file without it reads as no further keys.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    then: Vec<(rf_core::SortKey, rf_core::SortDir)>,
    #[serde(default)]
    view_prefs: crate::settings::ViewPrefTable,
    // A missing version is an old layout and must migrate. `serde(default)` yields 0; do not
    // default this field to the current version, otherwise old explicit geometry indexes survive.
    #[serde(default)]
    geometry_version: u8,
    #[serde(default)]
    view_prefs_version: u8,
}

impl From<FolderLayout> for FolderLayoutFile {
    fn from(l: FolderLayout) -> Self {
        let (sort, sort_x) = l.sort.stored();
        FolderLayoutFile {
            view: l.view,
            view_kind: l.view_kind,
            sort,
            sort_x: sort_x.map(str::to_string),
            desc: l.desc,
            dirs_first: l.dirs_first,
            files_first: l.files_first,
            row_size: l.row_size,
            grid_size: l.grid_size,
            spacing: l.spacing,
            group: l.group,
            then: l.then.to_list(),
            view_prefs: l.view_prefs,
            geometry_version: l.geometry_version,
            view_prefs_version: l.view_prefs_version,
        }
    }
}

impl From<FolderLayoutFile> for FolderLayout {
    fn from(mut f: FolderLayoutFile) -> Self {
        if f.geometry_version < GEOMETRY_VERSION {
            // The old card model used much larger fixed rows, width and spacing. Re-seed only
            // those geometry indexes; sorting, grouping, columns, name lines and per-view
            // appearance are preserved by their own fields.
            f.row_size = default_row();
            f.grid_size = default_grid();
            f.spacing = default_spacing();
            f.geometry_version = GEOMETRY_VERSION;
        }
        if f.view_prefs_version < VIEW_PREFS_VERSION {
            // Legacy folder layouts carried the old automatic regular weight as Some(0) in every
            // slot, which overrode the global setting. Clear only those automatic regular slots;
            // an explicitly chosen heavier folder weight stays. Once upgraded, a folder's own
            // explicit "常规" (Some(0)) is preserved.
            for kind in 0..8u8 {
                let mut prefs = f.view_prefs.get(kind);
                if prefs.weight == Some(0) {
                    prefs.weight = None;
                }
                f.view_prefs.set(kind, prefs);
            }
            f.view_prefs_version = VIEW_PREFS_VERSION;
        }
        let sort = rf_core::SortKey::from_stored(f.sort, f.sort_x.as_deref());
        FolderLayout {
            view: f.view,
            view_kind: f.view_kind,
            sort,
            then: rf_core::SortThen::from_list(sort, &f.then),
            desc: f.desc,
            dirs_first: f.dirs_first,
            files_first: f.files_first,
            row_size: f.row_size,
            grid_size: f.grid_size,
            spacing: f.spacing,
            group: f.group,
            view_prefs: f.view_prefs,
            geometry_version: f.geometry_version,
            view_prefs_version: f.view_prefs_version,
        }
    }
}

pub(crate) const GEOMETRY_VERSION: u8 = 1;
pub(crate) const VIEW_PREFS_VERSION: u8 = 1;

fn legacy_view_kind() -> u8 {
    u8::MAX
}

fn geometry_version() -> u8 {
    GEOMETRY_VERSION
}

fn default_row() -> u8 {
    2
}
fn default_grid() -> u8 {
    2
}
fn default_spacing() -> u8 {
    2
}

#[derive(Default)]
struct Layouts {
    map: HashMap<String, FolderLayout>,
    loaded: bool,
    dirty_gen: u64,
}
impl Global for Layouts {}

const MAX: usize = 4000;

enum WriteJob {
    Layouts(std::path::PathBuf, HashMap<String, FolderLayout>),
    Columns(std::path::PathBuf, HashMap<String, crate::settings::ColumnPrefs>),
}

fn write_job(job: WriteJob) -> Result<(), String> {
    let (path, text) = match job {
        WriteJob::Layouts(path, map) => (path, serde_json::to_vec(&map)),
        WriteJob::Columns(path, map) => (path, serde_json::to_vec(&map)),
    };
    let text = text.map_err(|e| format!("{}: {e}", path.display()))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("{}: {e}", path.display()))
}

fn write_jobs(rx: mpsc::Receiver<WriteJob>) {
    for job in rx {
        if let Err(e) = write_job(job) {
            log::error!("layout: could not write: {e}");
        }
    }
}

fn write_later(job: WriteJob) {
    static WRITER: OnceLock<mpsc::Sender<WriteJob>> = OnceLock::new();
    let writer = WRITER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        if let Err(e) = std::thread::Builder::new().name("rf-layout-writer".into()).spawn(move || write_jobs(rx)) {
            log::error!("layout: could not start writer: {e}");
        }
        tx
    });
    if let Err(e) = writer.send(job) {
        log::error!("layout: could not queue write: {e}");
    }
}

fn layout_file() -> Option<std::path::PathBuf> {
    crate::settings::app_dir().map(|d| d.join("folder-layouts.json"))
}

fn legacy_layout_file() -> Option<std::path::PathBuf> {
    crate::settings::app_dir().map(|d| d.join("layouts.json"))
}

/// Load the current layout map and physically remove the obsolete `layouts.json`.
///
/// The obsolete monolithic file is never migrated. Current folder geometry is versioned and
/// reset once when it predates the Explorer metric model.
fn load_layouts(
    new_path: Option<&Path>,
    legacy_path: Option<&Path>,
) -> HashMap<String, FolderLayout> {
    if let Some(old_path) = legacy_path
        && old_path.exists()
        && let Err(e) = std::fs::remove_file(old_path)
    {
        log::error!("layout: could not delete obsolete layouts file: {e}");
    }

    let Some(new_path) = new_path else {
        return HashMap::new();
    };

    if !new_path.exists() {
        return HashMap::new();
    }
    match std::fs::read_to_string(new_path) {
        Ok(text) => match serde_json::from_str::<HashMap<String, FolderLayoutFile>>(&text) {
            Ok(raw) => {
                let mut needs_write = false;
                let mut map = HashMap::with_capacity(raw.len());
                for (key, file) in raw {
                    needs_write |=
                        file.geometry_version < GEOMETRY_VERSION
                            || file.view_prefs_version < VIEW_PREFS_VERSION;
                    map.insert(key, FolderLayout::from(file));
                }
                // Persist the one-time geometry migration before a folder can save another
                // layout. Without this, the file on disk still reports the old version until a
                // later user action triggers a write.
                if needs_write
                    && let Err(e) = write_job(WriteJob::Layouts(new_path.to_path_buf(), map.clone()))
                {
                    log::error!("layout: could not persist geometry migration: {e}");
                }
                map
            }
            Err(e) => {
                log::error!("layout: current layout file is invalid: {e}");
                HashMap::new()
            }
        },
        Err(e) => {
            log::error!("layout: could not read current layout file: {e}");
            HashMap::new()
        }
    }
}

fn key(p: &Path) -> String {
    p.to_string_lossy().trim_end_matches('\\').to_lowercase()
}

fn store(cx: &mut App) -> &mut Layouts {
    if !cx.has_global::<Layouts>() {
        cx.set_global(Layouts::default());
    }
    let l = cx.global_mut::<Layouts>();
    if !l.loaded {
        l.loaded = true;
        let new_path = layout_file();
        let legacy_path = legacy_layout_file();
        l.map = load_layouts(new_path.as_deref(), legacy_path.as_deref());
    }
    l
}

pub fn get(path: &Path, cx: &mut App) -> Option<FolderLayout> {
    store(cx).map.get(&key(path)).copied()
}

pub fn set(path: &Path, layout: FolderLayout, cx: &mut App) {
    let s = store(cx);
    if s.map.get(&key(path)) == Some(&layout) {
        return;
    }
    if s.map.len() >= MAX {
        // forget an arbitrary half; layouts are a convenience, not data
        let drop: Vec<String> = s.map.keys().take(MAX / 2).cloned().collect();
        for k in drop {
            s.map.remove(&k);
        }
    }
    s.map.insert(key(path), layout);
    s.dirty_gen += 1;
    let gen_ = s.dirty_gen;
    // coalesce bursts (sort clicks) into one write
    cx.spawn(async move |cx| {
        cx.background_executor().timer(std::time::Duration::from_millis(800)).await;
        let _ = cx.update(|cx| {
            let s = store(cx);
            if s.dirty_gen != gen_ {
                return;
            }
            if let Some(f) = layout_file() {
                write_later(WriteJob::Layouts(f, s.map.clone()));
            } else {
                log::error!("layout: no configuration directory");
            }
        });
    })
    .detach();
}

// ------------------------------------------------------------------ a folder's own Details columns

/// The Details columns a folder was given in it (Settings › Layout › "Use the same layout and sorting in all folders" off; issue 755:
/// "it doesn't matter whether I turn it ON or OFF, the layout still applies to all folders": the columns were one set for every
/// folder). In a file of their own, `folder-columns.json`, separate from the view/sort/layout map. A folder without an entry
/// shows the columns of Settings.
#[derive(Default)]
struct FolderColumns {
    map: HashMap<String, crate::settings::ColumnPrefs>,
    loaded: bool,
    dirty_gen: u64,
}
impl Global for FolderColumns {}

fn columns_file() -> Option<std::path::PathBuf> {
    crate::settings::app_dir().map(|d| d.join("folder-columns.json"))
}

fn columns_store(cx: &mut App) -> &mut FolderColumns {
    if !cx.has_global::<FolderColumns>() {
        cx.set_global(FolderColumns::default());
    }
    let c = cx.global_mut::<FolderColumns>();
    if !c.loaded {
        c.loaded = true;
        if let Some(text) = columns_file().and_then(|f| std::fs::read_to_string(f).ok()) {
            c.map = serde_json::from_str(&text).unwrap_or_default();
        }
    }
    c
}

/// The columns `path` was given in it, if any.
pub fn columns(path: &Path, cx: &mut App) -> Option<crate::settings::ColumnPrefs> {
    columns_store(cx).map.get(&key(path)).cloned()
}

/// Keeps `cols` as `path`'s own columns (written in the background, a burst of changes once).
pub fn set_columns(path: &Path, cols: crate::settings::ColumnPrefs, cx: &mut App) {
    let s = columns_store(cx);
    if s.map.get(&key(path)) == Some(&cols) {
        return;
    }
    if s.map.len() >= MAX {
        let drop: Vec<String> = s.map.keys().take(MAX / 2).cloned().collect();
        for k in drop {
            s.map.remove(&k);
        }
    }
    s.map.insert(key(path), cols);
    s.dirty_gen += 1;
    let gen_ = s.dirty_gen;
    cx.spawn(async move |cx| {
        cx.background_executor().timer(std::time::Duration::from_millis(800)).await;
        let _ = cx.update(|cx| {
            let s = columns_store(cx);
            if s.dirty_gen != gen_ {
                return;
            }
            if let Some(f) = columns_file() {
                write_later(WriteJob::Columns(f, s.map.clone()));
            } else {
                log::error!("layout: no configuration directory");
            }
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use rf_core::SortKey;
    use serde::Deserialize;

    // (not `use super::*`: that brings gpui's `test` attribute macro into scope and #[test] then loops)
    use super::{
        FolderLayout, GEOMETRY_VERSION, VIEW_PREFS_VERSION, WriteJob, default_grid, default_row,
        load_layouts, write_job, write_jobs,
    };

    fn layout(sort: SortKey) -> FolderLayout {
        FolderLayout { view: 0, view_kind: u8::MAX, sort, desc: true, dirs_first: true, files_first: false, row_size: 2, grid_size: 2, spacing: 2, group: 0, then: rf_core::SortThen::NONE, view_prefs: Default::default(), geometry_version: GEOMETRY_VERSION, view_prefs_version: VIEW_PREFS_VERSION }
    }

    #[test]
    fn layout_writer_keeps_the_last_queued_snapshot() {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("files-layout-writer-{}-{stamp}", std::process::id()));
        let file = dir.join("layouts.json");
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || write_jobs(rx));
        for sort in [SortKey::Name, SortKey::Modified, SortKey::Size] {
            tx.send(WriteJob::Layouts(file.clone(), HashMap::from([("c:\\a".into(), layout(sort))]))).unwrap();
        }
        drop(tx);
        worker.join().unwrap();
        let saved: HashMap<String, FolderLayout> = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(saved["c:\\a"].sort, SortKey::Size);
        assert!(write_job(WriteJob::Layouts(file.join("invalid.json"), HashMap::new())).is_err());
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn legacy_automatic_folder_weight_is_migrated_but_explicit_overrides_survive() {
        let old = r#"{"c:\\a":{"view":0,"view_kind":0,"sort":"Name","desc":false,"dirs_first":true,"row_size":2,"grid_size":2,"spacing":2,"group":0,"geometry_version":1,"view_prefs":[{"weight":0},{},{"weight":0},{},{"weight":0},{},{"weight":3},{}]}}"#;
        let map: HashMap<String, FolderLayout> = serde_json::from_str(old).expect("old layout parses");
        let migrated = map["c:\\a"];
        assert_eq!(migrated.view_prefs.get(0).weight, None, "legacy automatic regular weight is cleared");
        assert_eq!(migrated.view_prefs.get(6).weight, Some(3), "explicit heavier folder weight stays");
        assert_eq!(migrated.view_prefs_version, VIEW_PREFS_VERSION);

        // After the one-time migration, an explicit per-folder "regular" override must persist.
        let mut own = layout(SortKey::Name);
        let mut prefs = own.view_prefs.get(0);
        prefs.weight = Some(0);
        own.view_prefs.set(0, prefs);
        let text = serde_json::to_string(&HashMap::from([("c:\\a".to_string(), own)])).unwrap();
        let back: HashMap<String, FolderLayout> = serde_json::from_str(&text).unwrap();
        assert_eq!(back["c:\\a"].view_prefs.get(0).weight, Some(0));
    }

    #[test]
    fn legacy_layout_file_is_physically_removed_without_migration() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "files-layout-delete-valid-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let legacy = dir.join("layouts.json");
        let current = dir.join("folder-layouts.json");
        let map = HashMap::from([("c:\\a".to_string(), layout(SortKey::Name))]);
        std::fs::write(&legacy, serde_json::to_vec(&map).unwrap()).unwrap();

        let loaded = load_layouts(Some(&current), Some(&legacy));

        assert!(loaded.is_empty(), "the obsolete monolithic file is not imported");
        assert!(!legacy.exists(), "the legacy file is physically deleted");
        assert!(!current.exists(), "loading does not invent a current layout file");

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_legacy_layout_file_is_also_physically_removed() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "files-layout-delete-invalid-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let legacy = dir.join("layouts.json");
        let current = dir.join("folder-layouts.json");
        std::fs::write(&legacy, "{not valid json").unwrap();

        let loaded = load_layouts(Some(&current), Some(&legacy));

        assert!(loaded.is_empty());
        assert!(!legacy.exists(), "the obsolete file is deleted even if corrupt");
        assert!(!current.exists(), "a missing/corrupt current file is not replaced");

        std::fs::remove_dir_all(dir).unwrap();
    }

    /// What an older build's layout looked like: five sort keys, no `sort_x`, unknown fields ignored.
    #[derive(Deserialize, Debug, PartialEq)]
    enum OldKey {
        Name,
        Modified,
        Created,
        Size,
        Type,
    }
    #[derive(Deserialize, Debug)]
    #[allow(dead_code)]
    struct OldLayout {
        view: u8,
        sort: OldKey,
        desc: bool,
        dirs_first: bool,
        #[serde(default)]
        files_first: bool,
        #[serde(default = "default_row")]
        row_size: u8,
        #[serde(default = "default_grid")]
        grid_size: u8,
        group: u8,
    }

    #[test]
    fn a_layout_file_written_before_the_new_keys_still_loads() {
        let old = r#"{"c:\\a":{"view":0,"sort":"Size","desc":true,"dirs_first":true,"group":3,"row_size":1},
                      "c:\\b":{"view":1,"sort":"Type","desc":false,"dirs_first":false,"files_first":true,"row_size":1,"grid_size":3,"group":0}}"#;
        let map: HashMap<String, FolderLayout> = serde_json::from_str(old).expect("old file parses");
        assert_eq!(map["c:\\a"].sort, SortKey::Size);
        assert_eq!(map["c:\\a"].row_size, default_row(), "old geometry is reset to Explorer's baseline");
        assert_eq!(map["c:\\a"].geometry_version, GEOMETRY_VERSION);
        assert!(map["c:\\b"].files_first);
        assert_eq!(map["c:\\b"].sort, SortKey::Type);
        assert_eq!(map["c:\\b"].row_size, default_row());
        assert_eq!(map["c:\\b"].geometry_version, GEOMETRY_VERSION);
    }

    #[test]
    fn current_geometry_version_keeps_explicit_row_index() {
        let old = r#"{"c:\\a":{"view":1,"view_kind":4,"sort":"Name","desc":true,"dirs_first":true,"row_size":4,"grid_size":3,"spacing":3,"group":0,"geometry_version":1}}"#;
        let map: HashMap<String, FolderLayout> = serde_json::from_str(old).unwrap();
        assert_eq!(map["c:\\a"].row_size, 4);
        assert_eq!(map["c:\\a"].grid_size, 3);
        assert_eq!(map["c:\\a"].spacing, 3);
        assert_eq!(map["c:\\a"].geometry_version, GEOMETRY_VERSION);
    }

    #[test]
    fn a_new_key_survives_a_round_trip() {
        for k in [SortKey::Tag, SortKey::Path, SortKey::Sync, SortKey::Modified] {
            let text = serde_json::to_string(&layout(k)).unwrap();
            let back: FolderLayout = serde_json::from_str(&text).unwrap();
            assert_eq!(back, layout(k), "{text}");
        }
    }

    #[test]
    fn a_new_key_is_written_as_name_so_that_an_older_build_reads_the_file() {
        let mut map = HashMap::new();
        map.insert("c:\\t".to_string(), layout(SortKey::Tag));
        map.insert("c:\\s".to_string(), layout(SortKey::Size));
        let text = serde_json::to_string(&map).unwrap();
        assert!(text.contains(r#""sort_x":"tag""#), "{text}");
        // an older build: every folder's layout reads, the new key's folder sorts by name
        let old: HashMap<String, OldLayout> = serde_json::from_str(&text).expect("an older build parses the file");
        assert_eq!(old["c:\\t"].sort, OldKey::Name);
        assert!(old["c:\\t"].desc);
        assert_eq!(old["c:\\s"].sort, OldKey::Size);
        // and the file of an older key carries no new field at all
        assert!(!serde_json::to_string(&layout(SortKey::Size)).unwrap().contains("sort_x"));
    }

    #[test]
    fn the_keys_after_the_first_are_kept_per_folder_and_an_old_file_has_none() {
        use rf_core::{SortDir, SortThen};
        let then = SortThen::from_list(SortKey::Name, &[(SortKey::Size, SortDir::Desc), (SortKey::Type, SortDir::Asc)]);
        let with = FolderLayout { then, ..layout(SortKey::Name) };
        let text = serde_json::to_string(&with).unwrap();
        let back: FolderLayout = serde_json::from_str(&text).unwrap();
        assert_eq!(back.then.to_list(), vec![(SortKey::Size, SortDir::Desc), (SortKey::Type, SortDir::Asc)]);
        // an older build ignores the field and sorts by the first key alone
        let old: OldLayout = serde_json::from_str(&text).expect("an older build parses it");
        assert_eq!(old.sort, OldKey::Name);
        // no chain: nothing is written, and a file without the field reads as none
        assert!(!serde_json::to_string(&layout(SortKey::Size)).unwrap().contains("then"));
        let old_file = r#"{"view":0,"sort":"Size","desc":true,"dirs_first":true,"group":0}"#;
        assert!(serde_json::from_str::<FolderLayout>(old_file).unwrap().then.is_empty());
        // a key that cannot follow, or repeats the first, is dropped on reading
        let odd = r#"{"view":0,"sort":"Size","desc":true,"dirs_first":true,"group":0,"then":[["Size","Asc"],["Tag","Asc"],["Name","Desc"]]}"#;
        assert_eq!(serde_json::from_str::<FolderLayout>(odd).unwrap().then.to_list(), vec![(SortKey::Name, SortDir::Desc)]);
    }

    #[test]
    fn a_key_name_from_a_later_build_leaves_the_key_an_older_build_would_read() {
        let text = r#"{"view":0,"sort":"Modified","sort_x":"owner","desc":false,"dirs_first":true,"group":0}"#;
        let l: FolderLayout = serde_json::from_str(text).unwrap();
        assert_eq!(l.sort, SortKey::Modified);
    }
}
