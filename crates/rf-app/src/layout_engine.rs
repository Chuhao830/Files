//! Clean Explorer layout engine — single source of truth for the eight Windows 11 views.
//!
//! All numbers come from `docs/measurements/explorer/Explorer-实测数据汇总.txt` and
//! `docs/measurements/eight-views/geometry.json` (Windows 11 UIA, 96 DPI, 100% scale).
//! No per-folder spacing option, no ad-hoc patches: layouts only consume these formulas.

pub const LIST_COL_GAP: f32 = 10.;
/// UIA: List cells are 102 px wide at x = 182, 294; icon/name inset 22 px, right margin 4 px.
pub const LIST_CELL_MIN: f32 = 102.;
pub const LIST_NAME_INSET: f32 = 22.;
pub const LIST_RIGHT_PAD: f32 = 4.;
/// Explorer rename box: measured text width + 36 px (UIA: T001.xlsx -> 83 px).
pub const RENAME_CHROME: f32 = 36.;
pub const RENAME_BOX_HEIGHT: f32 = 19.;
pub const RENAME_WRAP_LINE_H: f32 = 15.;
/// UIA: List rows are 21 px apart, first row starts 6 px under the view's top.
pub const LIST_ROW_PITCH: f32 = 21.;
pub const LIST_PAD_TOP: f32 = 6.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExplorerView {
    ExtraLarge,
    Large,
    Medium,
    Small,
    List,
    Details,
    Tiles,
    Content,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewMetrics {
    pub icon: f32,
    pub cell_w: f32,
    pub col_pitch: f32,
    pub row_pitch: f32,
}

/// Compact row heights measured with `UseCompactMode=1` (Details/List/Small/Tiles).
pub const COMPACT_ROWS: [f32; 7] = [15., 18., 21., 25., 29., 34., 39.];
/// Comfortable row heights (`UseCompactMode=0`).
pub const COMFORT_ROWS: [f32; 7] = [20., 24., 28., 32., 36., 41., 46.];

impl ExplorerView {
    /// Geometry from `geometry.json` (Explorer's default compact layout, 96 DPI).
    pub const fn metrics(self) -> ViewMetrics {
        match self {
            ExplorerView::ExtraLarge => ViewMetrics { icon: 256., cell_w: 271., col_pitch: 272., row_pitch: 277. },
            ExplorerView::Large => ViewMetrics { icon: 96., cell_w: 105., col_pitch: 119., row_pitch: 117. },
            ExplorerView::Medium => ViewMetrics { icon: 48., cell_w: 74., col_pitch: 75., row_pitch: 69. },
            ExplorerView::Small => ViewMetrics { icon: 16., cell_w: 308., col_pitch: 309., row_pitch: 21. },
            // List columns are content-sized: only the vertical pitch is fixed here.
            ExplorerView::List => ViewMetrics { icon: 16., cell_w: 0., col_pitch: 0., row_pitch: LIST_ROW_PITCH },
            ExplorerView::Details => ViewMetrics { icon: 16., cell_w: 0., col_pitch: 0., row_pitch: 21. },
            ExplorerView::Tiles => ViewMetrics { icon: 48., cell_w: 250., col_pitch: 254., row_pitch: 56. },
            ExplorerView::Content => ViewMetrics { icon: 32., cell_w: 0., col_pitch: 0., row_pitch: 48. },
        }
    }

    /// Row pitch at one of Explorer's seven compact/comfort stops.
    pub fn row_pitch_at(self, stop: usize, compact: bool) -> f32 {
        match self {
            ExplorerView::ExtraLarge | ExplorerView::Large | ExplorerView::Medium | ExplorerView::Content => {
                self.metrics().row_pitch
            }
            _ => {
                let table = if compact { &COMPACT_ROWS } else { &COMFORT_ROWS };
                table[stop.min(table.len() - 1)]
            }
        }
    }

    /// Number of columns that fit in an items view of `view_w` px (Explorer wraps left-to-right).
    pub fn columns(self, view_w: f32) -> usize {
        let m = self.metrics();
        if matches!(self, ExplorerView::List | ExplorerView::Details | ExplorerView::Content) {
            return 1;
        }
        ((view_w - 14. - 17.).max(m.cell_w) / m.col_pitch).floor().max(1.) as usize
    }
}

/// Width of one List column: never narrower than Explorer's measured 102 px cell; long names grow
/// it by the name's text width. The rename box (text + 36) starts at the 22 px name inset and may
/// use the 10 px column gap, so it clears the next column's icon without widening the column.
pub fn list_column_width(longest_name_w: f32) -> f32 {
    LIST_CELL_MIN.max(LIST_NAME_INSET + longest_name_w + LIST_RIGHT_PAD)
}

/// Width of the in-place single-line rename box for a measured text width.
pub fn rename_box_width(text_w: f32) -> f32 {
    (text_w + RENAME_CHROME).max(24.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_matches_measured_json() {
        let expect = [
            (ExplorerView::ExtraLarge, 256., 271., 272., 277.),
            (ExplorerView::Large, 96., 105., 119., 117.),
            (ExplorerView::Medium, 48., 74., 75., 69.),
            (ExplorerView::Small, 16., 308., 309., 21.),
            (ExplorerView::List, 16., 0., 0., 21.),
            (ExplorerView::Details, 16., 0., 0., 21.),
            (ExplorerView::Tiles, 48., 250., 254., 56.),
            (ExplorerView::Content, 32., 0., 0., 48.),
        ];
        for (v, icon, cell_w, col_pitch, row_pitch) in expect {
            let m = v.metrics();
            assert_eq!((m.icon, m.cell_w, m.col_pitch, m.row_pitch), (icon, cell_w, col_pitch, row_pitch), "{v:?}");
        }
    }

    #[test]
    fn list_column_and_rename_box_match_explorer_uia() {
        // UIA: "T001.xlsx" is 47 px wide in a 102 px cell; rename box 83 px.
        assert_eq!(list_column_width(47.), 102.);
        assert_eq!(rename_box_width(47.), 83.);
        // The box starts at the 22 px name inset: 22 + 83 = 105; next cell's icon is at 102 + 10 + 4 = 116.
        assert!(LIST_NAME_INSET + rename_box_width(47.) <= LIST_CELL_MIN + LIST_COL_GAP + 4. - 2.);
        // Long names grow the column instead of being clipped.
        assert_eq!(list_column_width(200.), 226.);
    }
}
