//! Disk usage page (Location::DiskUsage): where the space under a folder or drive goes.
//! The walk is [`rf_win::diskusage`] (below-normal priority, closing the tab stops it); this
//! file draws the result: the current folder's children as a list, biggest first, and as a
//! squarified treemap (folders show their own children inside them, one level deep). A second tab finds duplicate files under the
//! folder shown (`disk_dupes`, issue 1378).

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rf_core::format;
use rf_core::treemap::{Rect, squarify};
use rf_win::diskusage::{DiskScan, DiskTree, Metric};

use crate::fluent_menu::{self, Item, Menu, MenuIcon};
use crate::icons;
use crate::t;
use crate::theme::{self, Palette};

/// Rows in the list (the biggest ones; the treemap shows the rest by area).
const LIST_MAX: usize = 400;
/// Rectangles smaller than this (either side) are not drawn.
const MIN_RECT: f32 = 3.;
/// Height of a folder's name strip inside the treemap.
const HEAD_H: f32 = 17.;
/// A folder rectangle shows its children when it is at least this big.
const NEST_MIN: (f32, f32) = (70., 46.);

/// Tab and breadcrumb title: "Disk kullanımı — Windows".
pub fn title(root: &std::path::Path) -> String {
    format!("{} — {}", t!("Disk kullanımı"), rf_core::history::display_name(root))
}

pub enum DiskEvent {
    /// Open this path's folder in a normal view with the item selected.
    ShowInFolder(PathBuf),
    /// Open this folder in a new tab, and leave this tab on the analysis (issue 35: "investigating a large subfolder ruins your
    /// current analysis progress because you lose the broader disk usage view and have to trigger a rescan all over again").
    OpenInNewTab(PathBuf),
}

impl EventEmitter<DiskEvent> for DiskUsageView {}

/// The page's two tabs: where the space goes, and the files that are there twice (issue 1378).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Usage,
    Duplicates,
}

/// One drawn rectangle of the treemap.
struct Cell {
    id: u32,
    rect: Rect,
    /// A folder's name strip (its children are separate cells inside it).
    head: bool,
    nested: bool,
    /// Which colour of the treemap palette this tile takes (see [`DU_HUES`]): its place among its own siblings, so tiles side
    /// by side always differ, however deep they sit.
    hue: u8,
}

pub struct DiskUsageView {
    root: PathBuf,
    scan: Option<DiskScan>,
    /// (entries, bytes) while walking.
    progress: (u64, u64),
    /// (shared: the Duplicates tab's search reads it on its own thread)
    tree: Option<Arc<DiskTree>>,
    tab: Tab,
    dupes: Option<Entity<crate::disk_dupes::DupesView>>,
    _dupes_sub: Option<Subscription>,
    /// Settings changes (the row's bar / percentage / size switches) redraw the list at once.
    _settings_sub: Option<Subscription>,
    cur: u32,
    metric: Metric,
    /// Children of `cur`, biggest first.
    kids: Vec<u32>,
    selected: Option<u32>,
    hover: Option<u32>,
    /// Size of the treemap area, measured while drawing.
    area: Size<Pixels>,
    cells: Option<((u32, Metric, i32, i32), Vec<Cell>)>,
    started: std::time::Instant,
    /// The folders the mouse's Back button came up from, the last one first: its Forward button goes down them again (issue 1495).
    ahead: Vec<u32>,
    /// The folder that was shown when F5 started a new scan: shown again when the new tree arrives (issue 2172).
    reopen: Option<PathBuf>,
    _poll: Option<Task<()>>,
}

