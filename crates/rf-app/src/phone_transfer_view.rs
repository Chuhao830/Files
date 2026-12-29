//! The dedicated "闪传" tab: the PC-to-phone side of the Wi-Fi transfer feature. Shows the connection info and pairing code,
//! trusted phones (honestly marked online/offline), a send queue with progress, pause/resume/retry/remove, and opens the native
//! picker to send files or a whole folder. Also the page where the user sees how to connect the phone app the first time.

use std::path::PathBuf;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rf_core::format;

use crate::phone::{self, Phone, PhoneSnapshot, SendState, online};
use crate::settings::{self, Settings};
use crate::theme::corner;
use crate::t;
use crate::settings_view::button;
use crate::theme::Palette;

pub struct PhoneTransferView {
    /// `None` follows the default: collapsed once a phone has been paired, expanded before that.
    info_open: Option<bool>,
    /// The inline editor for a custom pairing address (IPv4 + port).
    edit_open: bool,
    host_input: Entity<InputState>,
    port_input: Entity<InputState>,
    board_input: Entity<TextareaState>,
    board_synced: Option<(u64, String)>,
    board_history_open: bool,
    remote_name_input: Entity<InputState>,
    remote_query_input: Entity<InputState>,
    debug_open: bool,
    debug_busy: bool,
    debug_output: String,
    adb_pair_code: Entity<InputState>,
    adb_apk_path: Entity<InputState>,
    adb_command: Entity<InputState>,
}

impl PhoneTransferView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (host, port) = {
            let s = cx.global::<Settings>();
            (s.phone_host.clone(), s.phone_port)
        };
        let host_input = cx.new(|cx| InputState::new(window, cx).placeholder("留空自动使用 Wi‑Fi 地址").default_value(host));
        let port_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("默认 53369").default_value(if port == 0 { String::new() } else { port.to_string() })
        });
        let board_input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8));
        let remote_name_input = cx.new(|cx| InputState::new(window, cx).placeholder("文件夹名 / 重命名后的新名称"));
        let remote_query_input = cx.new(|cx| InputState::new(window, cx).placeholder("搜索手机当前目录及子目录"));
        let adb_pair_code = cx.new(|cx| InputState::new(window, cx).placeholder("手机上显示的 6 位配对码"));
        let adb_apk_path = cx.new(|cx| InputState::new(window, cx).placeholder("APK 文件完整路径，如 D:\\Files_手机传输_Android.apk"));
        let adb_command = cx.new(|cx| InputState::new(window, cx).placeholder("输入 adb 命令，如 devices -l 或 shell getprop ro.product.model（可省略 adb）"));
        Self {
            info_open: None, edit_open: false, host_input, port_input, board_input, board_synced: None, board_history_open: false, remote_name_input, remote_query_input,
            debug_open: false, debug_busy: false, debug_output: String::new(),
            adb_pair_code, adb_apk_path, adb_command,
        }
    }

    fn address_editor(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let field = |label: &'static str, input: &Entity<InputState>| {
            v_flex().gap_1().child(div().text_size(px(11.)).text_color(p.text_tertiary).child(label)).child(
                div().h(px(30.)).px_2().flex().items_center().rounded(crate::theme::radius_sm()).bg(p.hover).child(crate::text_menu::input(input)),
            )
        };
        let save = cx.entity();
        let reset = cx.entity();
        let cancel = cx.entity();
        let host_for_reset = self.host_input.clone();
        let port_for_reset = self.port_input.clone();
        v_flex()
            .w_full()
            .gap_2()
            .p_2()
            .rounded(corner(px(6.)))
            .bg(p.hover.opacity(0.6))
            .child(
                h_flex().gap_3().items_end().flex_wrap()
                    .child(div().w(px(210.)).child(field("电脑地址（IPv4，留空自动）", &self.host_input)))
                    .child(div().w(px(110.)).child(field("端口（留空默认 53369）", &self.port_input)))
                    .child(button("pt-address-save", p, "保存", move |_, cx| {
                        let (host, port) = {
                            let v = save.read(cx);
                            (v.host_input.read(cx).value().to_string(), v.port_input.read(cx).value().to_string())
                        };
                        match phone::parse_address_fields(&host, &port) {
                            Ok((host, port)) => {
                                settings::update(cx, |s| {
                                    s.phone_host = host;
                                    s.phone_port = port;
                                });
                                save.update(cx, |v, cx| {
                                    v.edit_open = false;
                                    cx.notify();
                                });
                                phone::apply(cx);
                                phone::set_notice(cx, "配对地址已更新，请让手机 App 使用新地址".to_string());
                            }
                            Err(msg) => phone::set_notice(cx, msg),
                        }
                    }))
                    .child(button("pt-address-reset", p, "恢复默认", move |window, cx| {
                        settings::update(cx, |s| {
                            s.phone_host.clear();
                            s.phone_port = 0;
                        });
                        host_for_reset.update(cx, |i, cx| i.set_value("", window, cx));
                        port_for_reset.update(cx, |i, cx| i.set_value("", window, cx));
                        reset.update(cx, |v, cx| {
                            v.edit_open = false;
                            cx.notify();
                        });
                        phone::apply(cx);
                        phone::set_notice(cx, "已恢复自动配对地址".to_string());
                    }))
                    .child(button("pt-address-cancel", p, "取消", move |_, cx| {
                        cancel.update(cx, |v, cx| {
                            v.edit_open = false;
                            cx.notify();
                        });
                    })),
            )
            .child(div().text_size(px(11.)).text_color(p.text_secondary).child("留空电脑地址会自动使用当前 Wi‑Fi 地址；自定义后请确保手机能访问该地址，二维码和复制地址会同步更新。"))
            .into_any_element()
    }
}

