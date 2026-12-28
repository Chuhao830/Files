//! "操作历史与撤销中心" window: every recorded operation (time, action, affected paths, result) with search, Undo/Redo and export.
//! The log itself lives in `op_history`; undo and redo act on the same stacks as Ctrl+Z / Ctrl+Y.

use gpui_kit::assets::IconName as L;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rf_core::format;

use crate::op_history::Entry;
use crate::t;
use crate::theme::{self, Palette};

pub struct HistoryView {
    entries: Vec<Entry>,
    search: Entity<InputState>,
    _sub: Subscription,
    status: Option<String>,
    focus: FocusHandle,
}

impl HistoryView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t!("搜索操作、文件或结果")));
        let sub = cx.subscribe(&search, |this: &mut Self, _, ev: &InputEvent, cx| {
            if let InputEvent::Change = ev {
                cx.notify();
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self { entries: crate::op_history::load(), search, _sub: sub, status: None, focus }
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.entries = crate::op_history::load();
        cx.notify();
    }
}

pub fn open(cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(780.), px(580.)),
            cx,
        ))),
        window_min_size: Some(size(px(560.), px(400.))),
        window_background: crate::theme::cleartype_material(WindowBackgroundAppearance::MicaBackdrop),
        ..gpui_kit::component::TitleBar::window_options()
    };
    match gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| HistoryView::new(window, cx))
    }) {
        Ok(_) => {}
        Err(e) => log::error!("history window: {e:#}"),
    }
}

impl Render for HistoryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_window(window);
        let q = rf_core::entry::fold_case(self.search.read(cx).value().trim());
        let rows: Vec<AnyElement> = self
            .entries
            .iter()
            .filter(|e| {
                q.is_empty()
                    || rf_core::entry::fold_case(&e.action).contains(&q)
                    || rf_core::entry::fold_case(&e.detail).contains(&q)
                    || rf_core::entry::fold_case(&e.result).contains(&q)
            })
            .take(400)
            .map(|e| {
                h_flex()
                    .w_full()
                    .px_3()
                    .py_2()
                    .gap_3()
                    .items_start()
                    .border_b_1()
                    .border_color(p.divider)
                    .text_size(px(12.))
                    .child(div().w(px(132.)).flex_shrink_0().text_color(p.text_secondary).child(format::datetime_full(e.time_ms)))
                    .child(div().w(px(108.)).flex_shrink_0().font_weight(FontWeight::MEDIUM).child(e.action.clone()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_color(p.text_secondary)
                            .child(e.detail.replace('\n', "  ·  ")),
                    )
                    .child(div().w(px(54.)).flex_shrink_0().text_color(p.accent).child(e.result.clone()))
                    .into_any_element()
            })
            .collect();
        let header = h_flex()
            .px_4()
            .py_3()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(p.divider)
            .child(Icon::new(L::Undo2).size(px(18.)).text_color(p.text_secondary))
            .child(div().flex_1().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(t!("操作历史与撤销中心")))
            .child(
                div()
                    .w(px(220.))
                    .h(px(30.))
                    .px_2()
                    .flex()
                    .items_center()
                    .rounded(theme::radius_sm())
                    .bg(p.hover)
                    .child(crate::text_menu::input(&self.search).appearance(false).cleanable(true)),
            )
            .child(crate::settings_view::button("hist-undo", &p, t!("撤销上一步"), {
                let view = cx.entity().clone();
                move |_, cx| {
                    crate::undo::undo(cx);
                    view.update(cx, |v, cx| v.reload(cx));
                }
            }))
            .child(crate::settings_view::button("hist-redo", &p, t!("重做"), {
                let view = cx.entity().clone();
                move |_, cx| {
                    crate::undo::redo(cx);
                    view.update(cx, |v, cx| v.reload(cx));
                }
            }))
            .child(crate::settings_view::button("hist-export", &p, t!("导出日志"), {
                let view = cx.entity().clone();
                move |_, cx| {
                    let r = crate::op_history::export();
                    view.update(cx, |v, cx| {
                        v.status = Some(match r {
                            Ok(path) => format!("{} {}", t!("已导出："), path.display()),
                            Err(e) => format!("{} {e:#}", t!("导出失败：")),
                        });
                        cx.notify();
                    });
                }
            }));
        v_flex()
            .id("history-view")
            .track_focus(&self.focus)
            .size_full()
            .child(header)
            .children(self.status.clone().map(|s| div().px_4().py_2().text_size(px(12.)).text_color(p.text_secondary).child(s)))
            .child(
                div()
                    .id("history-rows")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(rows.is_empty(), |d| {
                        d.child(div().p_6().text_size(px(12.)).text_color(p.text_secondary).child(t!("暂无操作记录")))
                    })
                    .children(rows),
            )
            .on_click(cx.listener(|this, _, _, cx| this.reload(cx)))
    }
}