impl DiskUsageView {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            // on a spinning NTFS disk with the administrator switch on, the file table comes first (#1155); the walk is the fallback
            scan: Some(DiskScan::start_with(root.clone(), crate::admin_helper::fast_tree)),
            root,
            progress: (0, 0),
            tree: None,
            tab: Tab::Usage,
            dupes: None,
            _dupes_sub: None,
            _settings_sub: Some(cx.observe_global::<crate::settings::Settings>(|_, cx| cx.notify())),
            cur: 0,
            metric: Metric::Logical,
            kids: Vec::new(),
            selected: None,
            hover: None,
            area: size(px(600.), px(400.)),
            cells: None,
            started: std::time::Instant::now(),
            ahead: Vec::new(),
            reopen: None,
            _poll: None,
        };
        this.poll(cx);
        this
    }

    /// F5 in the analysis: the folder is measured again (issue 2172: F5 did nothing here), and the folder on screen is shown again
    /// once the new tree is there. A scan still running is dropped, which stops it.
    pub fn rescan(&mut self, cx: &mut Context<Self>) {
        if self.scan.is_some() {
            return;
        }
        self.reopen = self.tree.as_ref().map(|t| t.path(self.cur));
        self.scan = Some(DiskScan::start_with(self.root.clone(), crate::admin_helper::fast_tree));
        self.tree = None;
        self.progress = (0, 0);
        self.cur = 0;
        self.kids.clear();
        self.selected = None;
        self.hover = None;
        self.cells = None;
        self.ahead.clear();
        self.started = std::time::Instant::now();
        self.poll(cx);
        cx.notify();
    }

    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    /// Watches the walk: the counters 20 times a second (they are atomics: reading them costs nothing, and four updates a second
    /// looked stuck next to the copy cards, a Discord report), the finished tree when it arrives.
    fn poll(&mut self, cx: &mut Context<Self>) {
        self._poll = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(50)).await;
                let Ok(done) = this.update(cx, |v, cx| {
                    let Some(scan) = &v.scan else { return true };
                    v.progress = scan.progress();
                    if let Some(t) = scan.take() {
                        // (after F5, the folder that was on screen, if it is still there)
                        v.cur = v.reopen.take().and_then(|p| t.find(&p)).unwrap_or(0);
                        v.tree = Some(Arc::new(t));
                        v.scan = None;
                        v.refresh_kids();
                        cx.notify();
                        return true;
                    }
                    cx.notify();
                    false
                }) else {
                    return;
                };
                if done {
                    return;
                }
            }
        }));
    }

    /// What the Duplicates tab searches: the tree, the folder shown, and its path.
    pub(crate) fn search_target(&self) -> Option<(Arc<DiskTree>, u32, PathBuf)> {
        let t = self.tree.as_ref()?;
        Some((t.clone(), self.cur, t.path(self.cur)))
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == Tab::Duplicates && self.dupes.is_none() {
            let me = cx.entity().downgrade();
            let view = cx.new(|_| crate::disk_dupes::DupesView::new(me));
            self._dupes_sub = Some(cx.subscribe(&view, |_, _, ev: &DiskEvent, cx| match ev {
                DiskEvent::ShowInFolder(p) => cx.emit(DiskEvent::ShowInFolder(p.clone())),
                DiskEvent::OpenInNewTab(p) => cx.emit(DiskEvent::OpenInNewTab(p.clone())),
            }));
            self.dupes = Some(view);
        }
        self.tab = tab;
        cx.notify();
    }

    fn refresh_kids(&mut self) {
        self.cells = None;
        self.kids = self.tree.as_ref().map(|t| t.sorted_children(self.cur, self.metric)).unwrap_or_default();
    }

    fn go(&mut self, id: u32, cx: &mut Context<Self>) {
        // a folder picked by hand: the way Back came up no longer leads anywhere
        self.ahead.clear();
        self.cur = id;
        self.selected = None;
        self.refresh_kids();
        cx.notify();
    }

    fn up(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.tree.as_ref().and_then(|t| t.parent(self.cur)) {
            let from = self.cur;
            self.go(p, cx);
            self.selected = Some(from);
        }
    }

    /// The mouse's Back button: up one folder, as the Up button (issue 1495: it did nothing here, while it goes back in a folder view).
    fn back(&mut self, cx: &mut Context<Self>) {
        let from = self.cur;
        let mut ahead = std::mem::take(&mut self.ahead);
        self.up(cx);
        if self.cur != from {
            ahead.push(from);
        }
        self.ahead = ahead;
    }

    /// The mouse's Forward button: down again into the folder Back came up from.
    fn forward(&mut self, cx: &mut Context<Self>) {
        let Some(&next) = self.ahead.last() else { return };
        if self.tree.as_ref().and_then(|t| t.parent(next)) != Some(self.cur) {
            self.ahead.clear();
            return;
        }
        let mut ahead = std::mem::take(&mut self.ahead);
        ahead.pop();
        self.go(next, cx);
        self.ahead = ahead;
    }

    fn set_metric(&mut self, m: Metric, cx: &mut Context<Self>) {
        if self.metric != m {
            self.metric = m;
            self.refresh_kids();
            cx.notify();
        }
    }

    /// Click on a row or rectangle: folders open, files get selected; a double click on a
    /// file opens it.
    fn activate(&mut self, id: u32, clicks: usize, cx: &mut Context<Self>) {
        let Some(t) = &self.tree else { return };
        if t.is_dir(id) {
            self.go(id, cx);
        } else if clicks >= 2 {
            crate::folder_view::open_in_background(t.path(id), cx);
        } else {
            self.selected = Some(id);
            cx.notify();
        }
    }

    fn show_in_folder(&mut self, id: u32, cx: &mut Context<Self>) {
        if let Some(t) = &self.tree {
            cx.emit(DiskEvent::ShowInFolder(t.path(id)));
        }
    }

    /// A folder of the analysis in a tab of its own: from its menu, or a middle click on its row or rectangle. A file has no tab to
    /// open; its folder is what "show in folder" is for.
    fn open_in_new_tab(&mut self, id: u32, cx: &mut Context<Self>) {
        if let Some(t) = &self.tree
            && t.is_dir(id)
        {
            cx.emit(DiskEvent::OpenInNewTab(t.path(id)));
        }
    }

    fn context_menu(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = &self.tree else { return };
        let is_dir = t.is_dir(id);
        self.selected = Some(id);
        cx.notify();
        let me = cx.entity().downgrade();
        let mut items = Vec::new();
        {
            let me = me.clone();
            let label = if is_dir { t!("Bu klasöre git") } else { t!("Aç") };
            items.push(Item::action(label, MenuIcon::Lucide(if is_dir { L::FolderOpen } else { L::SquareArrowOutUpRight }), move |_, cx| {
                let _ = me.update(cx, |v, cx| v.activate(id, 2, cx));
            }));
        }
        if is_dir {
            let me = me.clone();
            items.push(Item::action(t!("Yeni sekmede aç"), MenuIcon::Lucide(L::SquarePlus), move |_, cx| {
                let _ = me.update(cx, |v, cx| v.open_in_new_tab(id, cx));
            }));
        }
        items.push(Item::action(t!("Klasörde göster"), MenuIcon::Lucide(L::FolderSearch), move |_, cx| {
            let _ = me.update(cx, |v, cx| v.show_in_folder(id, cx));
        }));
        fluent_menu::show(Menu { quick: Vec::new(), items }, window.mouse_position(), window, cx);
    }

    // ---------- treemap layout

    /// Rectangles for the current folder inside `w` x `h`.
    fn layout(&mut self, w: f32, h: f32) -> &[Cell] {
        let key = (self.cur, self.metric, w as i32, h as i32);
        if self.cells.as_ref().is_none_or(|(k, _)| *k != key) {
            let cells = self.tree.as_ref().map(|t| build_cells(t, self.metric, &self.kids, w, h)).unwrap_or_default();
            self.cells = Some((key, cells));
        }
        self.cells.as_ref().map(|(_, c)| c.as_slice()).unwrap_or(&[])
    }
}