impl Render for PhoneTransferView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_window(window);
        let snap = phone::snapshot(cx);
        let trusted_count = snap.info.as_ref().map(|i| i.2.len()).unwrap_or(0);
        let info_open = self.info_open.unwrap_or(trusted_count == 0);
        let has_info = snap.enabled && snap.problem.is_none() && snap.info.is_some();
        let toggle = has_info.then(|| {
            div()
                .id("pt-toggle-info")
                .h(px(28.))
                .px_3()
                .flex()
                .items_center()
                .rounded(crate::theme::radius_sm())
                .bg(p.hover)
                .border_1()
                .border_color(p.border)
                .text_size(px(11.))
                .text_color(p.text_secondary)
                .cursor_pointer()
                .child(if info_open { "收起" } else { "展开" })
                .on_click(cx.listener(move |this: &mut Self, _, _, cx| {
                    this.info_open = Some(!info_open);
                    cx.notify();
                }))
                .into_any_element()
        });
        let custom_address = {
            let s = cx.global::<Settings>();
            !s.phone_host.trim().is_empty() || s.phone_port != 0
        };
        let edit_button = snap.enabled.then(|| {
            let view = cx.entity();
            let edit = button("pt-edit-address", &p, "编辑地址", move |window, cx| {
                view.update(cx, |this, cx| {
                    this.edit_open = !this.edit_open;
                    if this.edit_open {
                        let (host, port) = {
                            let s = cx.global::<Settings>();
                            (s.phone_host.clone(), s.phone_port)
                        };
                        this.host_input.update(cx, |i, cx| i.set_value(host, window, cx));
                        this.port_input.update(cx, |i, cx| i.set_value(if port == 0 { String::new() } else { port.to_string() }, window, cx));
                    }
                    cx.notify();
                });
            });
            h_flex()
                .gap_2()
                .items_center()
                .child(edit)
                .when(custom_address, |d| d.child(button("pt-address-quick-reset", &p, "恢复默认", |_, cx| {
                    settings::update(cx, |s| {
                        s.phone_host.clear();
                        s.phone_port = 0;
                    });
                    phone::apply(cx);
                    phone::set_notice(cx, "已恢复自动配对地址，正在重新启动手机传输".to_string());
                })))
                .into_any_element()
        });
        if let Some(board) = &snap.board {
            let key = (board.version, board.text.clone());
            if self.board_synced.as_ref() != Some(&key) {
                self.board_synced = Some(key);
                let text = board.text.clone();
                self.board_input.update(cx, |s, cx| s.set_value(text, window, cx));
            }
        }
        let board_history_open = self.board_history_open;
        let board_entity = cx.entity();
        let edit_panel = ((has_info || snap.problem.is_some()) && self.edit_open).then(|| self.address_editor(&p, cx));
        let warnings = connection_or_warnings(&p, &snap, info_open, toggle, edit_button, edit_panel);
        let mut page = v_flex().id("phone-transfer-page").size_full().overflow_y_scroll().child(
            v_flex().w_full().max_w(px(1080.)).px_6().py_5().gap_4().child(header(&p)).children(warnings).child(wireless_debug_panel(&p, &snap, &self, cx)).children(remote_browser(&p, &snap, &self.remote_name_input, &self.remote_query_input, cx)).child(whiteboard(&p, &snap, &self.board_input, board_history_open, board_entity, cx)).children(devices(&p, &snap)).children(incoming(&p, &snap)).children(queue(&p, &snap)),
        );
        // A small top-right action to dismiss a transient notice, kept out of the content flow.
        if let Some(notice) = &snap.notice {
            let notice = notice.clone();
            page = page.child(
                v_flex().absolute().top(px(12.)).right(px(16.)).max_w(px(420.)).rounded(corner(px(8.))).bg(p.card_bg).border_1().border_color(p.border).shadow_lg().px_3().py_2().gap_1()
                    .child(div().text_size(px(12.)).text_color(p.text).child(notice))
                    .child(div().id("pt-notice-close").text_size(px(11.)).text_color(p.accent).cursor_pointer().child(t!("关闭")).on_click(cx.listener(|_, _, _, cx| phone::clear_notice(cx)))),
            );
        }
        page
    }
}

fn header(p: &Palette) -> AnyElement {
    h_flex()
        .gap_3()
        .items_center()
        .child(div().size(px(34.)).rounded(corner(px(9.))).bg(p.accent.opacity(0.14)).flex().items_center().justify_center().child(Icon::new(L::Smartphone).size(px(19.)).text_color(p.accent)))
        .child(
            v_flex().gap_0p5().child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child("闪传 · 手机与电脑互传"))
                .child(div().text_size(px(12.)).text_color(p.text_secondary).child("同一 Wi‑Fi 局域网直连，不经过云端；配对一次后手机会被记住为信任设备，不用每次扫码或输入验证码。")),
        )
        .into_any_element()
}

fn panel(p: &Palette) -> Div {
    v_flex().w_full().rounded(corner(px(10.))).border_1().border_color(p.border).bg(p.tile_bg).p_4().gap_3()
}

