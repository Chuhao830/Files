//! The "Layout" flyout of the command bar, shaped like Files': five layout tiles, a size
//! slider, and switches for hidden items, file extensions and adaptive layout (plus our dual
//! pane and shelf). Everything applies to the current folder (remembered per folder).

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::folder_view::{FolderView, GridStyle, ViewKind, ViewMode};
use crate::t;
use crate::theme::{self, Palette};

/// Explorer's flyout uses a four-column grid. Eight views therefore occupy two rows at 476 px.
const WIDTH: f32 = 476.;

pub fn open(view: WeakEntity<FolderView>, dual: bool, shelf: bool, pos: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let owner = window.window_handle();
    let dual = Rc::new(Cell::new(dual));
    let shelf = Rc::new(Cell::new(shelf));
    let scope = Rc::new(Cell::new(0u8));
    let body: crate::flyout::Body = Rc::new(move |p, window, cx| {
        let Some(v) = view.upgrade() else { return div().into_any_element() };
        render(&v, owner, dual.clone(), shelf.clone(), scope.clone(), p, window, cx)
    });
    let explorer_style = cx.global::<crate::settings::Settings>().windows_file_explorer_theme;
    crate::flyout::toggle("layout", pos, WIDTH, body, explorer_style, window, cx);
}

fn section(p: &Palette, title: &str) -> Div {
    div().px_4().pt_3().pb_2().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(title.to_string())
}

fn divider(p: &Palette) -> Div {
    div().mt_2().h(px(1.)).w_full().bg(p.divider)
}