fn build_cells(t: &DiskTree, m: Metric, kids: &[u32], w: f32, h: f32) -> Vec<Cell> {
    let mut out = Vec::new();
    let weights: Vec<u64> = kids.iter().map(|&k| t.weight(k, m)).collect();
    let rects = squarify(&weights, Rect::new(0., 0., w, h));
    for (n, (&id, r)) in kids.iter().zip(rects).enumerate() {
        if r.w < MIN_RECT || r.h < MIN_RECT {
            continue;
        }
        let r = r.inset(1.);
        // its own place among the current folder's children; going half the palette round each level down keeps a tile off its
        // parent's colour without ever repeating a neighbour's
        let hue = (n as u8) % HUES_LEN;
        out.push(Cell { id, rect: r, head: false, nested: false, hue });
        if !t.is_dir(id) || r.w < NEST_MIN.0 || r.h < NEST_MIN.1 {
            continue;
        }
        // the folder's children inside it, below its name strip
        let inner = Rect::new(r.x + 3., r.y + HEAD_H, (r.w - 6.).max(0.), (r.h - HEAD_H - 3.).max(0.));
        let sub = t.sorted_children(id, m);
        let sw: Vec<u64> = sub.iter().map(|&k| t.weight(k, m)).collect();
        out.push(Cell { id, rect: Rect::new(r.x, r.y, r.w, HEAD_H), head: true, nested: false, hue });
        for (j, (&c, cr)) in sub.iter().zip(squarify(&sw, inner)).enumerate() {
            if cr.w >= MIN_RECT && cr.h >= MIN_RECT {
                // the children of a folder get their own places in the palette, six steps on from their parent
                let hue = (hue + 6 + j as u8) % HUES_LEN;
                out.push(Cell { id: c, rect: cr.inset(0.5), head: false, nested: true, hue });
            }
        }
    }
    out
}