fn connection_or_warnings(
    p: &Palette,
    snap: &PhoneSnapshot,
    info_open: bool,
    toggle: Option<AnyElement>,
    edit_button: Option<AnyElement>,
    edit_panel: Option<AnyElement>,
) -> Vec<AnyElement> {
    let mut out = Vec::new();
    if !snap.enabled {
        out.push(
            panel(p).child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(t!("手机传输尚未开启"))).child(div().text_size(px(12.)).text_color(p.text_secondary).child(t!("开启后电脑会在当前 Wi‑Fi 启动接收与发送服务，并显示手机配对码。手机和电脑需在同一 Wi‑Fi 或手机热点。")))
                .child(h_flex().child(button("pt-enable", p, t!("开启手机传输"), |_, cx| {
                    crate::settings::update(cx, |s| s.phone_enabled = true);
                    phone::apply(cx);
                }))).into_any_element(),
        );
        return out;
    }
    if let Some(problem) = &snap.problem {
        let mut err_panel = panel(p)
            .child(h_flex().gap_2().items_center().child(Icon::new(L::TriangleAlert).size(px(16.)).text_color(p.danger)).child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(t!("手机传输尚未启动"))))
            .child(div().text_size(px(12.)).text_color(p.text_secondary).child(problem.clone()));
        let mut actions = h_flex().gap_2().items_center().child(button("pt-retry-start", p, t!("重新检查"), |_, cx| phone::apply(cx)));
        if let Some(edit) = edit_button {
            actions = actions.child(edit);
        }
        err_panel = err_panel.child(actions);
        if let Some(editor) = edit_panel {
            err_panel = err_panel.child(editor);
        }
        out.push(err_panel.into_any_element());
        return out;
    }
    let Some((url, code, _)) = &snap.info else {
        let mut waiting = panel(p).child(div().text_size(px(12.)).text_color(p.text_secondary).child(t!("正在检查网络…")));
        if let Some(edit) = edit_button {
            waiting = waiting.child(h_flex().gap_2().items_center().child(button("pt-retry-start", p, t!("重新检查"), |_, cx| phone::apply(cx))).child(edit));
        }
        if let Some(editor) = edit_panel {
            waiting = waiting.child(editor);
        }
        out.push(waiting.into_any_element());
        return out;
    };
    let mut info = panel(p);
    let mut info_head = h_flex().w_full().items_center().gap_2().child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("连接信息"));
    if let Some(toggle) = toggle {
        info_head = info_head.child(div().flex_1()).child(toggle);
    }
    info = info.child(info_head);
    if !info_open {
        info = info.child(div().text_size(px(11.)).text_color(p.text_tertiary).child("已配对过手机，连接信息已收起以节省空间；需要查看地址、配对码或二维码时点右上角「展开」。"));
        out.push(info.into_any_element());
        return out;
    }
    let url2 = url.clone();
    info = info.child(
        h_flex().gap_3().items_center().flex_wrap()
            .child(v_flex().gap_1().child(div().text_size(px(11.)).text_color(p.text_tertiary).child("电脑地址（手机 App 里填写）")).child(div().text_size(px(14.)).font_weight(FontWeight::MEDIUM).text_color(p.text).child(url.clone())))
            .child(button("pt-copy-url", p, t!("复制地址"), move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(url2.clone()))))
            .when_some(edit_button, |d, b| d.child(b)),
    );
    if let Some(editor) = edit_panel {
        info = info.child(editor);
    }
    let code2 = code.clone();
    info = info.child(
        h_flex().gap_3().items_center().flex_wrap()
            .child(v_flex().gap_1().child(div().text_size(px(11.)).text_color(p.text_tertiary).child("首次配对码（6 位数字）")).child(div().text_size(px(22.)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(code.clone())))
            .child(button("pt-copy-code", p, t!("复制配对码"), move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(code2.clone()))))
            .child(button("pt-rotate-code", p, "更换配对码", |_, cx| phone::rotate_code(cx))),
    );
    // QR code for scanning with the phone camera/browser.
    let qr = rf_phone::qr_matrix(&format!("{url}?code={code}"));
    let mut grid = v_flex().gap_0();
    for row in &qr {
        let mut line = h_flex().gap_0();
        for &dark in row {
            line = line.child(div().size(px(3.)).bg(if dark { rgb(0x111111) } else { rgb(0xffffff) }));
        }
        grid = grid.child(line);
    }
    info = info.child(
        h_flex().gap_4().items_start().flex_wrap()
            .child(div().p_2().rounded(corner(px(6.))).bg(rgb(0xffffff)).child(grid))
            .child(v_flex().gap_1().max_w(px(560.))
                .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).child("手机端第一次连接"))
                .child(div().text_size(px(12.)).text_color(p.text_secondary).child("1. 安装 Files 闪传 APK 并打开；电脑地址和配对码会长期保留，端口固定，重启电脑后不用重新输入。"))
                .child(div().text_size(px(12.)).text_color(p.text_secondary).child("2. 在 App 的「连接电脑」点「自动查找电脑」，或点「扫码连接」扫本页二维码；识别后自动填好地址和 6 位配对码并配对。"))
                .child(div().text_size(px(12.)).text_color(p.text_secondary).child("3. 配对后手机自动开启接收服务并显示在线；之后手机打开 App 会自动找到这台电脑，直接收发文件，不用再扫码或验证码。"))),
    );
    out.push(info.into_any_element());
    out
}