fn render(v: &Entity<FolderView>, owner: AnyWindowHandle, dual: Rc<Cell<bool>>, shelf: Rc<Cell<bool>>, scope: Rc<Cell<u8>>, p: &Palette, window: &mut Window, cx: &mut App) -> AnyElement {
    let (mode, style, current, hidden, compared, spacing, folder_prefs) = {
        let r = v.read(cx);
        (
            r.view_mode,
            r.grid_style,
            r.view_kind(),
            r.filter.show_hidden,
            r.is_compared(),
            r.spacing_index(),
            r.folder_view_prefs(),
        )
    };
    let s = cx.global::<crate::settings::Settings>().clone();
    let kind = current as u8;
    let global_prefs = s.view_prefs.get(kind);
    let folder_scope = scope.get() == 0;
    let effective_prefs = crate::settings::ViewPrefs::resolve(&folder_prefs, &global_prefs);
    // Global scope edits the global table itself. Its unset fields display the built-in
    // baseline; folder scope displays the merged effective value so dragging creates an
    // override from the currently visible number.
    let display_prefs = if folder_scope { effective_prefs } else { global_prefs };
    let weak = v.downgrade();

    // ---- layout tiles
    let tiles = h_flex()
        .px_4()
        .gap_2()
        .flex_wrap()
        .children(ViewKind::ALL.iter().map(|&view| {
            let on = current == view;
            let w = weak.clone();
            v_flex()
                .id(view.label_key())
                .w(px(56.))
                .h(px(64.))
                .gap_1()
                .items_center()
                .justify_center()
                .rounded(crate::theme::radius())
                .text_size(px(12.))
                .when(on, |d| d.bg(p.accent).text_color(p.accent_text))
                .when(!on, |d| d.bg(p.hover).hover(|s| s.bg(p.pressed)))
                .child(Icon::new(view.icon()).size(px(20.)))
                .child(crate::i18n::td(view.label_key()))
                .on_click(move |_, window, cx| {
                    let _ = w.update(cx, |v, cx| v.set_view_kind(view, cx));
                    window.refresh();
                })
        }));

    // ---- per-view icon/text/weight controls. Folder overrides are saved per folder; the
    // global scope edits the default used by every folder without its own value.
    let icon_value = effective_prefs
        .icon_px
        .unwrap_or_else(|| current.default_icon_px() as u16);
    let text_value = u16::from(display_prefs.text_px.unwrap_or(12));
    let weight_value = display_prefs.weight.unwrap_or(0);
    let icon_override = if folder_scope { folder_prefs.icon_px.is_some() } else { global_prefs.icon_px.is_some() };
    let text_override = if folder_scope { folder_prefs.text_px.is_some() } else { global_prefs.text_px.is_some() };
    let weight_override = if folder_scope { folder_prefs.weight.is_some() } else { global_prefs.weight.is_some() };

    let change_icon = {
        let w = weak.clone();
        let scope = scope.clone();
        move |value: u16, app: &mut App| {
            if scope.get() == 0 {
                let _ = w.update(app, |v, cx| v.set_current_icon_px(Some(value), cx));
            } else {
                crate::settings::update(app, |settings| {
                    let mut prefs = settings.view_prefs.get(kind);
                    prefs.icon_px = Some(value);
                    settings.view_prefs.set(kind, prefs);
                });
                let _ = w.update(app, |v, cx| v.refresh_view_metrics(cx));
            }
        }
    };
    let change_text = {
        let w = weak.clone();
        let scope = scope.clone();
        move |value: u16, app: &mut App| {
            let value = value as u8;
            if scope.get() == 0 {
                let _ = w.update(app, |v, cx| v.set_current_text_px(Some(value), cx));
            } else {
                crate::settings::update(app, |settings| {
                    let mut prefs = settings.view_prefs.get(kind);
                    prefs.text_px = Some(value);
                    settings.view_prefs.set(kind, prefs);
                });
                let _ = w.update(app, |v, cx| v.refresh_view_metrics(cx));
            }
        }
    };
    let change_weight = {
        let w = weak.clone();
        let scope = scope.clone();
        move |value: u8, _window: &mut Window, app: &mut App| {
            if scope.get() == 0 {
                let _ = w.update(app, |v, cx| v.set_current_name_weight(Some(value), cx));
            } else {
                crate::settings::update(app, |settings| {
                    let mut prefs = settings.view_prefs.get(kind);
                    prefs.weight = Some(value);
                    settings.view_prefs.set(kind, prefs);
                });
                let _ = w.update(app, |v, cx| v.refresh_view_metrics(cx));
            }
        }
    };
    let reset_icon = {
        let w = weak.clone();
        let scope = scope.clone();
        move |_window: &mut Window, app: &mut App| {
            if scope.get() == 0 {
                let _ = w.update(app, |v, cx| v.set_current_icon_px(None, cx));
            } else {
                crate::settings::update(app, |settings| {
                    let mut prefs = settings.view_prefs.get(kind);
                    prefs.icon_px = None;
                    settings.view_prefs.set(kind, prefs);
                });
                let _ = w.update(app, |v, cx| v.refresh_view_metrics(cx));
            }
        }
    };
    let reset_text = {
        let w = weak.clone();
        let scope = scope.clone();
        move |_window: &mut Window, app: &mut App| {
            if scope.get() == 0 {
                let _ = w.update(app, |v, cx| v.set_current_text_px(None, cx));
            } else {
                crate::settings::update(app, |settings| {
                    let mut prefs = settings.view_prefs.get(kind);
                    prefs.text_px = None;
                    settings.view_prefs.set(kind, prefs);
                });
                let _ = w.update(app, |v, cx| v.refresh_view_metrics(cx));
            }
        }
    };
    let reset_weight = {
        let w = weak.clone();
        let scope = scope.clone();
        move |_window: &mut Window, app: &mut App| {
            if scope.get() == 0 {
                let _ = w.update(app, |v, cx| v.set_current_name_weight(None, cx));
            } else {
                crate::settings::update(app, |settings| {
                    let mut prefs = settings.view_prefs.get(kind);
                    prefs.weight = Some(0);
                    settings.view_prefs.set(kind, prefs);
                });
                let _ = w.update(app, |v, cx| v.refresh_view_metrics(cx));
            }
        }
    };

    let scope_folder = scope.clone();
    let scope_global = scope.clone();
    let scope_row = h_flex()
        .mx_4()
        .mb_1()
        .gap_1()
        .p(px(3.))
        .rounded(crate::theme::radius_sm())
        .bg(p.pressed)
        .child(segment_button(p, "view-scope-folder", scope.get() == 0, t!("Bu klasör"), move |window, cx| {
            scope_folder.set(0);
            window.refresh();
        }))
        .child(segment_button(p, "view-scope-global", scope.get() == 1, t!("Tüm klasörler"), move |window, cx| {
            scope_global.set(1);
            window.refresh();
        }));

    let icon_slider = pref_slider(100 + kind as usize * 3, p, icon_value, 16, 256, cx, change_icon);
    let text_slider = pref_slider(101 + kind as usize * 3, p, text_value, 10, 24, cx, change_text);
    let weight_control = weight_segment(&format!("panel-weight-{kind}"), p, weight_value, change_weight);
    let editor = v_flex()
        .w_full()
        .pt_1()
        .pb_2()
        .child(scope_row)
        .child(pref_row(
            p,
            t!("Simge boyutu").to_string(),
            format!("{icon_value} px"),
            reset_button(p, ("view-reset-icon", kind as usize), icon_override, reset_icon),
            icon_slider,
        ))
        .child(pref_row(
            p,
            t!("Metin boyutu").to_string(),
            format!("{text_value} px"),
            reset_button(p, ("view-reset-text", kind as usize), text_override, reset_text),
            text_slider,
        ))
        .child(
            v_flex()
                .px_4()
                .py_1()
                .gap_1()
                .child(
                    h_flex()
                        .items_center()
                        .child(div().flex_1().text_size(px(12.)).text_color(p.text).child(t!("Dosya adı kalınlığı")))
                        .child(reset_button(p, ("view-reset-weight", kind as usize), weight_override, reset_weight)),
                )
                .child(weight_control),
        );

    // ---- spacing slider (gaps / padding between entries; the icon and tile sizes stay with the Size slider)
    let spacing_stops = crate::folder_view::SPACING_STEPS.len();
    let spacing_max = spacing_stops - 1;
    let spacing_cur = spacing.min(spacing_max as u8) as usize;
    let spacing_frac = spacing_cur as f32 / spacing_max as f32;
    let mut spacing_stop_row = h_flex().absolute().inset_0();
    for i in 0..spacing_stops {
        let w = weak.clone();
        spacing_stop_row = spacing_stop_row.child(
            div()
                .id(("lt-gap", i))
                .flex_1()
                .h_full()
                .cursor_pointer()
                .on_click(move |_, window, cx| {
                    let _ = w.update(cx, |v, cx| v.set_spacing(i as u8, cx));
                    window.refresh();
                }),
        );
    }
    let spacing_slider = div()
        .relative()
        .mx_4()
        .h(px(24.))
        .child(
            div()
                .absolute()
                .left(px(KNOB_R))
                .right(px(KNOB_R))
                .top(px(10.))
                .h(px(4.))
                .rounded(theme::radius_full())
                .bg(p.pressed)
                .child(div().h_full().rounded(theme::radius_full()).bg(p.accent).w(relative(spacing_frac))),
        )
        .child(
            div()
                .absolute()
                .top(px(3.))
                .left(px(knob_left(spacing_frac)))
                .size(px(KNOB_D))
                .rounded(theme::radius_full())
                .bg(p.card_bg)
                .border_1()
                .border_color(p.border)
                .child(div().m(px(4.)).size(px(8.)).rounded(theme::radius_full()).bg(p.accent)),
        )
        .child(spacing_stop_row);

    // ---- switches
    let row = |label: &str, control: AnyElement| {
        h_flex().px_4().h(px(44.)).items_center().child(div().flex_1().text_size(px(12.)).child(label.to_string())).child(control)
    };
    let w_hidden = weak.clone();
    let ext = s.show_extensions;
    let thumbs = s.show_thumbnails;
    let adaptive = s.default_view == crate::settings::DefaultView::Adaptive;
    let (d, sh) = (dual.get(), shelf.get());
    let dual2 = dual.clone();
    let shelf2 = shelf.clone();
    // the List as Explorer's: each column filled from the top, scrolled sideways (issue 170); only while the List is shown
    let columns_first = s.list_columns_first;
    let list_shown = mode == ViewMode::Grid && style == GridStyle::List;

    v_flex()
        .w_full()
        .pb_2()
        .child(section(p, t!("Sayfa düzeni")))
        .child(tiles)
        .child(divider(p))
        .child(section(p, t!("Ad ve simgeler")))
        .child(editor)
        .child(divider(p))
        .child(section(p, t!("Boşluk")))
        .child(spacing_slider)
        .child(divider(p))
        .child(row(
            t!("Gizli öğeler"),
            crate::settings_view::switch("lt-hidden", p, hidden, move |window, cx| {
                let _ = w_hidden.update(cx, |v, cx| v.toggle_hidden(cx));
                window.refresh();
            }),
        ))
        .child(row(
            t!("Dosya uzantıları"),
            crate::settings_view::switch("lt-ext", p, ext, move |window, cx| {
                crate::settings::update(cx, |s| s.show_extensions = !ext);
                window.refresh();
            }),
        ))
        // (here as well as in Settings: a switch one changes while looking at a folder, discussion 1418)
        .child(row(
            t!("Küçük resimler"),
            crate::settings_view::switch("lt-thumbs", p, thumbs, move |window, cx| {
                crate::settings::update(cx, |s| s.show_thumbnails = !thumbs);
                window.refresh();
            }),
        ))
        .when(list_shown, |d| {
            d.child(row(
                t!("Listeyi sütun sütun doldur"),
                crate::settings_view::switch("lt-colfirst", p, columns_first, move |window, cx| {
                    crate::settings::update(cx, |s| s.list_columns_first = !columns_first);
                    window.refresh();
                }),
            ))
        })
        .child(row(
            t!("Uyarlanabilir düzen"),
            crate::settings_view::switch("lt-adaptive", p, adaptive, move |window, cx| {
                crate::settings::update(cx, |s| {
                    s.default_view = if adaptive { crate::settings::DefaultView::Details } else { crate::settings::DefaultView::Adaptive }
                });
                window.refresh();
            }),
        ))
        .child(row(
            t!("Çift panel"),
            crate::settings_view::switch("lt-dual", p, d, move |window, cx| {
                dual2.set(!dual2.get());
                let _ = owner.update(cx, |_, w, cx| w.dispatch_action(Box::new(crate::actions::ToggleDualPane), cx));
                window.refresh();
            }),
        ))
        // (only while the tab is split: comparing is between its two panes)
        .when(d, |el| {
            el.child(row(
                t!("Panelleri karşılaştır"),
                crate::settings_view::switch("lt-compare", p, compared, move |window, cx| {
                    let _ = owner.update(cx, |_, w, cx| w.dispatch_action(Box::new(crate::actions::ComparePanes), cx));
                    window.refresh();
                }),
            ))
        })
        .child(row(
            t!("Raf"),
            crate::settings_view::switch("lt-shelf", p, sh, move |window, cx| {
                shelf2.set(!shelf2.get());
                let _ = owner.update(cx, |_, w, cx| w.dispatch_action(Box::new(crate::actions::ToggleShelf), cx));
                window.refresh();
            }),
        ))
        .into_any_element()
}