/// The hues the "colour by folder" treemap hands out: twelve, evenly round the wheel, and ordered so that neighbours in the
/// list sit far apart on the wheel instead of next to each other (the user: "each cell needs its own colour, they all look the
/// same").
const DU_HUES: [f32; 12] = [0., 170., 310., 120., 250., 30., 190., 335., 145., 275., 45., 225.];

/// How many hues [`DU_HUES`] holds: the modulus of every place in it.
const HUES_LEN: u8 = 12;

/// A tile's colour, one flat fill (no gradient, no raised look): its hue at full saturation, a step paler for each level down
/// and a little paler still for files, deeper on a folder's name strip and brighter under the pointer.
fn folder_color(idx: u8, dark: bool, depth: u8, is_file: bool, lit: bool, head: bool) -> Hsla {
    let hue = DU_HUES[idx as usize % DU_HUES.len()];
    // strong and bright, the way Windows' own colour picker is (the user: "dull colours feel oppressive", then "brighter, and
    // more saturated rather than paler still")
    let mut l: f32 = if dark { 0.52 } else { 0.58 };
    let mut sat: f32 = if dark { 0.92 } else { 0.95 };
    // ambers read much brighter than blues at one lightness: pull them down so no tile glares
    if (25.0..=55.0).contains(&hue) {
        l -= 0.04;
    }
    l += 0.04 * f32::from(depth.min(3));
    if is_file {
        l += 0.04;
        sat -= 0.03;
    }
    if head {
        l -= 0.10;
        sat += 0.03;
    }
    if lit {
        l += 0.08;
        sat += 0.03;
    }
    hsla(hue / 360., sat.clamp(0.18, 0.98), l.clamp(0.12, 0.92), 1.0)
}

/// How bright a coloured tile looks to the eye (relative luminance), so its label can go white on the deep blues and violets
/// and stay dark on the ambers and greens: at one lightness those two ends are nowhere near equally bright.
fn tile_luma(c: Hsla) -> f32 {
    let ch = (1. - (2. * c.l - 1.).abs()) * c.s;
    let h = c.h * 6.;
    let x = ch * (1. - (h % 2. - 1.).abs());
    let (r, g, b) = match h as u32 {
        0 => (ch, x, 0.),
        1 => (x, ch, 0.),
        2 => (0., ch, x),
        3 => (0., x, ch),
        4 => (x, 0., ch),
        _ => (ch, 0., x),
    };
    let m = c.l - ch / 2.;
    0.2126 * (r + m) + 0.7152 * (g + m) + 0.0722 * (b + m)
}

fn category_of(t: &DiskTree, id: u32) -> icons::Category {
    if t.is_dir(id) {
        return icons::Category::Folder;
    }
    let name = t.name(id);
    name.rsplit_once('.').map_or(icons::Category::Other, |(_, e)| icons::category_for_ext(&e.to_ascii_lowercase()))
}

fn count(n: u64) -> String {
    crate::bench_view::count(n)
}