fn devices(p: &Palette, snap: &PhoneSnapshot) -> Vec<AnyElement> {
    let Some((_, _, trusted)) = &snap.info else { return Vec::new() };
    let mut out = Vec::new();
    let mut card = panel(p).child(
        h_flex().w_full().items_center().gap_2()
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("信任手机"))
            .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(format!("{} 台已信任", trusted.len()))),
    );
    if trusted.is_empty() {
        card = card.child(div().text_size(px(12.)).text_color(p.text_secondary).child("还没有信任手机。请先用手机 App 完成一次配对；配对成功后这台手机会出现在这里，并支持从电脑向它发送文件。"));
    }
    for (i, dev) in trusted.iter().enumerate() {
        let is_online = online(dev);
        let selected = snap.selected.as_deref() == Some(dev.id.as_str());
        let id_sel = dev.id.clone();
        let id_files = dev.id.clone();
        let id_folder = dev.id.clone();
        let id_revoke = dev.id.clone();
        let id_browse = dev.id.clone();
        let browse_name = dev.name.clone();
        let host_text = match (&dev.host, dev.recv_port) {
            (Some(h), Some(port)) => format!("{h}:{port}"),
            _ => "尚未上报接收端口".into(),
        };
        let state_text = if is_online { "在线 · 可接收电脑文件".to_string() } else if dev.recv_port.is_none() { "离线 · 需要新版手机 App 开启接收".to_string() } else { "离线 · 在手机上打开 Files 闪传 App 后自动上线".to_string() };
        card = card.child(
            v_flex().w_full().rounded(corner(px(8.))).border_1().border_color(if selected { p.accent } else { p.divider }).p_3().gap_2()
                .child(
                    h_flex().gap_2().items_center()
                        .child(Icon::new(L::Smartphone).size(px(16.)).text_color(if is_online { p.accent } else { p.text_tertiary }))
                        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(dev.name.clone()))
                        .child(div().px_2().py_0p5().rounded(corner(px(99.))).text_size(px(10.)).bg(if is_online { p.accent.opacity(0.14) } else { p.hover }).text_color(if is_online { p.accent } else { p.text_secondary }).child(if is_online { "在线" } else { "离线" }))
                        .when(selected, |d| d.child(div().text_size(px(11.)).text_color(p.accent).child("当前发送目标")))
                        .child(div().flex_1())
                        .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(host_text)),
                )
                .child(div().text_size(px(11.)).text_color(if is_online { p.text_secondary } else { p.text_tertiary }).child(state_text))
                .child(
                    h_flex().gap_2().flex_wrap()
                        .child(button(("pt-select", i), p, if selected { "已设为发送目标" } else { "设为发送目标" }, move |_, cx| phone::select_device(cx, &id_sel)))
                        .child(button(("pt-send-files", i), p, "发送文件…", move |_, cx| pick_and_send(id_files.clone(), false, cx)))
                        .child(button(("pt-send-folder", i), p, "发送文件夹…", move |_, cx| pick_and_send(id_folder.clone(), true, cx)))
                        .when(is_online, |d| d.child(button(("pt-browse-phone", i), p, "浏览手机文件", move |_, cx| phone::remote_open(cx, &id_browse, &browse_name))))
                        .child(button(("pt-revoke", i), p, t!("移除信任"), move |_, cx| phone::revoke(cx, &id_revoke))),
                ),
        );
    }
    out.push(card.into_any_element());
    out
}

fn incoming(p: &Palette, snap: &PhoneSnapshot) -> Vec<AnyElement> {
    let mut out = Vec::new();
    let finished = snap.incoming.iter().filter(|i| i.state != "receiving").count();
    let mut card = panel(p).child(
        h_flex().w_full().items_center().gap_2()
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("接收队列与记录"))
            .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(format!("{} 项", snap.incoming.len())))
            .child(div().flex_1())
            .when(finished > 0, |d| d.child(button("pt-clear-finished-incoming", p, t!("清除已完成/失败"), |_, cx| phone::clear_finished_incoming(cx)))),
    );
    card = card.child(
        h_flex().w_full().items_center().gap_2().flex_wrap()
            .child(Icon::new(L::FolderDown).size(px(14.)).text_color(p.text_tertiary))
            .child(div().text_size(px(11.)).text_color(p.text_tertiary).child("默认接收文件夹"))
            .child(div().min_w_0().flex_1().text_size(px(12.)).text_color(p.text).child(snap.inbox.clone()))
            .when(snap.inbox_custom, |d| d.child(button("pt-inbox-reset", p, "恢复默认", |_, cx| crate::settings::update(cx, |s| s.phone_inbox.clear()))))
            .child(button("pt-inbox-open", p, "打开接收文件夹", |_, cx| phone::open_inbox(cx)))
            .child(button("pt-inbox-change", p, "更改文件夹…", |_, cx| phone::pick_inbox(cx))),
    );
    if snap.incoming.is_empty() {
        card = card.child(div().text_size(px(12.)).text_color(p.text_secondary).child("还没有接收任务。在手机上选择文件发送到电脑后，这里会实时显示传输进度、速度和保存位置。"));
    }
    for item in &snap.incoming {
        let pct = if item.total == 0 {
            if item.state == "done" { 100 } else { 0 }
        } else {
            ((item.received.min(item.total) * 100) / item.total) as u32
        };
        let (status, status_color) = match item.state.as_str() {
            "done" => ("已完成".to_string(), p.accent),
            "failed" => ("失败".to_string(), p.danger),
            _ => (format!("接收中 {}%", pct), p.text),
        };
        let bar_color = if item.state == "failed" { p.danger } else { p.accent };
        let mut row = v_flex().w_full().rounded(corner(px(8.))).border_1().border_color(p.divider).p_3().gap_2().child(
            h_flex().gap_2().items_center()
                .child(Icon::new(L::File).size(px(15.)).text_color(p.text_secondary))
                .child(div().min_w_0().flex_1().text_size(px(12.)).font_weight(FontWeight::MEDIUM).child(item.name.clone()))
                .child(div().text_size(px(11.)).text_color(p.text_tertiary).child("手机 → 电脑"))
                .child(div().text_size(px(11.)).text_color(status_color).child(status)),
        );
        row = row.child(div().h(px(5.)).w_full().rounded(crate::theme::radius_full()).bg(p.divider).child(
            div().h_full().rounded(crate::theme::radius_full()).bg(bar_color).w(relative((pct as f32 / 100.).clamp(0.0, 1.0))),
        ));
        let mut meta = h_flex().gap_3().items_center().flex_wrap()
            .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(format!("{} / {}", format::size(item.received), format::size(item.total))));
        if item.state == "receiving" {
            meta = meta.child(div().text_size(px(11.)).text_color(p.text_secondary).child(if item.speed > 0 {
                format!("{}/s", format::size(item.speed))
            } else {
                "正在计算速度…".to_string()
            }));
            meta = meta.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(format!("剩余 {}", format::size(item.total.saturating_sub(item.received)))));
        }
        if item.elapsed_ms > 0 {
            meta = meta.child(div().text_size(px(11.)).text_color(p.text_secondary).child(format!("耗时 {} · 平均 {}/s", fmt_elapsed(item.elapsed_ms), format::size(item.avg_bps))));
        }
        if !item.rel.is_empty() {
            meta = meta.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(format!("目录：{}", item.rel)));
        }
        row = row.child(meta);
        if item.state == "done" && !item.path.is_empty() {
            row = row.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(format!("已保存到电脑：{}", item.path)));
        }
        if !item.sha256.is_empty() {
            let short: String = item.sha256.chars().take(16).collect();
            row = row.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(format!("SHA-256 校验：{short}…（已写入后计算，用于核对文件完整性）")));
        }
        card = card.child(row);
    }
    out.push(card.into_any_element());
    out
}