const SLIDER_TRACK_W: f32 = WIDTH - 32.;
const KNOB_D: f32 = 18.;
const KNOB_R: f32 = KNOB_D / 2.;
fn knob_left(frac: f32) -> f32 {
    frac.clamp(0., 1.) * (SLIDER_TRACK_W - KNOB_D)
}


fn segment_button(
    p: &Palette,
    id: impl Into<gpui::ElementId>,
    active: bool,
    label: impl Into<String>,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex_1()
        .h(px(26.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(crate::theme::radius_sm())
        .text_size(px(12.))
        .cursor_pointer()
        .when(active, |d| d.bg(p.accent).text_color(p.accent_text))
        .when(!active, |d| d.text_color(p.text_secondary).hover(|d| d.bg(p.hover)))
        .child(label.into())
        .on_click(move |_, window, cx| on_click(window, cx))
        .into_any_element()
}

pub(crate) fn reset_button(
    p: &Palette,
    id: impl Into<gpui::ElementId>,
    enabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .size(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(crate::theme::radius_sm())
        .text_color(if enabled { p.text_secondary } else { p.text_tertiary })
        .when(enabled, |d| {
            d.cursor_pointer()
                .hover(|d| d.bg(p.hover).text_color(p.text))
                .on_click(move |_, window, cx| on_click(window, cx))
        })
        .when(!enabled, |d| d.opacity(0.35))
        .child(Icon::new(L::RotateCcw).size(px(12.)))
        .into_any_element()
}

pub(crate) fn pref_row(
    p: &Palette,
    label: String,
    value: String,
    reset: AnyElement,
    slider: AnyElement,
) -> AnyElement {
    v_flex()
        .px_4()
        .py_1()
        .gap_1()
        .child(
            h_flex()
                .items_center()
                .child(div().flex_1().text_size(px(12.)).text_color(p.text).child(label))
                .child(div().mr_1().text_size(px(12.)).text_color(p.text_secondary).child(value))
                .child(reset),
        )
        .child(slider)
        .into_any_element()
}

pub(crate) fn pref_slider<F>(
    id: usize,
    p: &Palette,
    value: u16,
    min: u16,
    max: u16,
    cx: &mut App,
    apply: F,
) -> AnyElement
where
    F: Fn(u16, &mut App) + 'static,
{
    let span = (max.saturating_sub(min)) as u8;
    let position = value.clamp(min, max).saturating_sub(min) as u8;
    let get = std::rc::Rc::new(move |_: &App| position);
    let apply = std::rc::Rc::new(move |position: u8, app: &mut App| {
        apply(min + u16::from(position), app);
    });
    let spec = crate::settings_view::SliderSpec {
        id,
        max: span,
        big: 10,
        get,
        apply,
        release: None,
        full_width: true,
    };
    crate::settings_view::slider_for(
        spec,
        p,
        position,
        crate::settings_view::hg_focus(cx, id),
        crate::settings_view::slider_dragged(cx, id),
    )
}

pub(crate) fn weight_segment<F>(id_prefix: &str, p: &Palette, current: u8, on_pick: F) -> AnyElement
where
    F: Fn(u8, &mut Window, &mut App) + 'static,
{
    let labels = [
        t!("Normal"),
        t!("Orta"),
        t!("Yarı kalın"),
        t!("Kalın"),
    ];
    let pick = std::rc::Rc::new(on_pick);
    h_flex()
        .w_full()
        .gap_1()
        .p(px(2.))
        .rounded(crate::theme::radius_sm())
        .bg(p.pressed)
        .children(labels.into_iter().enumerate().map(|(i, label)| {
            let pick = pick.clone();
            segment_button(
                p,
                format!("{id_prefix}-{i}"),
                current as usize == i,
                label,
                move |window, cx| {
                    pick(i as u8, window, cx);
                },
            )
        }))
        .into_any_element()
}