impl Render for DiskUsageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_window(window);
        let Some(t) = self.tree.as_ref() else {
            return self.render_scanning(&p).into_any_element();
        };
        let metric = self.metric;
        let cur = self.cur;
        let total = t.weight(cur, metric).max(1);

        // ---- header: up button, path, size, metric switch
        let mut crumbs = Vec::new();
        let mut c = cur;
        loop {
            crumbs.push(c);
            match t.parent(c) {
                Some(par) => c = par,
                None => break,
            }
        }
        crumbs.reverse();
        let root_name = {
            let n = rf_core::history::display_name(&self.root);
            if n.is_empty() { self.root.to_string_lossy().into_owned() } else { n }
        };
        let mut path_row = h_flex().gap_1().items_center().min_w_0().overflow_hidden();
        for (i, &c) in crumbs.iter().enumerate() {
            let label = if i == 0 { root_name.clone() } else { t.name(c).to_string() };
            let last = i + 1 == crumbs.len();
            if i > 0 {
                path_row = path_row.child(Icon::new(L::ChevronRight).size(px(12.)).text_color(p.text_tertiary));
            }
            path_row = path_row.child(
                div()
                    .id(("crumb", i))
                    .px_1p5()
                    .py_0p5()
                    .rounded(crate::theme::radius_sm())
                    .text_size(px(12.))
                    .whitespace_nowrap()
                    .when(last, |d| d.font_weight(FontWeight::SEMIBOLD).text_color(p.text))
                    .when(!last, |d| d.text_color(p.text_secondary).cursor_pointer().hover(|s| s.bg(p.hover)).on_click(cx.listener(move |v, _, _, cx| v.go(c, cx))))
                    .child(label),
            );
        }
        let can_up = t.parent(cur).is_some();
        let up_btn = div()
            .id("du-up")
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(crate::theme::radius_sm())
            .when(can_up, |d| d.cursor_pointer().hover(|s| s.bg(p.hover)).on_click(cx.listener(|v, _, _, cx| v.up(cx))))
            .child(Icon::new(L::ArrowUp).size(px(16.)).text_color(if can_up { p.text } else { p.text_tertiary }));
        let seg = |id: &'static str, label: &'static str, m: Metric| {
            let on = metric == m;
            div()
                .id(id)
                .px_2()
                .py_0p5()
                .rounded(crate::theme::radius_sm())
                .text_size(px(12.))
                .cursor_pointer()
                .when(on, |d| d.bg(p.selection).text_color(p.text))
                .when(!on, |d| d.text_color(p.text_secondary).hover(|s| s.bg(p.hover)))
                .on_click(cx.listener(move |v, _, _, cx| v.set_metric(m, cx)))
                .child(label)
        };
        let tab = self.tab;
        let tab_seg = |id: &'static str, label: &'static str, which: Tab| {
            let on = tab == which;
            div()
                .id(id)
                .px_2()
                .py_0p5()
                .rounded(crate::theme::radius_sm())
                .text_size(px(12.))
                .cursor_pointer()
                .when(on, |d| d.bg(p.selection).text_color(p.text))
                .when(!on, |d| d.text_color(p.text_secondary).hover(|s| s.bg(p.hover)))
                .on_click(cx.listener(move |v, _, _, cx| v.set_tab(which, cx)))
                .child(label)
        };
        let tabs = h_flex()
            .gap_0p5()
            .p_0p5()
            .rounded(crate::theme::radius_sm())
            .bg(p.pressed)
            .child(tab_seg("t-usage", t!("Kullanım"), Tab::Usage))
            .child(tab_seg("t-dupes", t!("Kopyalar"), Tab::Duplicates));
        let summary = format!(
            "{} · {}",
            format::size(t.weight(cur, metric)),
            format!("{} {}", count(t.files(cur) as u64), t!("dosya"))
        );
        let header = h_flex()
            .px_3()
            .py_2()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(p.divider)
            .child(tabs)
            .child(up_btn)
            .child(div().flex_1().min_w_0().child(path_row))
            .child(div().text_size(px(12.)).text_color(p.text_secondary).whitespace_nowrap().child(summary))
            .when(tab == Tab::Usage, |d| d.child(
                h_flex()
                    .gap_0p5()
                    .p_0p5()
                    .rounded(crate::theme::radius_sm())
                    .bg(p.pressed)
                    .child(seg("m-logical", t!("Boyut"), Metric::Logical))
                    .child(seg("m-disk", t!("Diskteki boyut"), Metric::OnDisk)),
            ));
        // the Duplicates tab: the same header (its path is the folder searched), the tab's own view below
        if tab == Tab::Duplicates
            && let Some(d) = self.dupes.clone()
        {
            return v_flex()
                .size_full()
                .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), cx.listener(|v, _: &MouseDownEvent, _, cx| v.back(cx)))
                .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), cx.listener(|v, _: &MouseDownEvent, _, cx| v.forward(cx)))
                .child(header)
                .child(div().flex_1().min_h_0().child(d))
                .into_any_element();
        }

        // ---- list
        let (show_bar, show_pct, show_size) = {
            let st = cx.global::<crate::settings::Settings>();
            (st.du_show_bar, st.du_show_percent, st.du_show_size)
        };
        let mut list = v_flex().id("du-list").flex_1().min_h_0().overflow_y_scroll().p_1();
        for (i, &id) in self.kids.iter().take(LIST_MAX).enumerate() {
            let w = t.weight(id, metric);
            let frac = w as f32 / total as f32;
            let cat = category_of(t, id);
            let is_dir = t.is_dir(id);
            let sel = self.selected == Some(id);
            let hov = self.hover == Some(id);
            list = list.child(
                h_flex()
                    .id(("du-row", i))
                    .relative()
                    .h(theme::ROW_H)
                    .px_2()
                    .gap_2()
                    .items_center()
                    .flex_shrink_0()
                    .rounded(crate::theme::radius_sm())
                    .text_size(px(12.))
                    .cursor_pointer()
                    .when(sel, |d| d.bg(p.selection).child(theme::selection_pill(&p)))
                    .when(!sel && hov, |d| d.bg(p.hover))
                    .on_hover(cx.listener(move |v, on: &bool, _, cx| {
                        let want = on.then_some(id);
                        if *on && v.hover != want || !*on && v.hover == Some(id) {
                            v.hover = want;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |v, ev: &ClickEvent, _, cx| v.activate(id, ev.click_count(), cx)))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |v, _, window, cx| v.context_menu(id, window, cx)))
                    .on_mouse_down(MouseButton::Middle, cx.listener(move |v, _, _, cx| v.open_in_new_tab(id, cx)))
                    .child(Icon::new(icons::icon_for(cat)).size(px(16.)).text_color(theme::kind_color(cat, p.dark)))
                    .child(div().flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(t.name(id).to_string()))
                    .when(show_size, |d| d.child(div().w(px(76.)).flex_shrink_0().text_right().text_color(p.text_secondary).child(format::size(w))))
                    .when(show_bar || show_pct, |d| {
                        d.child(
                            div()
                                .w(px(if show_bar && show_pct { 64. } else if show_bar { 56. } else { 38. }))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .when(show_bar, |d| {
                                    d.child(div().h(px(4.)).flex_1().rounded(crate::theme::radius_full()).bg(p.pressed).child(div().h_full().rounded(crate::theme::radius_full()).bg(p.progress).w(relative(frac.clamp(0.0, 1.0)))))
                                })
                                .when(show_pct, |d| {
                                    d.child(div().w(px(34.)).text_size(px(12.)).text_right().text_color(p.text_tertiary).child(crate::i18n::pct(frac * 100.)))
                                }),
                        )
                    })
                    .child(div().w(px(54.)).flex_shrink_0().text_size(px(12.)).text_right().text_color(p.text_tertiary).when(is_dir, |d| d.child(count(t.files(id) as u64)))),
            );
        }
        let hidden = self.kids.len().saturating_sub(LIST_MAX);
        if hidden > 0 {
            list = list.child(div().px_2().py_1().text_size(px(12.)).text_color(p.text_tertiary).child(format!("+{} {}", count(hidden as u64), t!("öğe daha"))));
        }
        if self.kids.is_empty() {
            list = list.child(div().p_4().text_size(px(12.)).text_color(p.text_tertiary).child(t!("Bu klasör boş")));
        }

        // ---- treemap
        let (aw, ah) = (f32::from(self.area.width), f32::from(self.area.height));
        let hover = self.hover;
        let selected = self.selected;
        let dark = p.dark;
        let cur = self.cur;
        let by_folder = cx.try_global::<crate::settings::Settings>().map_or(true, |s| s.du_folder_colors);
        let folder_bg = if dark { hsla(0., 0., 1., 0.07) } else { hsla(0., 0., 0., 0.06) };
        let folder_head = if dark { hsla(0., 0., 1., 0.12) } else { hsla(0., 0., 0., 0.10) };
        let cells: Vec<(u32, Rect, bool, bool, u8)> = self.layout(aw, ah).iter().map(|c| (c.id, c.rect, c.head, c.nested, c.hue)).collect();
        let t = self.tree.as_ref().expect("tree");
        let mut map = div().relative().size_full().overflow_hidden();
        // a folder's label is measured as it is drawn, to tell how much of "name  size  share" fits (issue 1217)
        let xs = px(f32::from(window.rem_size()) * 0.75);
        let style = window.text_style();
        let measure = |s: &str| f32::from(window.text_system().layout_line(s, xs, &[style.to_run(s.len())], None).width);
        for (i, &(id, r, head, nested, hue)) in cells.iter().enumerate() {
            let is_dir = t.is_dir(id);
            let cat = category_of(t, id);
            let lit = hover == Some(id) || selected == Some(id);
            let base = if by_folder {
                // every tile has the colour of its own place among its siblings, so side by side they never look alike
                folder_color(hue, dark, nested as u8, !is_dir, lit, head)
            } else if is_dir {
                if head { folder_head } else { folder_bg }
            } else {
                let mut c = theme::kind_color(cat, dark);
                c.a = if lit { 1.0 } else { 0.82 };
                c
            };
            let mut cell = div()
                .id(("du-cell", i))
                .absolute()
                .left(px(r.x))
                .top(px(r.y))
                .w(px(r.w))
                .h(px(r.h))
                .rounded(crate::theme::corner(px(if r.w > 14. && r.h > 14. { 4. } else { 1.5 })))
                .overflow_hidden()
                .bg(base)
                // every tile has its 1 px border, clear when it shows none: one added only under the pointer moved the text by a pixel
                // (a Discord report)
                .when(!head, |d| {
                    d.border_1().border_color(if lit {
                        p.text_secondary
                    } else if is_dir && !nested {
                        p.border
                    } else if nested {
                        // bright tiles side by side need a hairline between them, or they merge into one block
                        if p.dark { hsla(0., 0., 0., 0.35) } else { hsla(0., 0., 0., 0.18) }
                    } else {
                        gpui_kit::transparent_black()
                    })
                })
                .cursor_pointer()
                .on_hover(cx.listener(move |v, on: &bool, _, cx| {
                    let want = on.then_some(id);
                    if *on && v.hover != want || !*on && v.hover == Some(id) {
                        v.hover = want;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |v, ev: &ClickEvent, _, cx| v.activate(id, ev.click_count(), cx)))
                .on_mouse_down(MouseButton::Right, cx.listener(move |v, _, window, cx| v.context_menu(id, window, cx)))
                .on_mouse_down(MouseButton::Middle, cx.listener(move |v, _, _, cx| v.open_in_new_tab(id, cx)));
            // a folder's body sits behind its children: only its strip and the empty part take
            // clicks, which is the same folder either way
            let label_color = if by_folder {
                // a coloured tile: whatever reads on it, dark on the bright ambers and greens, white on the deep blues
                if dark || tile_luma(base) < 0.42 { gpui::white() } else { p.text }
            } else if is_dir {
                p.text
            } else {
                gpui::white()
            };
            let weight = t.weight(id, metric);
            let share = t.parent(id).map(|up| t.weight(up, metric)).and_then(|whole| share_text(weight, whole));
            // a folder shows its size and share after its name as far as they fit, the share first to go (issue 1217); the strip is
            // semibold, measured in the regular weight, hence the slack
            let fits = |room: f32| {
                let (name, size) = (measure(t.name(id)), measure(&format::size(weight)));
                label_parts(name + 4., size, share.as_deref().map_or(f32::INFINITY, measure), 6., room)
            };
            if head {
                let (_, with_share) = fits(r.w - 12.);
                cell = cell.px_1p5().flex().items_center().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(label_color).whitespace_nowrap().child(div().min_w_0().overflow_hidden().text_ellipsis().child(t.name(id).to_string()))
                    // (the size keeps its room: in a narrow column it was the part cut off, issue 1217)
                    .child(div().flex_shrink_0().ml_1p5().child(format::size(weight)))
                    .when_some(share.clone().filter(|_| with_share), |d, s| d.child(div().flex_shrink_0().ml_1p5().opacity(0.7).child(s)));
            } else if !is_dir && r.w > 44. && r.h > 20. {
                // the size first and the name under it when there is room: a small tile showed a cut name and no size (issue 1217)
                let two = r.h > 36.;
                cell = cell
                    .p_1()
                    .text_size(px(12.))
                    .text_color(label_color)
                    .child(div().overflow_hidden().whitespace_nowrap().child(format::size(t.weight(id, metric))))
                    .when(two, |d| d.child(div().overflow_hidden().text_ellipsis().whitespace_nowrap().opacity(0.85).child(t.name(id).to_string())));
            } else if is_dir && !head && !cells.iter().any(|c| c.2 && c.0 == id) && r.w > 44. && r.h > 20. {
                // a folder without room for its children (or one inside another folder): its name, and its size and share when they fit
                // (issue 1217: a 40 px high folder read just "z")
                let (with_size, with_share) = fits(r.w - 10.);
                cell = cell
                    .p_1()
                    .flex()
                    .items_start()
                    .text_size(px(12.))
                    .text_color(label_color)
                    .whitespace_nowrap()
                    .child(div().min_w_0().overflow_hidden().text_ellipsis().child(t.name(id).to_string()))
                    .when(with_size, |d| d.child(div().flex_shrink_0().ml_1p5().child(format::size(weight))))
                    .when_some(share.clone().filter(|_| with_share), |d, s| d.child(div().flex_shrink_0().ml_1p5().opacity(0.7).child(s)));
            }
            // every tile tells its name, size and share of its folder under the pointer, however small it is (issue 1217)
            let tip = match share {
                Some(share) => format!("{}\n{}  ·  {share}", t.name(id), format::size(weight)),
                None => format!("{}\n{}", t.name(id), format::size(weight)),
            };
            cell = cell.tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx));
            map = map.child(cell);
        }
        let this = cx.entity();
        let probe = canvas(
            move |bounds, window, cx| {
                let changed = this.update(cx, |v, cx| {
                    let ch = v.area != bounds.size;
                    if ch {
                        v.area = bounds.size;
                        cx.notify();
                    }
                    ch
                });
                if changed {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        // ---- footer: what is under the pointer
        let focus = hover.or(selected).unwrap_or(cur);
        let foot = {
            let path = t.path(focus);
            let mut s = format!("{}  ·  {}", path.to_string_lossy(), format::size(t.weight(focus, metric)));
            if t.is_dir(focus) {
                s.push_str(&format!("  ·  {}", format!("{} {}", count(t.files(focus) as u64), t!("dosya"))));
            }
            if t.skipped() > 0 && focus == 0 {
                s.push_str(&format!("  ·  {} {}", t.skipped(), t!("klasör okunamadı")));
            }
            s
        };

        v_flex()
            .size_full()
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), cx.listener(|v, _: &MouseDownEvent, _, cx| v.back(cx)))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), cx.listener(|v, _: &MouseDownEvent, _, cx| v.forward(cx)))
            .child(header)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(v_flex().w(px(430.)).flex_shrink_0().h_full().border_r_1().border_color(p.divider).child(list))
                    .child(div().relative().flex_1().min_w_0().h_full().p_2().child(div().relative().size_full().child(probe).child(map))),
            )
            .child(
                div()
                    .px_3()
                    .py_1p5()
                    .border_t_1()
                    .border_color(p.divider)
                    .text_size(px(12.))
                    .text_color(p.text_secondary)
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(foot),
            )
            .into_any_element()
    }
}