fn queue(p: &Palette, snap: &PhoneSnapshot) -> Vec<AnyElement> {
    let mut out = Vec::new();
    let finished = snap.jobs.iter().filter(|j| matches!(j.state, SendState::Done | SendState::Failed)).count();
    let mut card = panel(p).child(
        h_flex().w_full().items_center().gap_2()
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("发送队列与记录"))
            .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(format!("{} 项", snap.jobs.len())))
            .child(div().flex_1())
            .when(finished > 0, |d| d.child(button("pt-clear-finished", p, t!("清除已完成/失败"), |_, cx| phone::clear_finished(cx)))),
    );
    if snap.jobs.is_empty() {
        card = card.child(div().text_size(px(12.)).text_color(p.text_secondary).child("还没有发送任务。点击上方「发送文件… / 发送文件夹…」，或在文件列表里选中文件/文件夹后右键「发送到手机」。支持批量文件、文件夹保留目录结构、进度显示、暂停/继续、失败重试与移除。"));
    }
    let mut jobs = snap.jobs.clone();
    jobs.sort_by_key(|j| std::cmp::Reverse(j.id));
    for j in jobs {
        let id_pause = j.id;
        let id_resume = j.id;
        let id_retry = j.id;
        let id_remove = j.id;
        let pct = j.percent();
        let status_color = match j.state {
            SendState::Done => p.accent,
            SendState::Failed => p.danger,
            SendState::Paused => p.text_secondary,
            _ => p.text,
        };
        let mut row = v_flex().w_full().rounded(corner(px(8.))).border_1().border_color(p.divider).p_3().gap_2().child(
            h_flex().gap_2().items_center()
                .child(Icon::new(L::File).size(px(15.)).text_color(p.text_secondary))
                .child(div().min_w_0().flex_1().text_size(px(12.)).font_weight(FontWeight::MEDIUM).child(j.name.clone()))
                .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(format!("→ {}", j.device_name)))
                .child(div().text_size(px(11.)).text_color(status_color).child(format!("{} {}%", j.state.label(), pct))),
        );
        row = row.child(div().h(px(5.)).w_full().rounded(corner(px(99.))).bg(p.divider).child(div().h_full().rounded(corner(px(99.))).bg(if j.state == SendState::Failed { p.danger } else { p.accent }).w(relative((pct as f32 / 100.).clamp(0.0, 1.0)))));
        row = row.child(
            h_flex().gap_2().items_center().flex_wrap()
                .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(format!("{} / {}", format::size(j.sent), format::size(j.total))))
                .when(j.elapsed_ms > 0, |d| d.child(div().text_size(px(11.)).text_color(p.text_secondary).child(format!("耗时 {} · 平均 {}/s", fmt_elapsed(j.elapsed_ms), format::size(j.avg_bps)))))
                .children((!j.rel.is_empty()).then(|| div().text_size(px(11.)).text_color(p.text_tertiary).child(format!("目录：{}", j.rel))))
                .child(div().flex_1())
                .when(matches!(j.state, SendState::Queued | SendState::Sending), |d| d.child(button(("pt-pause", j.id), p, "暂停", move |_, cx| phone::pause_job(cx, id_pause))))
                .when(j.state == SendState::Paused, |d| d.child(button(("pt-resume", j.id), p, "继续", move |_, cx| phone::resume_job(cx, id_resume))))
                .when(j.state == SendState::Failed, |d| d.child(button(("pt-retry", j.id), p, "重试", move |_, cx| phone::retry_job(cx, id_retry))))
                .child(button(("pt-remove", j.id), p, "移除", move |_, cx| phone::remove_job(cx, id_remove))),
        );
        if j.state == SendState::Done && !j.remote.is_empty() {
            row = row.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(format!("已保存到手机：{}", j.remote)));
        }
        if !j.error.is_empty() {
            row = row.child(div().text_size(px(11.)).text_color(p.danger).child(format!("失败原因：{}", j.error)));
        }
        card = card.child(row);
    }
    out.push(card.into_any_element());
    out
}

fn fmt_elapsed(ms: u64) -> String {
    let secs = ms as f64 / 1000.0;
    if secs < 60.0 {
        format!("{secs:.1} 秒")
    } else {
        format!("{} 分 {:.0} 秒", ms / 60000, (ms % 60000) as f64 / 1000.0)
    }
}

fn whiteboard(p: &Palette, snap: &PhoneSnapshot, input: &Entity<TextareaState>, history_open: bool, entity: Entity<PhoneTransferView>, cx: &mut App) -> AnyElement {
    let board = snap.board.clone().unwrap_or_default();
    let input_for_copy = input.clone();
    let input_for_send = input.clone();
    let expected = board.version;
    let history = board.history.clone();
    let meta = if board.updated_by.is_empty() {
        "电脑和手机共用这一个白板框：直接改，改完点「更新白板」，另一端会自动刷新。".to_string()
    } else {
        format!("{}刚刚更新 · 版本 {}", board.updated_by, board.version)
    };
    let toggle_entity = entity.clone();
    let mut card = panel(p)
        .child(h_flex().w_full().items_center().gap_2()
            .child(Icon::new(L::ClipboardCopy).size(px(16.)).text_color(p.accent))
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("内容白板")))
        .child(div().w_full().rounded(corner(px(6.))).border_1().border_color(p.border).bg(p.card_bg).px_2().py_1().child(crate::text_menu::textarea(input)))
        .child(h_flex().gap_2().items_center().flex_wrap()
            .child(button("pt-board-send", p, "更新白板", move |_, cx| {
                let text = input_for_send.read(cx).value().to_string();
                if text.trim().is_empty() {
                    phone::set_notice(cx, "白板内容为空：请先输入文字或网址".to_string());
                } else if phone::set_board(cx, &text, Some(expected)) {
                    phone::set_notice(cx, "白板已更新，手机会自动刷新".to_string());
                } else {
                    phone::set_notice(cx, "白板已在另一端更新，已刷新为最新内容，请确认后再更新".to_string());
                }
            }))
            .child(button("pt-board-copy", p, "复制内容", move |_, cx| {
                let text = input_for_copy.read(cx).value().to_string();
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }))
            .child(button("pt-board-history", p, if history_open { "收起历史版本" } else { "历史版本" }, move |_, cx| {
                toggle_entity.update(cx, |this, cx| {
                    this.board_history_open = !history_open;
                    cx.notify();
                });
            })))
        .child(div().text_size(px(11.)).text_color(p.text_secondary).child(meta));
    if history_open {
        if history.is_empty() {
            card = card.child(div().text_size(px(11.)).text_color(p.text_tertiary).child("还没有历史版本：每次更新白板都会自动保留上一版内容。"));
        } else {
            card = card.child(
                h_flex().w_full().gap_2().items_center()
                    .child(div().flex_1().text_size(px(12.)).text_color(p.text_secondary).child(format!("历史版本（{}）", history.len())))
                    .child(button("pt-board-clear-history", p, "清空历史版本", move |_, cx| {
                        phone::clear_board_history(cx);
                        phone::set_notice(cx, "已清空全部历史版本".to_string());
                    })),
            );
            for entry in history.iter().take(20) {
                let version = entry.version;
                let entry_text = entry.text.clone();
                let snippet: String = entry.text.chars().take(60).collect();
                let label = if snippet.contains('\n') { snippet.replace('\n', " ") + "…" } else if entry.text.chars().count() > 60 { snippet + "…" } else { snippet };
                card = card.child(
                    h_flex().w_full().gap_2().items_center()
                        .child(div().flex_1().text_size(px(12.)).text_color(p.text_secondary).child(format!("v{version} · {label}")))
                        .child(button(("pt-board-restore", version as usize), p, "恢复此版本", move |_, cx| {
                            phone::restore_board(cx, version);
                            phone::set_notice(cx, "已把白板恢复到这个历史版本，另一端会自动刷新".to_string());
                        }))
                        .child(button(("pt-board-copy-version", version as usize), p, "复制", move |_, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(entry_text.clone()));
                            phone::set_notice(cx, format!("已复制历史版本 v{version} 的内容"));
                        }))
                        .child(button(("pt-board-delete-version", version as usize), p, "删除", move |_, cx| {
                            phone::delete_board_history(cx, version);
                            phone::set_notice(cx, format!("已删除历史版本 v{version}"));
                        })),
                );
            }
        }
    }
    card.into_any_element()
}