impl DiskUsageView {
    fn render_scanning(&self, p: &Palette) -> impl IntoElement {
        let (entries, bytes) = self.progress;
        let secs = self.started.elapsed().as_secs();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .child(Icon::new(L::ChartPie).size(px(40.)).text_color(p.accent))
            .child(div().text_color(p.text).child(t!("Disk kullanımı hesaplanıyor…")))
            .child(div().text_size(px(12.)).text_color(p.text_secondary).child(format!("{} {} · {} · {} s", count(entries), t!("öğe"), format::size(bytes), secs)))
            .child(div().text_size(px(12.)).text_color(p.text_tertiary).child(t!("Sekmeyi kapatmak taramayı durdurur")))
    }
}

/// Which of a folder label's size and share fit in `room` px after its name (widths in px, `gap` before each): the size when the
/// name and it fit, the share only when all three do; a label too short for the size keeps just the name (issue 1217). Pure.
fn label_parts(name: f32, size: f32, share: f32, gap: f32, room: f32) -> (bool, bool) {
    let with_size = name + gap + size;
    let size_fits = with_size <= room;
    (size_fits, size_fits && with_size + gap + share <= room)
}

/// The share `part` has of `whole`, for a tile's tooltip: whole percents written as the list beside writes them (`i18n::pct`), and
/// "<1%" for a sliver that would read 0%.
fn share_text(part: u64, whole: u64) -> Option<String> {
    if whole == 0 {
        return None;
    }
    let pct = part as f64 * 100.0 / whole as f64;
    Some(if part > 0 && pct < 1.0 { format!("<{}", crate::i18n::pct(1.0)) } else { crate::i18n::pct(pct.round() as f32) })
}