fn remote_browser(p: &Palette, snap: &PhoneSnapshot, name_input: &Entity<InputState>, query_input: &Entity<InputState>, _cx: &mut App) -> Option<AnyElement> {
    let r = &snap.remote;
    let name_for_mkdir = name_input.clone();
    let name_for_rename = name_input.clone();
    let query_for_search = query_input.clone();
    if r.device_id.is_empty() {
        return None;
    }
    let dir_label = if r.dir.is_empty() { "电脑：手机共享目录".to_string() } else { r.dir.clone() };
    let mut list = v_flex().w_full().gap_1();
    for (i, e) in r.entries.iter().enumerate() {
        let selected = r.selected.contains(&e.path);
        let mark = if e.is_dir { "📁" } else if selected { "☑" } else { "☐" };
        let size = if e.is_dir { String::new() } else { format!("  {}", format::size(e.size)) };
        let label = format!("{mark} {}{size}", e.name);
        let path = e.path.clone();
        let is_dir = e.is_dir;
        list = list.child(h_flex().w_full().child(button(("pt-remote-entry", i), p, label, move |_, cx| {
            if is_dir {
                phone::remote_load(cx, &path);
            } else {
                phone::remote_select(cx, &path);
            }
        })));
    }
    if r.loaded && r.entries.is_empty() && !r.busy {
        list = list.child(div().text_size(px(12.)).text_color(p.text_tertiary).child(if r.dir.is_empty() { "手机没有共享目录" } else { "这个文件夹是空的" }));
    }
    let parent = r.parent.clone();
    let has_dir = !r.dir.is_empty();
    let clip_hint = match &r.clipboard {
        Some(c) => format!("剪贴板：{} {} 项", if c.cut { "已剪切" } else { "已复制" }, c.paths.len()),
        None => "剪贴板：空".to_string(),
    };
    Some(
        panel(p)
            .child(h_flex().w_full().items_center().gap_2()
                .child(Icon::new(L::Smartphone).size(px(16.)).text_color(p.accent))
                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(format!("浏览手机文件 · {}", r.device_name)))
                .child(div().flex_1())
                .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(clip_hint))
                .child(button("pt-remote-close", p, "关闭", |_, cx| phone::remote_close(cx))))
            .child(div().w_full().text_size(px(12.)).text_color(p.text_secondary).child(dir_label))
            .child(h_flex().gap_2().items_center().flex_wrap()
                .child(button("pt-remote-up", p, "上一级", move |_, cx| {
                    if let Some(parent) = parent.clone() {
                        phone::remote_load(cx, &parent);
                    } else if has_dir {
                        phone::remote_load(cx, "");
                    }
                }))
                .child(button("pt-remote-refresh", p, "刷新", move |_, cx| {
                    let dir = {
                        let d = cx.try_global::<Phone>().and_then(|f| f.remote.lock().ok().map(|r| r.dir.clone())).unwrap_or_default();
                        d
                    };
                    phone::remote_load(cx, &dir);
                }))
                .child(button("pt-remote-copy", p, "复制", |_, cx| phone::remote_copy(cx, false)))
                .child(button("pt-remote-cut", p, "剪切", |_, cx| phone::remote_copy(cx, true)))
                .child(button("pt-remote-paste", p, "粘贴到手机当前目录", |_, cx| phone::remote_paste(cx)))
                .child(button("pt-remote-download", p, "下载所选到电脑", |_, cx| phone::remote_download(cx)))
                .child(button("pt-remote-upload", p, "上传电脑文件…", |_, cx| phone::remote_upload_pick(cx)))
                .child(button("pt-remote-delete", p, "删除所选", |_, cx| phone::remote_delete(cx))))
            .child(h_flex().w_full().gap_2().items_center().flex_wrap()
                .child(div().h(px(30.)).w(px(210.)).px_2().flex().items_center().rounded(crate::theme::radius_sm()).bg(p.hover).child(crate::text_menu::input(name_input)))
                .child(button("pt-remote-mkdir", p, "新建文件夹", move |_, cx| {
                    let name = name_for_mkdir.read(cx).value().to_string();
                    phone::remote_mkdir(cx, &name);
                }))
                .child(button("pt-remote-rename", p, "重命名所选", move |_, cx| {
                    let name = name_for_rename.read(cx).value().to_string();
                    phone::remote_rename_selected(cx, &name);
                })))
            .child(h_flex().w_full().gap_2().items_center().flex_wrap()
                .child(div().h(px(30.)).w(px(260.)).px_2().flex().items_center().rounded(crate::theme::radius_sm()).bg(p.hover).child(crate::text_menu::input(query_input)))
                .child(button("pt-remote-search", p, "搜索", move |_, cx| {
                    let q = query_for_search.read(cx).value().to_string();
                    phone::remote_search(cx, &q);
                }))
                .child(button("pt-remote-search-clear", p, "清除搜索", move |_, cx| phone::remote_search(cx, ""))))
            .child(div().text_size(px(11.)).text_color(if r.busy { p.accent } else { p.text_secondary }).child(r.status.clone()))
            .child(list)
            .child(div().text_size(px(11.)).text_color(p.text_tertiary).child("提示：也可以直接把电脑上的文件或文件夹拖进这个面板上传到手机当前目录。"))
            .on_drop(move |paths: &ExternalPaths, _window, cx| {
                let files = paths.paths().to_vec();
                if !files.is_empty() {
                    phone::remote_upload(cx, files);
                }
            })
            .into_any_element(),
    )
}

#[derive(Clone)]
enum DebugAct {
    Diag { url: String, port: u16, running: bool },
    Firewall(u16),
    Devices,
    Disconnect,
    Pair(String),
    Connect,
    Install(String),
    Logcat,
    Command(String),
}

impl DebugAct {
    fn run(&self) -> String {
        use crate::wireless_debug as wd;
        match self {
            DebugAct::Diag { url, port, running } => wd::diagnose(url, *port, *running),
            DebugAct::Firewall(port) => wd::allow_firewall(*port),
            DebugAct::Devices => wd::adb_devices(),
            DebugAct::Disconnect => wd::adb_disconnect(),
            DebugAct::Pair(code) => wd::adb_pair(code),
            DebugAct::Connect => wd::adb_connect_auto(),
            DebugAct::Install(path) => wd::adb_install(path),
            DebugAct::Logcat => wd::adb_logcat(),
            DebugAct::Command(cmd) => wd::adb_custom_command(cmd),
        }
    }
}

fn spawn_debug(cx: &mut App, view: Entity<PhoneTransferView>, act: DebugAct) {
    view.update(cx, |this, cx| {
        this.debug_busy = true;
        this.debug_output = "正在执行…".to_string();
        cx.notify();
    });
    cx.spawn(async move |cx| {
        let out = cx.background_executor().spawn(async move { act.run() }).await;
        let _ = cx.update(|cx| {
            view.update(cx, |this, cx| {
                this.debug_busy = false;
                this.debug_output = out;
                cx.notify();
            });
        });
    })
    .detach();
}

fn port_of_url(url: &str) -> u16 {
    url.trim_end_matches('/').rsplit(':').next().and_then(|p| p.parse::<u16>().ok()).unwrap_or(0)
}