#[cfg(test)]
mod share_tests {
    #[test]
    fn a_tile_share_is_in_whole_percents_and_a_sliver_is_not_zero() {
        use super::share_text;
        use crate::i18n::pct;
        assert_eq!(share_text(9, 100), Some(pct(9.0)));
        assert_eq!(share_text(1, 1000), Some(format!("<{}", pct(1.0))));
        assert_eq!(share_text(0, 1000), Some(pct(0.0)));
        assert_eq!(share_text(5, 5), Some(pct(100.0)));
        assert_eq!(share_text(994, 1000), Some(pct(99.0)), "rounded, not cut");
        assert_eq!(share_text(5, 0), None);
    }

    #[test]
    fn a_folder_label_drops_the_share_then_the_size_and_keeps_the_name() {
        use super::label_parts;
        // name 20, size 40, share 20, gaps 6: name+size needs 66, all three 92
        assert_eq!(label_parts(20., 40., 20., 6., 200.), (true, true));
        assert_eq!(label_parts(20., 40., 20., 6., 92.), (true, true), "exactly enough");
        assert_eq!(label_parts(20., 40., 20., 6., 91.), (true, false));
        assert_eq!(label_parts(20., 40., 20., 6., 66.), (true, false));
        assert_eq!(label_parts(20., 40., 20., 6., 65.), (false, false), "too short for both keeps the name");
        assert_eq!(label_parts(20., 40., f32::INFINITY, 6., 1000.), (true, false), "no share to show");
    }
}