fn output_box(id: &'static str, p: &Palette, text: &str, placeholder: &str) -> AnyElement {
    let body = if text.trim().is_empty() { placeholder.to_string() } else { text.to_string() };
    v_flex()
        .id(id)
        .w_full()
        .max_h(px(230.))
        .overflow_y_scroll()
        .p_2()
        .rounded(corner(px(6.)))
        .bg(p.hover.opacity(0.55))
        .border_1()
        .border_color(p.border)
        .children(body.lines().map(|line| div().text_size(px(11.)).text_color(p.text_secondary).child(line.to_string())))
        .into_any_element()
}

fn wireless_debug_panel(p: &Palette, snap: &PhoneSnapshot, view: &PhoneTransferView, cx: &mut Context<PhoneTransferView>) -> AnyElement {
    let open = view.debug_open;
    let entity = cx.entity();
    let toggle_entity = entity.clone();
    let header = h_flex()
        .w_full()
        .items_center()
        .gap_2()
        .child(Icon::new(L::Activity).size(px(16.)).text_color(p.accent))
        .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child("无线调试"))
        .child(div().flex_1().text_size(px(11.)).text_color(p.text_secondary).child("闪传连接自检（端口 / 局域网 / 防火墙）与 ADB 无线调试（配对 / 连接 / 装 APK / 抓日志）"))
        .child(button("pt-debug-toggle", p, if open { "收起" } else { "展开" }, move |_, cx| {
            toggle_entity.update(cx, |this, cx| {
                this.debug_open = !open;
                cx.notify();
            });
        }));
    let mut card = panel(p).child(header);
    if !open {
        return card.into_any_element();
    }
    let busy = view.debug_busy;
    let (url, port, running) = match &snap.info {
        Some((u, _, _)) => (u.clone(), port_of_url(u), true),
        None => (String::new(), 0, false),
    };
    let field = |input: &Entity<InputState>| {
        div().w_full().h(px(30.)).px_2().flex().items_center().rounded(crate::theme::radius_sm()).bg(p.hover).child(crate::text_menu::input(input).flex_1())
    };
    let mut diag_actions = h_flex().gap_2().items_center().flex_wrap();
    diag_actions = diag_actions.child(button("pt-debug-diag", p, "立即自检", {
        let e = entity.clone();
        let url = url.clone();
        move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Diag { url: url.clone(), port, running })
    }));
    diag_actions = diag_actions.child(button("pt-debug-fw", p, "放行防火墙端口", {
        let e = entity.clone();
        move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Firewall(port))
    }));
    if busy {
        diag_actions = diag_actions.child(div().text_size(px(11.)).text_color(p.accent).child("执行中…"));
    }
    card = card
        .child(diag_actions)
        .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child("ADB 无线调试（手机「开发者选项 → 无线调试」）"))
        .child(div().text_size(px(11.)).text_color(p.text_tertiary).child("不需要手动安装 adb：找不到时会自动下载官方 Android Platform Tools。顺序：手机点「使用配对码配对设备」→ 在下面只输入 6 位配对码点「配对」，电脑会自动发现手机地址并连接（手机和电脑需在同一 Wi‑Fi）。"));
    let pair_row = h_flex().gap_2().items_center().flex_wrap()
        .child(div().w(px(170.)).child(field(&view.adb_pair_code)))
        .child(button("pt-debug-pair", p, "配对（自动获取地址）", {
            let e = entity.clone();
            let code = view.adb_pair_code.clone();
            move |_, cx| {
                let c = code.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::Pair(c));
            }
        }));
    let connect_row = h_flex().gap_2().items_center().flex_wrap()
        .child(button("pt-debug-connect", p, "连接手机（自动查找）", {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Connect)
        }))
        .child(button("pt-debug-devices", p, "设备列表", {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Devices)
        }))
        .child(button("pt-debug-disconnect", p, "断开全部", {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Disconnect)
        }));
    let install_row = h_flex().gap_2().items_center().flex_wrap()
        .child(div().w(px(420.)).child(field(&view.adb_apk_path)))
        .child(button("pt-debug-install", p, "安装 APK", {
            let e = entity.clone();
            let path = view.adb_apk_path.clone();
            move |_, cx| {
                let pth = path.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::Install(pth));
            }
        }))
        .child(button("pt-debug-logcat", p, "抓取 logcat", {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Logcat)
        }));
    let command_row = h_flex().w_full().gap_2().items_center()
        .child(div().flex_1().min_w(px(200.)).child(field(&view.adb_command)))
        .child(button("pt-debug-command-run", p, "执行命令", {
            let e = entity.clone();
            let cmd = view.adb_command.clone();
            move |_, cx| {
                let c = cmd.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::Command(c));
            }
        }));
    card.child(pair_row).child(connect_row).child(install_row).child(command_row).child(output_box("pt-debug-output", p, &view.debug_output, "自检结果和 ADB 命令输出都会显示在这里。")).into_any_element()
}

fn pick_and_send(device_id: String, folder: bool, cx: &mut App) {
    let (tx, rx) = futures::channel::oneshot::channel::<Vec<PathBuf>>();
    let title = if folder { "选择要发送到手机的文件夹".to_string() } else { "选择要发送到手机的文件（可多选）".to_string() };
    rf_win::sta::run(move |owner| {
        let paths = if folder {
            rf_win::dialogs::pick(owner, &title, rf_win::dialogs::Pick::Folder).into_iter().collect::<Vec<_>>()
        } else {
            rf_win::dialogs::pick_many(owner, &title, &[("所有文件", "*.*")])
        };
        let _ = tx.send(paths);
    });
    cx.spawn(async move |cx| {
        let Ok(paths) = rx.await else { return };
        if paths.is_empty() {
            return;
        }
        let result = cx.update(|cx| phone::send_paths(cx, paths, Some(&device_id)));
        if let Err(e) = result {
            cx.update(|cx| phone::set_notice(cx, format!("发送失败：{e}")));
        }
    })
    .detach();
}
