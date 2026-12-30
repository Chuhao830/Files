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
use crate::i18n::zh;
use crate::zfmt;
use crate::settings_view::button;
use crate::theme::Palette;

/// One clean input frame shared by every single-line field on this page: a single outer 1px border and the inner
/// Input with its own appearance (border/background/focus ring) turned off, so focusing never adds a second frame.
fn text_field(p: &Palette, input: &Entity<InputState>) -> Div {
    div().w_full().h(px(30.)).px_2().flex().items_center().rounded(crate::theme::radius_sm()).bg(p.hover)
        .border_1().border_color(p.border).child(crate::text_menu::input(input).appearance(false).flex_1())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DesktopTab {
    Transfer,
    Board,
    Device,
    Debug,
}

pub struct PhoneTransferView {
    tab: DesktopTab,
    blink_on: bool,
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
    debug_fold_conn: bool,
    debug_fold_apk: bool,
    debug_fold_capture: bool,
    debug_fold_apps: bool,
    debug_fold_logs: bool,
    debug_fold_commands: bool,
    debug_busy: bool,
    debug_output: String,
    adb_pair_code: Entity<InputState>,
    adb_apk_path: Entity<InputState>,
    adb_apk_pkg: String,
    adb_command: Entity<InputState>,
    adb_target: Entity<InputState>,
    adb_app_pkg: Entity<InputState>,
    adb_fav_name: Entity<InputState>,
    adb_remote_path: Entity<InputState>,
    adb_local_path: Entity<InputState>,
    adb_remote_dest: Entity<InputState>,
    adb_ports: Entity<InputState>,
    adb_logcat_filter: Entity<InputState>,
    adb_save_dir: Entity<InputState>,
    pending_save_dir: Option<String>,
    adb_history: Vec<String>,
    logcat_stream: Option<std::sync::Arc<crate::wireless_debug::LogcatStream>>,
    logcat_paused: bool,
    screenrecord_active: bool,
    confirm_action: Option<(String, DebugAct)>,
}

impl PhoneTransferView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (host, port, saved_adb_dir) = {
            let s = cx.global::<Settings>();
            (s.phone_host.clone(), s.phone_port, s.adb_save_dir.clone())
        };
        crate::wireless_debug::set_adb_save_dir(&saved_adb_dir);
        let host_input = cx.new(|cx| InputState::new(window, cx).placeholder(zh("留空自动使用 Wi‑Fi 地址")).default_value(host));
        let port_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(zh("默认 53369")).default_value(if port == 0 { String::new() } else { port.to_string() })
        });
        let board_input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8));
        let remote_name_input = cx.new(|cx| InputState::new(window, cx).placeholder(zh("文件夹名 / 重命名后的新名称")));
        let remote_query_input = cx.new(|cx| InputState::new(window, cx).placeholder(zh("搜索手机当前目录及子目录")));
        let adb_pair_code = cx.new(|cx| InputState::new(window, cx).placeholder(zh("手机上显示的 6 位配对码")));
        let adb_apk_path = cx.new(|cx| InputState::new(window, cx).placeholder(zh("APK 文件完整路径，如 D:\\Files_手机传输_Android.apk")));
        let adb_command = cx.new(|cx| InputState::new(window, cx).placeholder(zh("输入 adb 命令，如 devices -l 或 shell getprop ro.product.model（可省略 adb）")));
        let adb_target = cx.new(|cx| InputState::new(window, cx).placeholder(zh("设备序列号（查设备列表后粘贴；留空自动选择第一个在线设备）")));
        let adb_app_pkg = cx.new(|cx| InputState::new(window, cx).placeholder(zh("应用包名，如 com.tencent.mm（点「应用列表」可查看）")));
        let adb_fav_name = cx.new(|cx| InputState::new(window, cx).placeholder(zh("收藏名称（可选）")));
        let adb_remote_path = cx.new(|cx| InputState::new(window, cx).placeholder(zh("手机上的路径，如 /sdcard 或 /sdcard/DCIM")).default_value("/sdcard"));
        let adb_local_path = cx.new(|cx| InputState::new(window, cx).placeholder(zh("电脑文件/保存路径（拉取留空则存到 下载/FilesADB）")));
        let adb_remote_dest = cx.new(|cx| InputState::new(window, cx).placeholder(zh("推送到手机的目标路径（留空 /sdcard/Download/）")));
        let adb_ports = cx.new(|cx| InputState::new(window, cx).placeholder(zh("两个端口，如 8080 8080（删除时取第一个）")));
        let adb_logcat_filter = cx.new(|cx| InputState::new(window, cx).placeholder(zh("实时日志过滤关键词（如 ActivityManager 或包名，立即生效）")));
        let adb_save_dir = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(zh("留空默认：截屏到图片\\FilesADB、录屏到视频\\FilesADB、日志到桌面\\FilesADB"))
                .default_value(saved_adb_dir)
        });
        let mut view = Self {
            tab: DesktopTab::Transfer, blink_on: true,
            info_open: None, edit_open: false, host_input, port_input, board_input, board_synced: None, board_history_open: false, remote_name_input, remote_query_input,
            debug_open: false,
            debug_fold_conn: false, debug_fold_apk: false, debug_fold_capture: false, debug_fold_apps: false, debug_fold_logs: false, debug_fold_commands: false,
            debug_busy: false, debug_output: String::new(),
            adb_pair_code, adb_apk_path, adb_apk_pkg: String::new(), adb_command, adb_target, adb_app_pkg, adb_fav_name,
            adb_remote_path, adb_local_path, adb_remote_dest, adb_ports, adb_logcat_filter, adb_save_dir, pending_save_dir: None,
            adb_history: Vec::new(), logcat_stream: None, logcat_paused: false, screenrecord_active: false,
            confirm_action: None,
        };
        view.start_indicator_blink(cx);
        view
    }

    /// Drives the orange "in progress" pulse of the connection indicator. Cheap: only the
    /// indicator frame uses the flag, and the loop is detached for the lifetime of the view.
    fn start_indicator_blink(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(480)).await;
                let alive = this
                    .update(cx, |v, cx| {
                        v.blink_on = !v.blink_on;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    fn push_history(&mut self, cmd: &str) {
        let cmd = cmd.trim().to_string();
        if cmd.is_empty() {
            return;
        }
        self.adb_history.retain(|c| c != &cmd);
        self.adb_history.insert(0, cmd);
        self.adb_history.truncate(10);
    }

    fn start_logcat_poll(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(450)).await;
                let alive = this
                    .update(cx, |v, cx| {
                        let Some(stream) = v.logcat_stream.as_ref() else { return false };
                        let snap = stream.snapshot();
                        let text = if snap.is_empty() { zh("（实时日志已启动，等待输出…）").to_string() } else { snap };
                        if v.debug_output != text {
                            v.debug_output = text;
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    fn address_editor(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let field = |label: &'static str, input: &Entity<InputState>| {
            v_flex().gap_1().child(div().text_size(px(11.)).text_color(p.text_tertiary).child(label)).child(text_field(p, input))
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
                    .child(div().w(px(210.)).child(field(zh("电脑地址（IPv4，留空自动）"), &self.host_input)))
                    .child(div().w(px(110.)).child(field(zh("端口（留空默认 53369）"), &self.port_input)))
                    .child(button("pt-address-save", p, zh("保存"), move |_, cx| {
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
                                phone::set_notice(cx, zh("配对地址已更新，请让手机 App 使用新地址").to_string());
                            }
                            Err(msg) => phone::set_notice(cx, msg),
                        }
                    }))
                    .child(button("pt-address-reset", p, zh("恢复默认"), move |window, cx| {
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
                        phone::set_notice(cx, zh("已恢复自动配对地址").to_string());
                    }))
                    .child(button("pt-address-cancel", p, zh("取消"), move |_, cx| {
                        cancel.update(cx, |v, cx| {
                            v.edit_open = false;
                            cx.notify();
                        });
                    })),
            )
            .child(div().text_size(px(11.)).text_color(p.text_secondary).child(zh("留空电脑地址会自动使用当前 Wi‑Fi 地址；自定义后请确保手机能访问该地址，二维码和复制地址会同步更新。")))
            .into_any_element()
    }
}

impl Drop for PhoneTransferView {
    fn drop(&mut self) {
        if let Some(stream) = &self.logcat_stream {
            stream.stop();
        }
    }
}

fn link_presentation(p: &Palette, snap: &PhoneSnapshot, blink_on: bool) -> (Rgba, String, String) {
    let _ = p;
    let green = rgb(0x16A34A);
    let orange = if blink_on { rgb(0xF59E0B) } else { rgb(0xFDE68A) };
    let red = rgb(0xDC2626);
    let active = snap.jobs.iter().any(|j| matches!(j.state, SendState::Queued | SendState::Sending))
        || snap.incoming.iter().any(|i| i.state == "receiving");
    let online_names: Vec<String> = snap.info.as_ref().map(|i| {
        i.2.iter().filter(|d| online(d)).map(|d| d.name.clone()).collect()
    }).unwrap_or_default();
    if !snap.enabled {
        return (red, zh("未连接").to_string(), zh("手机传输未开启，请在「设置 → 闪传」中开启").to_string());
    }
    if let Some(problem) = &snap.problem {
        return (red, zh("未连接").to_string(), problem.clone());
    }
    if snap.info.is_none() {
        return (orange, zh("正在启动连接…").to_string(), zh("正在检查 Wi‑Fi 与本机地址").to_string());
    }
    if active {
        let jobs = snap.jobs.iter().filter(|j| matches!(j.state, SendState::Queued | SendState::Sending)).count();
        let recv = snap.incoming.iter().filter(|i| i.state == "receiving").count();
        let detail = match (jobs, recv) {
            (j, 0) if j > 0 => zfmt!("正在发送 {j} 项，完成后指示灯恢复绿色", j),
            (0, r) if r > 0 => zfmt!("正在接收 {r} 项，完成后指示灯恢复绿色", r),
            (j, r) => zfmt!("正在发送 {j} 项、接收 {r} 项", j, r),
        };
        return (orange, zh("传输中").to_string(), detail);
    }
    if !online_names.is_empty() {
        return (green, zh("已连接").to_string(), zfmt!("{} · 可收发文件", online_names.join("、")));
    }
    (red, zh("未连接").to_string(), zh("等待手机打开 Files 闪传 App 后自动上线").to_string())
}

fn desktop_send_panel(p: &Palette, snap: &PhoneSnapshot) -> AnyElement {
    let Some((_, _, trusted)) = &snap.info else {
        return panel(p).child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(zh("发送到手机")))
            .child(div().text_size(px(12.)).text_color(p.text_secondary).child(zh("手机传输尚未就绪，请先在「设备」页查看连接信息。")))
            .into_any_element();
    };
    let target = trusted.iter().find(|d| snap.selected.as_deref() == Some(d.id.as_str()) && online(d))
        .or_else(|| trusted.iter().find(|d| online(d)));
    let mut box_ = panel(p).child(
        h_flex().w_full().items_center().gap_2()
            .child(Icon::new(L::Send).size(px(16.)).text_color(p.accent))
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(zh("发送到手机")))
            .child(div().flex_1()),
    );
    if let Some(dev) = target {
        let id1 = dev.id.clone();
        let id2 = dev.id.clone();
        let id3 = dev.id.clone();
        let name3 = dev.name.clone();
        let host = match (&dev.host, dev.recv_port) {
            (Some(h), Some(port)) => format!("{h}:{port}"),
            _ => zh("等待手机上报接收端口").to_string(),
        };
        box_ = box_
            .child(div().text_size(px(12.)).text_color(p.text_secondary).child(zfmt!("当前发送目标：{} · {host}", dev.name, host)))
            .child(h_flex().gap_2().items_center().flex_wrap()
                .child(button("pt-send-files", p, zh("选择文件发送…"), move |_, cx| pick_and_send(id1.clone(), false, cx)))
                .child(button("pt-send-folder", p, zh("发送文件夹…"), move |_, cx| pick_and_send(id2.clone(), true, cx)))
                .child(button("pt-browse-phone", p, zh("浏览手机文件"), move |_, cx| phone::remote_open(cx, &id3, &name3))));
    } else {
        box_ = box_.child(div().text_size(px(12.)).text_color(p.text_secondary).child(zh("还没有在线手机。在手机上打开 Files 闪传 App，连接成功后这里会自动出现发送按钮。")));
    }
    box_.into_any_element()
}

fn desktop_tabs(p: &Palette, active: DesktopTab, entity: Entity<PhoneTransferView>) -> AnyElement {
    let tabs = [
        (DesktopTab::Transfer, zh("文件传输")),
        (DesktopTab::Board, zh("内容白板")),
        (DesktopTab::Device, zh("设备")),
        (DesktopTab::Debug, zh("无线调试")),
    ];
    let mut row = h_flex().w_full().h(px(40.)).px_5().gap_5().items_end().border_b_1().border_color(p.border).bg(p.content_bg);
    for (i, (tab, label)) in tabs.into_iter().enumerate() {
        let on = tab == active;
        let e = entity.clone();
        row = row.child(
            div().id(("pt-tab", i)).h_full().flex().items_center().cursor_pointer()
                .text_size(px(13.)).font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(if on { p.accent } else { p.text_secondary })
                .when(on, |d| d.border_b_2().border_color(p.accent))
                .hover(|s| s.text_color(p.text))
                .child(label)
                .on_click(move |_, _, cx| {
                    e.update(cx, |v, cx| {
                        v.tab = tab;
                        cx.notify();
                    });
                }),
        );
    }
    row.into_any_element()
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
                .child(if info_open { zh("收起") } else { zh("展开") })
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
            let edit = button("pt-edit-address", &p, zh("编辑地址"), move |window, cx| {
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
                .when(custom_address, |d| d.child(button("pt-address-quick-reset", &p, zh("恢复默认"), |_, cx| {
                    settings::update(cx, |s| {
                        s.phone_host.clear();
                        s.phone_port = 0;
                    });
                    phone::apply(cx);
                    phone::set_notice(cx, zh("已恢复自动配对地址，正在重新启动手机传输").to_string());
                })))
                .into_any_element()
        });
        if let Some(d) = self.pending_save_dir.take() {
            self.adb_save_dir.update(cx, |inp, cx| inp.set_value(d, window, cx));
        }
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
        let (dot_color, link_title, link_detail) = link_presentation(&p, &snap, self.blink_on);

        let top = h_flex().w_full().h(px(52.)).px_5().items_center().gap_3().bg(p.tile_bg).border_b_1().border_color(p.border)
            .child(div().size(px(9.)).rounded_full().bg(dot_color))
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(link_title))
            .child(div().min_w_0().flex_1().text_size(px(12.)).text_color(p.text_secondary).child(link_detail))
            .child(div().max_w(px(360.)).text_size(px(11.)).text_color(p.text_tertiary).child(zfmt!("接收文件夹：{}", snap.inbox)));

        let tabs_row = desktop_tabs(&p, self.tab, cx.entity());
        let fatal_only = !snap.enabled || snap.problem.is_some();

        let body: AnyElement = if fatal_only && !matches!(self.tab, DesktopTab::Device | DesktopTab::Debug) {
            v_flex().w_full().gap_4().children(warnings).into_any_element()
        } else {
            match self.tab {
                DesktopTab::Transfer => v_flex().w_full().gap_4()
                    .child(desktop_send_panel(&p, &snap))
                    .children(incoming(&p, &snap))
                    .children(queue(&p, &snap))
                    .children(remote_browser(&p, &snap, &self.remote_name_input, &self.remote_query_input, cx))
                    .into_any_element(),
                DesktopTab::Board => v_flex().w_full().gap_4()
                    .child(whiteboard(&p, &snap, &self.board_input, board_history_open, board_entity, cx))
                    .into_any_element(),
                DesktopTab::Device => v_flex().w_full().gap_4()
                    .children(warnings)
                    .children(devices(&p, &snap))
                    .into_any_element(),
                DesktopTab::Debug => v_flex().w_full().gap_4()
                    .child(wireless_debug_panel(&p, &snap, &self, cx, true))
                    .into_any_element(),
            }
        };

        let notice = snap.notice.clone();
        let status_text = notice.clone().unwrap_or_else(|| zh("就绪 · 同一 Wi‑Fi 局域网直连，配对一次后自动连接").to_string());
        let status_bar = h_flex().w_full().h(px(30.)).px_5().items_center().gap_2().bg(p.tile_bg).border_t_1().border_color(p.border)
            .child(Icon::new(if notice.is_some() { L::Info } else { L::CircleCheck }).size(px(13.)).text_color(if notice.is_some() { p.accent } else { p.text_tertiary }))
            .child(div().min_w_0().flex_1().text_size(px(11.)).text_color(if notice.is_some() { p.text } else { p.text_secondary }).child(status_text))
            .when(notice.is_some(), |d| d.child(div().id("pt-bottom-notice-close").cursor_pointer().text_size(px(11.)).text_color(p.accent).child(t!("关闭")).on_click(cx.listener(|_, _, _, cx| phone::clear_notice(cx)))));

        v_flex().id("phone-transfer-page").size_full().bg(p.content_bg)
            .child(top)
            .child(tabs_row)
            .child(div().id("pt-content-scroll").flex_1().min_h_0().overflow_y_scroll()
                .child(v_flex().w_full().max_w(px(1080.)).px_6().py_4().gap_4().child(body)))
            .child(status_bar)
    }
}

fn header(p: &Palette) -> AnyElement {
    h_flex()
        .gap_3()
        .items_center()
        .child(div().size(px(34.)).rounded(corner(px(9.))).bg(p.accent.opacity(0.14)).flex().items_center().justify_center().child(Icon::new(L::Smartphone).size(px(19.)).text_color(p.accent)))
        .child(
            v_flex().gap_0p5().child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(zh("闪传 · 手机与电脑互传")))
                .child(div().text_size(px(12.)).text_color(p.text_secondary).child(zh("同一 Wi‑Fi 局域网直连，不经过云端；配对一次后手机会被记住为信任设备，不用每次扫码或输入验证码。"))),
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
    let mut info_head = h_flex().w_full().items_center().gap_2().child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(zh("连接信息")));
    if let Some(toggle) = toggle {
        info_head = info_head.child(div().flex_1()).child(toggle);
    }
    info = info.child(info_head);
    if !info_open {
        info = info.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zh("已配对过手机，连接信息已收起以节省空间；需要查看地址、配对码或二维码时点右上角「展开」。")));
        out.push(info.into_any_element());
        return out;
    }
    let url2 = url.clone();
    info = info.child(
        h_flex().gap_3().items_center().flex_wrap()
            .child(v_flex().gap_1().child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zh("电脑地址（手机 App 里填写）"))).child(div().text_size(px(14.)).font_weight(FontWeight::MEDIUM).text_color(p.text).child(url.clone())))
            .child(button("pt-copy-url", p, t!("复制地址"), move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(url2.clone()))))
            .when_some(edit_button, |d, b| d.child(b)),
    );
    if let Some(editor) = edit_panel {
        info = info.child(editor);
    }
    let code2 = code.clone();
    info = info.child(
        h_flex().gap_3().items_center().flex_wrap()
            .child(v_flex().gap_1().child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zh("首次配对码（6 位数字）"))).child(div().text_size(px(22.)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(code.clone())))
            .child(button("pt-copy-code", p, t!("复制配对码"), move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(code2.clone()))))
            .child(button("pt-rotate-code", p, zh("更换配对码"), |_, cx| phone::rotate_code(cx))),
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
                .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).child(zh("手机端第一次连接")))
                .child(div().text_size(px(12.)).text_color(p.text_secondary).child(zh("1. 安装 Files 闪传 APK 并打开；电脑地址和配对码会长期保留，端口固定，重启电脑后不用重新输入。")))
                .child(div().text_size(px(12.)).text_color(p.text_secondary).child(zh("2. 在 App 的「连接电脑」点「自动查找电脑」，或点「扫码连接」扫本页二维码；识别后自动填好地址和 6 位配对码并配对。")))
                .child(div().text_size(px(12.)).text_color(p.text_secondary).child(zh("3. 配对后手机自动开启接收服务并显示在线；之后手机打开 App 会自动找到这台电脑，直接收发文件，不用再扫码或验证码。")))),
    );
    out.push(info.into_any_element());
    out
}

fn devices(p: &Palette, snap: &PhoneSnapshot) -> Vec<AnyElement> {
    let Some((_, _, trusted)) = &snap.info else { return Vec::new() };
    let mut out = Vec::new();
    let mut card = panel(p).child(
        h_flex().w_full().items_center().gap_2()
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(zh("信任手机")))
            .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zfmt!("{} 台已信任", trusted.len()))),
    );
    if trusted.is_empty() {
        card = card.child(div().text_size(px(12.)).text_color(p.text_secondary).child(zh("还没有信任手机。请先用手机 App 完成一次配对；配对成功后这台手机会出现在这里，并支持从电脑向它发送文件。")));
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
            _ => zh("尚未上报接收端口").into(),
        };
        let state_text = if is_online { zh("在线 · 可接收电脑文件").to_string() } else if dev.recv_port.is_none() { zh("离线 · 需要新版手机 App 开启接收").to_string() } else { zh("离线 · 在手机上打开 Files 闪传 App 后自动上线").to_string() };
        card = card.child(
            v_flex().w_full().rounded(corner(px(8.))).border_1().border_color(if selected { p.accent } else { p.divider }).p_3().gap_2()
                .child(
                    h_flex().gap_2().items_center()
                        .child(Icon::new(L::Smartphone).size(px(16.)).text_color(if is_online { p.accent } else { p.text_tertiary }))
                        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(dev.name.clone()))
                        .child(div().px_2().py_0p5().rounded(corner(px(99.))).text_size(px(10.)).bg(if is_online { p.accent.opacity(0.14) } else { p.hover }).text_color(if is_online { p.accent } else { p.text_secondary }).child(if is_online { zh("在线") } else { zh("离线") }))
                        .when(selected, |d| d.child(div().text_size(px(11.)).text_color(p.accent).child(zh("当前发送目标"))))
                        .child(div().flex_1())
                        .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(host_text)),
                )
                .child(div().text_size(px(11.)).text_color(if is_online { p.text_secondary } else { p.text_tertiary }).child(state_text))
                .child(
                    h_flex().gap_2().flex_wrap()
                        .child(button(("pt-select", i), p, if selected { zh("已设为发送目标") } else { zh("设为发送目标") }, move |_, cx| phone::select_device(cx, &id_sel)))
                        .child(button(("pt-send-files", i), p, zh("发送文件…"), move |_, cx| pick_and_send(id_files.clone(), false, cx)))
                        .child(button(("pt-send-folder", i), p, zh("发送文件夹…"), move |_, cx| pick_and_send(id_folder.clone(), true, cx)))
                        .when(is_online, |d| d.child(button(("pt-browse-phone", i), p, zh("浏览手机文件"), move |_, cx| phone::remote_open(cx, &id_browse, &browse_name))))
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
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(zh("接收队列与记录")))
            .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zfmt!("{} 项", snap.incoming.len())))
            .child(div().flex_1())
            .when(finished > 0, |d| d.child(button("pt-clear-finished-incoming", p, t!("清除已完成/失败"), |_, cx| phone::clear_finished_incoming(cx)))),
    );
    card = card.child(
        h_flex().w_full().items_center().gap_2().flex_wrap()
            .child(Icon::new(L::FolderDown).size(px(14.)).text_color(p.text_tertiary))
            .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zh("默认接收文件夹")))
            .child(div().min_w_0().flex_1().text_size(px(12.)).text_color(p.text).child(snap.inbox.clone()))
            .when(snap.inbox_custom, |d| d.child(button("pt-inbox-reset", p, zh("恢复默认"), |_, cx| crate::settings::update(cx, |s| s.phone_inbox.clear()))))
            .child(button("pt-inbox-open", p, zh("打开接收文件夹"), |_, cx| phone::open_inbox(cx)))
            .child(button("pt-inbox-change", p, zh("更改文件夹…"), |_, cx| phone::pick_inbox(cx))),
    );
    if snap.incoming.is_empty() {
        card = card.child(div().text_size(px(12.)).text_color(p.text_secondary).child(zh("还没有接收任务。在手机上选择文件发送到电脑后，这里会实时显示传输进度、速度和保存位置。")));
    }
    for item in &snap.incoming {
        let pct = if item.total == 0 {
            if item.state == "done" { 100 } else { 0 }
        } else {
            ((item.received.min(item.total) * 100) / item.total) as u32
        };
        let (status, status_color) = match item.state.as_str() {
            "done" => (zh("已完成").to_string(), p.accent),
            "failed" => (zh("失败").to_string(), p.danger),
            _ => (zfmt!("接收中 {}%", pct), p.text),
        };
        let bar_color = if item.state == "failed" { p.danger } else { p.progress };
        let mut row = v_flex().w_full().rounded(corner(px(8.))).border_1().border_color(p.divider).p_3().gap_2().child(
            h_flex().gap_2().items_center()
                .child(Icon::new(L::File).size(px(15.)).text_color(p.text_secondary))
                .child(div().min_w_0().flex_1().text_size(px(12.)).font_weight(FontWeight::MEDIUM).child(item.name.clone()))
                .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zh("手机 → 电脑")))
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
                zh("正在计算速度…").to_string()
            }));
            meta = meta.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zfmt!("剩余 {}", format::size(item.total.saturating_sub(item.received)))));
        }
        if item.elapsed_ms > 0 {
            meta = meta.child(div().text_size(px(11.)).text_color(p.text_secondary).child(zfmt!("耗时 {} · 平均 {}/s", fmt_elapsed(item.elapsed_ms), format::size(item.avg_bps))));
        }
        if !item.rel.is_empty() {
            meta = meta.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zfmt!("目录：{}", item.rel)));
        }
        row = row.child(meta);
        if item.state == "done" && !item.path.is_empty() {
            row = row.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zfmt!("已保存到电脑：{}", item.path)));
        }
        if !item.sha256.is_empty() {
            let short: String = item.sha256.chars().take(16).collect();
            row = row.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zfmt!("SHA-256 校验：{short}…（已写入后计算，用于核对文件完整性）", short)));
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
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(zh("发送队列与记录")))
            .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zfmt!("{} 项", snap.jobs.len())))
            .child(div().flex_1())
            .when(finished > 0, |d| d.child(button("pt-clear-finished", p, t!("清除已完成/失败"), |_, cx| phone::clear_finished(cx)))),
    );
    if snap.jobs.is_empty() {
        card = card.child(div().text_size(px(12.)).text_color(p.text_secondary).child(zh("还没有发送任务。点击上方「发送文件… / 发送文件夹…」，或在文件列表里选中文件/文件夹后右键「发送到手机」。支持批量文件、文件夹保留目录结构、进度显示、暂停/继续、失败重试与移除。")));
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
        row = row.child(div().h(px(5.)).w_full().rounded(corner(px(99.))).bg(p.divider).child(div().h_full().rounded(corner(px(99.))).bg(if j.state == SendState::Failed { p.danger } else { p.progress }).w(relative((pct as f32 / 100.).clamp(0.0, 1.0)))));
        row = row.child(
            h_flex().gap_2().items_center().flex_wrap()
                .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(format!("{} / {}", format::size(j.sent), format::size(j.total))))
                .when(j.elapsed_ms > 0, |d| d.child(div().text_size(px(11.)).text_color(p.text_secondary).child(zfmt!("耗时 {} · 平均 {}/s", fmt_elapsed(j.elapsed_ms), format::size(j.avg_bps)))))
                .children((!j.rel.is_empty()).then(|| div().text_size(px(11.)).text_color(p.text_tertiary).child(zfmt!("目录：{}", j.rel))))
                .child(div().flex_1())
                .when(matches!(j.state, SendState::Queued | SendState::Sending), |d| d.child(button(("pt-pause", j.id), p, zh("暂停"), move |_, cx| phone::pause_job(cx, id_pause))))
                .when(j.state == SendState::Paused, |d| d.child(button(("pt-resume", j.id), p, zh("继续"), move |_, cx| phone::resume_job(cx, id_resume))))
                .when(j.state == SendState::Failed, |d| d.child(button(("pt-retry", j.id), p, zh("重试"), move |_, cx| phone::retry_job(cx, id_retry))))
                .child(button(("pt-remove", j.id), p, zh("移除"), move |_, cx| phone::remove_job(cx, id_remove))),
        );
        if j.state == SendState::Done && !j.remote.is_empty() {
            row = row.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zfmt!("已保存到手机：{}", j.remote)));
        }
        if !j.error.is_empty() {
            row = row.child(div().text_size(px(11.)).text_color(p.danger).child(zfmt!("失败原因：{}", j.error)));
        }
        card = card.child(row);
    }
    out.push(card.into_any_element());
    out
}

fn fmt_elapsed(ms: u64) -> String {
    let secs = ms as f64 / 1000.0;
    if secs < 60.0 {
        format!("{:.1} {}", secs, zh("秒"))
    } else {
        format!("{} {} {:.0} {}", ms / 60000, zh("分"), (ms % 60000) as f64 / 1000.0, zh("秒"))
    }
}

fn whiteboard(p: &Palette, snap: &PhoneSnapshot, input: &Entity<TextareaState>, history_open: bool, entity: Entity<PhoneTransferView>, _cx: &mut App) -> AnyElement {
    let board = snap.board.clone().unwrap_or_default();
    let input_for_copy = input.clone();
    let input_for_send = input.clone();
    let expected = board.version;
    let history = board.history.clone();
    let meta = if board.updated_by.is_empty() {
        zh("电脑和手机共用这一个白板框：直接改，改完点「更新白板」，另一端会自动刷新。").to_string()
    } else {
        zfmt!("{}刚刚更新 · 版本 {}", board.updated_by, board.version)
    };
    let toggle_entity = entity.clone();
    let mut card = panel(p)
        .child(h_flex().w_full().items_center().gap_2()
            .child(Icon::new(L::ClipboardCopy).size(px(16.)).text_color(p.accent))
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(zh("内容白板"))))
        .child(div().w_full().rounded(corner(px(6.))).border_1().border_color(p.border).bg(p.card_bg).px_2().py_1().child(crate::text_menu::textarea(input).appearance(false).w_full()))
        .child(h_flex().gap_2().items_center().flex_wrap()
            .child(button("pt-board-send", p, zh("更新白板"), move |_, cx| {
                let text = input_for_send.read(cx).value().to_string();
                if phone::set_board(cx, &text, Some(expected)) {
                    phone::set_notice(cx, if text.is_empty() { zh("白板已清空，手机会自动同步").to_string() } else { zh("白板已更新，手机会自动刷新").to_string() });
                } else {
                    phone::set_notice(cx, zh("白板已在另一端更新，已刷新为最新内容，请确认后再更新").to_string());
                }
            }))
            .child(button("pt-board-copy", p, zh("复制内容"), move |_, cx| {
                let text = input_for_copy.read(cx).value().to_string();
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }))
            .child(button("pt-board-history", p, if history_open { zh("收起历史版本") } else { zh("历史版本") }, move |_, cx| {
                toggle_entity.update(cx, |this, cx| {
                    this.board_history_open = !history_open;
                    cx.notify();
                });
            })))
        .child(div().text_size(px(11.)).text_color(p.text_secondary).child(meta));
    if history_open {
        if history.is_empty() {
            card = card.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zh("还没有历史版本：每次更新白板都会自动保留上一版内容。")));
        } else {
            card = card.child(
                h_flex().w_full().gap_2().items_center()
                    .child(div().flex_1().text_size(px(12.)).text_color(p.text_secondary).child(zfmt!("历史版本（{}）", history.len())))
                    .child(button("pt-board-clear-history", p, zh("清空历史版本"), move |_, cx| {
                        phone::clear_board_history(cx);
                        phone::set_notice(cx, zh("已清空全部历史版本").to_string());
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
                        .child(button(("pt-board-restore", version as usize), p, zh("恢复此版本"), move |_, cx| {
                            phone::restore_board(cx, version);
                            phone::set_notice(cx, zh("已把白板恢复到这个历史版本，另一端会自动刷新").to_string());
                        }))
                        .child(button(("pt-board-copy-version", version as usize), p, zh("复制"), move |_, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(entry_text.clone()));
                            phone::set_notice(cx, zfmt!("已复制历史版本 v{version} 的内容", version));
                        }))
                        .child(button(("pt-board-delete-version", version as usize), p, zh("删除"), move |_, cx| {
                            phone::delete_board_history(cx, version);
                            phone::set_notice(cx, zfmt!("已删除历史版本 v{version}", version));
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
    let dir_label = if r.dir.is_empty() { zh("电脑：手机共享目录").to_string() } else { r.dir.clone() };
    let dir_hash = r.dir.bytes().fold(1469598103934665603u64, |h, b| (h ^ b as u64).wrapping_mul(1099511628211));
    let mut list = v_flex().w_full().gap_1().id(("pt-remote-list", dir_hash)).h(px(300.)).overflow_y_scroll().p_1();
    for (i, e) in r.entries.iter().enumerate() {
        let selected = r.selected.contains(&e.path);
        let size = if e.is_dir { String::new() } else { format!("  {}", format::size(e.size)) };
        let label = format!("{}{size}", e.name);
        let path_check = e.path.clone();
        let path = e.path.clone();
        let is_dir = e.is_dir;
        list = list.child(h_flex().w_full().gap_2().items_center()
            .child(button(("pt-remote-check", i), p, if selected { zh("已选") } else { zh("选择") }, move |_, cx| phone::remote_select(cx, &path_check)))
            .child(div().flex_1().min_w_0().child(button(("pt-remote-entry", i), p, label, move |_, cx| {
                if is_dir {
                    phone::remote_load(cx, &path);
                } else {
                    phone::remote_select(cx, &path);
                }
            }))));
    }
    if r.loaded && r.entries.is_empty() && !r.busy {
        list = list.child(div().text_size(px(12.)).text_color(p.text_tertiary).child(if r.dir.is_empty() { zh("手机没有共享目录") } else { zh("这个文件夹是空的") }));
    }
    let parent = r.parent.clone();
    let has_dir = !r.dir.is_empty();
    let clip_hint = match &r.clipboard {
        Some(c) => zfmt!("剪贴板：{} {} 项", if c.cut { zh("已剪切") } else { zh("已复制") }, c.paths.len()),
        None => zh("剪贴板：空").to_string(),
    };
    Some(
        panel(p)
            .child(h_flex().w_full().items_center().gap_2()
                .child(Icon::new(L::Smartphone).size(px(16.)).text_color(p.accent))
                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(zfmt!("浏览手机文件 · {}", r.device_name)))
                .child(div().flex_1())
                .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(clip_hint))
                .child(button("pt-remote-hidden", p, if r.show_hidden { zh("显示隐藏文件：开") } else { zh("显示隐藏文件：关") }, |_, cx| phone::remote_toggle_hidden(cx)))
                .child(button("pt-remote-close", p, zh("关闭"), |_, cx| phone::remote_close(cx))))
            .child(div().w_full().text_size(px(12.)).text_color(p.text_secondary).child(dir_label))
            .child(h_flex().gap_2().items_center().flex_wrap()
                .child(button("pt-remote-up", p, zh("上一级"), move |_, cx| {
                    if let Some(parent) = parent.clone() {
                        phone::remote_load(cx, &parent);
                    } else if has_dir {
                        phone::remote_load(cx, "");
                    }
                }))
                .child(button("pt-remote-refresh", p, zh("刷新"), move |_, cx| {
                    let dir = {
                        let d = cx.try_global::<Phone>().and_then(|f| f.remote.lock().ok().map(|r| r.dir.clone())).unwrap_or_default();
                        d
                    };
                    phone::remote_load(cx, &dir);
                }))
                .child(button("pt-remote-copy", p, zh("复制"), |_, cx| phone::remote_copy(cx, false)))
                .child(button("pt-remote-cut", p, zh("剪切"), |_, cx| phone::remote_copy(cx, true)))
                .child(button("pt-remote-paste", p, zh("粘贴到手机当前目录"), |_, cx| phone::remote_paste(cx)))
                .child(button("pt-remote-download", p, zh("下载所选到电脑"), |_, cx| phone::remote_download(cx)))
                .child(button("pt-remote-upload", p, zh("上传电脑文件…"), |_, cx| phone::remote_upload_pick(cx)))
                .child(button("pt-remote-delete", p, zh("删除所选"), |_, cx| phone::remote_delete(cx))))
            .child(h_flex().w_full().gap_2().items_center().flex_wrap()
                .child(div().w(px(250.)).child(text_field(p, name_input)))
                .child(button("pt-remote-mkdir", p, zh("新建文件夹"), move |_, cx| {
                    let name = name_for_mkdir.read(cx).value().to_string();
                    phone::remote_mkdir(cx, &name);
                }))
                .child(button("pt-remote-rename", p, zh("重命名所选"), move |_, cx| {
                    let name = name_for_rename.read(cx).value().to_string();
                    phone::remote_rename_selected(cx, &name);
                })))
            .child(h_flex().w_full().gap_2().items_center().flex_wrap()
                .child(div().w(px(320.)).child(text_field(p, query_input)))
                .child(button("pt-remote-search", p, zh("搜索"), move |_, cx| {
                    let q = query_for_search.read(cx).value().to_string();
                    phone::remote_search(cx, &q);
                }))
                .child(button("pt-remote-search-clear", p, zh("清除搜索"), move |_, cx| phone::remote_search(cx, ""))))
            .child(div().text_size(px(11.)).text_color(if r.busy { p.accent } else { p.text_secondary }).child(r.status.clone()))
            .child(list)
            .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zh("提示：也可以直接把电脑上的文件或文件夹拖进这个面板上传到手机当前目录。")))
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
    Target(String),
    Reconnect,
    InstallMode(String, String),
    Apps,
    AppAction(String, String),
    DeviceInfo,
    Screenshot,
    RecordStart,
    RecordStop,
    FileLs(String),
    Pull(String, String),
    Push(String, String),
    CrashZip,
    Perf(String),
    Ports(String, String),
    Scrcpy,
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
            DebugAct::Target(serial) => wd::adb_set_target(serial),
            DebugAct::Reconnect => wd::adb_reconnect_saved(),
            DebugAct::InstallMode(path, mode) => wd::adb_install_mode(path, mode),
            DebugAct::Apps => wd::adb_app_list(),
            DebugAct::AppAction(pkg, action) => wd::adb_app_action(pkg, action),
            DebugAct::DeviceInfo => wd::adb_device_info(),
            DebugAct::Screenshot => wd::adb_screenshot(),
            DebugAct::RecordStart => wd::adb_screenrecord_start(),
            DebugAct::RecordStop => wd::adb_screenrecord_stop(),
            DebugAct::FileLs(path) => wd::adb_remote_ls(path),
            DebugAct::Pull(remote, local) => wd::adb_remote_pull(remote, local),
            DebugAct::Push(local, remote) => wd::adb_remote_push(local, remote),
            DebugAct::CrashZip => wd::adb_collect_crash(),
            DebugAct::Perf(pkg) => wd::adb_perf(pkg),
            DebugAct::Ports(action, ports) => wd::adb_ports(action, ports),
            DebugAct::Scrcpy => wd::adb_start_scrcpy(),
        }
    }
}

fn spawn_debug(cx: &mut App, view: Entity<PhoneTransferView>, act: DebugAct) {
    view.update(cx, |this, cx| {
        this.debug_busy = true;
        this.debug_output = zh("正在执行…").to_string();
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
        .max_h(px(300.))
        .overflow_y_scroll()
        .p_2()
        .rounded(corner(px(6.)))
        .bg(p.hover.opacity(0.55))
        .border_1()
        .border_color(p.border)
        .children(body.lines().map(|line| {
            let low = line.to_lowercase();
            let crash = low.contains("fatal exception") || low.contains("androidruntime") || low.contains("anr in") || low.contains("error") || low.contains("failed") || low.contains("exception") || line.contains("失败");
            div().text_size(px(11.)).text_color(if crash { p.danger } else { p.text_secondary }).child(line.to_string())
        }))
        .into_any_element()
}

#[derive(Clone, Copy)]
enum DebugGroup {
    Conn,
    Apk,
    Capture,
    Apps,
    Logs,
    Commands,
}

fn debug_group_header(
    id: &'static str,
    p: &Palette,
    title: &'static str,
    open: bool,
    entity: Entity<PhoneTransferView>,
    group: DebugGroup,
) -> AnyElement {
    h_flex()
        .id(id)
        .w_full()
        .items_center()
        .gap_2()
        .px_2()
        .py_2()
        .rounded(corner(px(6.)))
        .bg(p.hover.opacity(0.45))
        .border_1()
        .border_color(p.border)
        .cursor_pointer()
        .child(Icon::new(if open { L::ChevronUp } else { L::ChevronDown }).size(px(12.)).text_color(p.text_secondary))
        .child(div().flex_1().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(title))
        .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(if open { zh("收起") } else { zh("展开") }))
        .on_click(move |_, _, cx| {
            entity.update(cx, |v, cx| {
                match group {
                    DebugGroup::Conn => v.debug_fold_conn = !v.debug_fold_conn,
                    DebugGroup::Apk => v.debug_fold_apk = !v.debug_fold_apk,
                    DebugGroup::Capture => v.debug_fold_capture = !v.debug_fold_capture,
                    DebugGroup::Apps => v.debug_fold_apps = !v.debug_fold_apps,
                    DebugGroup::Logs => v.debug_fold_logs = !v.debug_fold_logs,
                    DebugGroup::Commands => v.debug_fold_commands = !v.debug_fold_commands,
                }
                cx.notify();
            });
        })
        .into_any_element()
}

fn wireless_debug_panel(p: &Palette, snap: &PhoneSnapshot, view: &PhoneTransferView, cx: &mut Context<PhoneTransferView>, force_open: bool) -> AnyElement {
    let open = force_open || view.debug_open;
    let entity = cx.entity();
    let toggle_entity = entity.clone();
    let header = h_flex()
        .w_full()
        .items_center()
        .gap_2()
        .child(Icon::new(L::Activity).size(px(16.)).text_color(p.accent))
        .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(zh("无线调试")))
        .child(div().flex_1().text_size(px(11.)).text_color(p.text_secondary).child(zh("闪传连接自检 + ADB 无线调试工具箱")))
        .when(!force_open, |d| d.child(button("pt-debug-toggle", p, if open { zh("收起") } else { zh("展开") }, move |_, cx| {
            toggle_entity.update(cx, |this, cx| {
                this.debug_open = !open;
                cx.notify();
            });
        })));
    let mut card = panel(p).child(header);
    if !open {
        return card.into_any_element();
    }
    let busy = view.debug_busy;
    let (url, port, running) = match &snap.info {
        Some((u, _, _)) => (u.clone(), port_of_url(u), true),
        None => (String::new(), 0, false),
    };
    let field = |input: &Entity<InputState>| text_field(p, input);
    let sec = |title: &'static str| div().w_full().pt_1().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(title);
    let hint = |text: &'static str| div().w_full().text_size(px(11.)).text_color(p.text_tertiary).child(text);

    let (status_color, device_line, status_note) = if running {
        (rgb(0x16A34A), zfmt!("当前设备：{url}", url), zh("闪传服务运行中，可在下方自检或连接手机。").to_string())
    } else {
        (rgb(0xDC2626), zh("当前设备：未连接").to_string(), zh("闪传服务未运行，请先在「设备」页开启手机传输。").to_string())
    };
    let mut overview = h_flex().w_full().gap_2().items_center().flex_wrap()
        .child(div().flex_1().min_w(px(260.)).child(
            v_flex().gap_0p5()
                .child(h_flex().gap_2().items_center()
                    .child(div().size(px(8.)).rounded(corner(px(99.))).bg(status_color))
                    .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(device_line)))
                .child(div().text_size(px(11.)).text_color(p.text_secondary).child(status_note))
        ))
        .child(button("pt-debug-diag", p, zh("立即自检"), {
            let e = entity.clone();
            let url = url.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Diag { url: url.clone(), port, running })
        }))
        .child(button("pt-debug-fw", p, zh("放行防火墙端口"), {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Firewall(port))
        }))
        .child(button("pt-debug-connect", p, zh("连接手机（自动查找）"), {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Connect)
        }))
        .child(button("pt-debug-devices", p, zh("设备列表"), {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Devices)
        }));
    if busy {
        overview = overview.child(div().text_size(px(11.)).text_color(p.accent).child(zh("执行中…")));
    }
    card = card.child(overview);
    let pair_code_row = h_flex().w_full().gap_2().items_center()
        .child(div().w(px(190.)).child(field(&view.adb_pair_code)))
        .child(button("pt-debug-pair", p, zh("配对（自动获取地址）"), {
            let e = entity.clone();
            let code = view.adb_pair_code.clone();
            move |_, cx| {
                let c = code.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::Pair(c));
            }
        }));
    let target_row = h_flex().w_full().gap_2().items_center()
        .child(div().flex_1().min_w(px(240.)).child(field(&view.adb_target)))
        .child(button("pt-debug-target", p, zh("设为当前设备"), {
            let e = entity.clone();
            let input = view.adb_target.clone();
            move |_, cx| {
                let s = input.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::Target(s));
            }
        }));
    let connect_row = h_flex().gap_2().items_center().flex_wrap()
        .child(button("pt-debug-reconnect", p, zh("自动重连上次设备"), {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Reconnect)
        }))
        .child(button("pt-debug-disconnect", p, zh("断开全部"), {
            let e = entity.clone();
            move |_, cx| {
                let act = DebugAct::Disconnect;
                e.update(cx, |v, cx| {
                    v.confirm_action = Some((zh("确定断开所有 ADB 无线连接吗？").to_string(), act));
                    cx.notify();
                });
            }
        }));

    // APK install options: dragging a .apk onto the path box fills the full path and reads its package name.
    let apk_drop_entity = entity.clone();
    let apk_drop_input = view.adb_apk_path.clone();
    let mut install_path_row = v_flex().w_full().gap_1()
        .child(h_flex().w_full().gap_2().items_center()
            .child(div().flex_1().min_w(px(260.)).child(field(&view.adb_apk_path)))
            .child(button("pt-debug-apk-detect", p, zh("识别包名"), {
                let e = entity.clone();
                let input = view.adb_apk_path.clone();
                move |_, cx| {
                    let path = input.read(cx).value().trim().trim_matches('"').to_string();
                    let pkg = crate::wireless_debug::apk_package_name(&path);
                    e.update(cx, |v, cx| {
                        v.adb_apk_pkg = pkg.clone().map(|k| zfmt!("已识别包名：{k}", k)).unwrap_or_else(|| zh("未识别到包名，请确认是有效的 .apk 文件").to_string());
                        cx.notify();
                    });
                }
            })))
        .child(div().w_full().text_size(px(11.)).text_color(if view.adb_apk_pkg.starts_with(zh("已识别")) { p.accent } else { p.text_tertiary }).child(if view.adb_apk_pkg.is_empty() { zh("支持把 .apk 文件拖到这里：自动填入完整路径并识别包名，再手动点击安装。").to_string() } else { view.adb_apk_pkg.clone() }))
        .on_drop(move |paths: &ExternalPaths, window, cx| {
            let Some(path) = paths.paths().iter().find(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("apk"))).cloned() else {
                apk_drop_entity.update(cx, |v, cx| { v.adb_apk_pkg = zh("请拖入 .apk 文件").to_string(); cx.notify(); });
                return;
            };
            let full = path.to_string_lossy().to_string();
            let pkg = crate::wireless_debug::apk_package_name(&full);
            apk_drop_input.update(cx, |inp, cx| inp.set_value(full.clone(), window, cx));
            phone::set_notice(cx, zfmt!("已填入 APK 路径：{full}", full));
            apk_drop_entity.update(cx, |v, cx| {
                v.adb_apk_pkg = pkg.map(|k| zfmt!("已识别包名：{k}", k)).unwrap_or_else(|| zh("已填入路径，但未能识别包名").to_string());
                cx.notify();
            });
        });
    let install_row = h_flex().w_full().gap_2().items_center().flex_wrap()
        .child(button("pt-debug-install", p, zh("普通安装"), {
            let e = entity.clone();
            let path = view.adb_apk_path.clone();
            move |_, cx| {
                let pth = path.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::Install(pth));
            }
        }))
        .child(button("pt-debug-install-keep", p, zh("覆盖安装（保留数据）"), {
            let e = entity.clone();
            let path = view.adb_apk_path.clone();
            move |_, cx| {
                let pth = path.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::InstallMode(pth, "keep".to_string()));
            }
        }))
        .child(button("pt-debug-install-reinstall", p, zh("卸载后重装"), {
            let e = entity.clone();
            let path = view.adb_apk_path.clone();
            move |_, cx| {
                let pth = path.read(cx).value().to_string();
                e.update(cx, |v, cx| {
                    v.confirm_action = Some((zh("将卸载已安装的同包名应用并重新安装（会清除该应用数据），确定继续吗？").to_string(), DebugAct::InstallMode(pth, "reinstall".to_string())));
                    cx.notify();
                });
            }
        }))
        .child(button("pt-debug-install-launch", p, zh("安装并启动"), {
            let e = entity.clone();
            let path = view.adb_apk_path.clone();
            move |_, cx| {
                let pth = path.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::InstallMode(pth, "launch".to_string()));
            }
        }));

    // Manual command + favorites + history
    let command_input_row = h_flex().w_full().gap_2().items_center()
        .child(div().flex_1().min_w(px(260.)).child(field(&view.adb_command)));
    let command_row = h_flex().w_full().gap_2().items_center().flex_wrap()
        .child(div().w(px(200.)).child(field(&view.adb_fav_name)))
        .child(button("pt-debug-command-run", p, zh("执行命令"), {
            let e = entity.clone();
            let cmd = view.adb_command.clone();
            move |_, cx| {
                let c = cmd.read(cx).value().to_string();
                let c2 = c.clone();
                e.update(cx, |v, cx| {
                    v.push_history(&c2);
                    cx.notify();
                });
                spawn_debug(cx, e.clone(), DebugAct::Command(c));
            }
        }))
        .child(button("pt-debug-fav-save", p, zh("收藏命令"), {
            let e = entity.clone();
            let name_in = view.adb_fav_name.clone();
            let cmd_in = view.adb_command.clone();
            move |_, cx| {
                let name = name_in.read(cx).value().to_string();
                let cmd = cmd_in.read(cx).value().to_string();
                let msg = crate::wireless_debug::adb_favorite_save(&name, &cmd);
                e.update(cx, |v, cx| {
                    v.debug_output = msg;
                    cx.notify();
                });
            }
        }));
    let mut fav_row = h_flex().w_full().gap_2().items_center().flex_wrap().child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zh("收藏：")));
    let favs = crate::wireless_debug::adb_favorites();
    if favs.is_empty() {
        fav_row = fav_row.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zh("还没有收藏的命令")));
    }
    for (i, fav) in favs.iter().enumerate() {
        let e = entity.clone();
        let cmd = fav.command.clone();
        let cmd_input = view.adb_command.clone();
        fav_row = fav_row.child(button(("pt-fav-fill", i), p, fav.name.clone(), move |window, cx| {
            cmd_input.update(cx, |inp, cx| inp.set_value(cmd.clone(), window, cx));
            let msg = zfmt!("已填入收藏命令：{}（需要时点「执行命令」）", cmd);
            phone::set_notice(cx, msg.clone());
            e.update(cx, |v, cx| {
                v.debug_output = msg;
                cx.notify();
            });
        }));
        let e = entity.clone();
        let name = fav.name.clone();
        fav_row = fav_row.child(button(("pt-fav-del", i), p, zh("删"), move |_, cx| {
            let msg = crate::wireless_debug::adb_favorite_delete(&name);
            e.update(cx, |v, cx| {
                v.debug_output = msg;
                cx.notify();
            });
        }));
    }
    let mut hist_row = h_flex().w_full().gap_2().items_center().flex_wrap().child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zh("历史：")));
    if view.adb_history.is_empty() {
        hist_row = hist_row.child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zh("执行过的命令会出现在这里")));
    }
    for (i, hist) in view.adb_history.iter().enumerate() {
        let input = view.adb_command.clone();
        let cmd = hist.clone();
        let label: String = if cmd.chars().count() > 26 { cmd.chars().take(26).collect::<String>() + "…" } else { cmd.clone() };
        hist_row = hist_row.child(button(("pt-hist", i), p, label, move |window, cx| {
            input.update(cx, |inp, cx| inp.set_value(cmd.clone(), window, cx));
        }));
    }

    // Live logcat
    let logcat_live = view.logcat_stream.is_some();
    let stream_opt = view.logcat_stream.clone();
    let paused_now = view.logcat_paused;
    let logcat_filter_row = h_flex().w_full().gap_2().items_center()
        .child(div().flex_1().min_w(px(260.)).child(field(&view.adb_logcat_filter)));
    let logcat_row1 = h_flex().w_full().gap_2().items_center().flex_wrap()
        .child(button("pt-debug-logcat-once", p, zh("抓取一次 logcat"), {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Logcat)
        }))
        .child(button("pt-debug-logcat-live", p, if logcat_live { zh("停止实时日志") } else { zh("开始实时日志") }, {
            let e = entity.clone();
            let filter_in = view.adb_logcat_filter.clone();
            let stream_opt = view.logcat_stream.clone();
            move |_, cx| {
                if let Some(stream) = stream_opt.clone() {
                    stream.stop();
                    let tail = zfmt!("{}\n\n（已停止实时日志）", stream.snapshot());
                    e.update(cx, |v, cx| {
                        v.logcat_stream = None;
                        v.logcat_paused = false;
                        v.debug_output = tail;
                        cx.notify();
                    });
                } else {
                    let f = filter_in.read(cx).value().to_string();
                    let e2 = e.clone();
                    cx.spawn(async move |cx| {
                        let res = cx.background_executor().spawn(async move { crate::wireless_debug::logcat_start(f) }).await;
                        let _ = cx.update(|cx| {
                            e2.update(cx, |v, cx| {
                                match res {
                                    Ok(stream) => {
                                        v.logcat_stream = Some(stream);
                                        v.logcat_paused = false;
                                        v.debug_output = zh("（实时日志已启动，等待输出…）").to_string();
                                        v.start_logcat_poll(cx);
                                    }
                                    Err(err) => v.debug_output = err,
                                }
                                cx.notify();
                            });
                        });
                    })
                    .detach();
                }
            }
        }));
    let logcat_row2 = h_flex().w_full().gap_2().items_center().flex_wrap()
        .child(button("pt-debug-logcat-apply-filter", p, zh("应用过滤"), {
            let filter_in = view.adb_logcat_filter.clone();
            let stream_opt = view.logcat_stream.clone();
            move |_, cx| {
                if let Some(stream) = &stream_opt {
                    let f = filter_in.read(cx).value().to_string();
                    stream.set_filter(f);
                }
            }
        }))
        .child(button("pt-debug-logcat-pause", p, if paused_now { zh("继续滚动") } else { zh("暂停滚动") }, {
            let e = entity.clone();
            let stream_opt = view.logcat_stream.clone();
            move |_, cx| {
                if let Some(stream) = &stream_opt {
                    let next = !paused_now;
                    stream.set_paused(next);
                    e.update(cx, |v, cx| {
                        v.logcat_paused = next;
                        cx.notify();
                    });
                }
            }
        }))
        .child(button("pt-debug-logcat-clear", p, zh("清空日志"), {
            let e = entity.clone();
            let stream_opt = view.logcat_stream.clone();
            move |_, cx| {
                if let Some(stream) = &stream_opt {
                    stream.clear();
                    e.update(cx, |v, cx| {
                        v.debug_output = zh("（实时日志已清空，等待新输出…）").to_string();
                        cx.notify();
                    });
                }
            }
        }))
        .child(button("pt-debug-logcat-export", p, zh("导出日志"), {
            let e = entity.clone();
            let stream_opt = view.logcat_stream.clone();
            move |_, cx| {
                if let Some(stream) = &stream_opt {
                    let msg = stream.export();
                    let snap = stream.snapshot();
                    phone::set_notice(cx, msg.clone());
                    e.update(cx, |v, cx| {
                        v.debug_output = format!("{}\n\n{}", snap, msg);
                        cx.notify();
                    });
                } else {
                    phone::set_notice(cx, zh("请先开始实时日志，再导出").to_string());
                }
            }
        }))
        .child(div().text_size(px(11.)).text_color(p.text_tertiary).child(zh("崩溃 / Error / Exception 行会标红")));

    // Device info + app management
    let app_info_row = h_flex().w_full().gap_2().items_center().flex_wrap()
        .child(button("pt-debug-devinfo", p, zh("设备信息"), {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::DeviceInfo)
        }))
        .child(button("pt-debug-apps", p, zh("应用列表"), {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Apps)
        }))
        .child(button("pt-debug-crashzip", p, zh("崩溃日志打包 ZIP"), {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::CrashZip)
        }));
    let app_pkg_row = h_flex().w_full().gap_2().items_center()
        .child(div().flex_1().min_w(px(260.)).child(field(&view.adb_app_pkg)));
    let app_row = h_flex().w_full().gap_2().items_center().flex_wrap()
        .child(button("pt-debug-app-stop", p, zh("强行停止"), {
            let e = entity.clone();
            let pkg_in = view.adb_app_pkg.clone();
            move |_, cx| {
                let pkg = pkg_in.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::AppAction(pkg, "force-stop".to_string()));
            }
        }))
        .child(button("pt-debug-app-clear", p, zh("清除数据"), {
            let e = entity.clone();
            let pkg_in = view.adb_app_pkg.clone();
            move |_, cx| {
                let pkg = pkg_in.read(cx).value().trim().to_string();
                e.update(cx, |v, cx| {
                    v.confirm_action = Some((zfmt!("确定清除应用 {pkg} 的全部数据吗？此操作不可恢复。", pkg), DebugAct::AppAction(pkg.clone(), "clear".to_string())));
                    cx.notify();
                });
            }
        }))
        .child(button("pt-debug-app-uninstall", p, zh("卸载应用"), {
            let e = entity.clone();
            let pkg_in = view.adb_app_pkg.clone();
            move |_, cx| {
                let pkg = pkg_in.read(cx).value().trim().to_string();
                e.update(cx, |v, cx| {
                    v.confirm_action = Some((zfmt!("确定卸载应用 {pkg} 吗？", pkg), DebugAct::AppAction(pkg.clone(), "uninstall".to_string())));
                    cx.notify();
                });
            }
        }))
        .child(button("pt-debug-perf", p, zh("性能查看"), {
            let e = entity.clone();
            let pkg_in = view.adb_app_pkg.clone();
            move |_, cx| {
                let pkg = pkg_in.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::Perf(pkg));
            }
        }));

    // Screenshot / record / scrcpy
    let rec_active = view.screenrecord_active;
    let saved_dir_now = cx.try_global::<Settings>().map(|s| s.adb_save_dir.trim().to_string()).unwrap_or_default();
    let screen_hint_text = if saved_dir_now.is_empty() {
        zh("保存位置（默认）：截屏「图片\\FilesADB」、录屏「视频\\FilesADB」、日志/崩溃打包「桌面\\FilesADB」").to_string()
    } else {
        zfmt!("保存位置（自定义）：{saved_dir_now}（截屏、录屏、日志导出、崩溃打包、默认拉取都存这里）", saved_dir_now)
    };
    let screen_row = h_flex().w_full().gap_2().items_center().flex_wrap()
        .child(button("pt-debug-shot", p, zh("截屏保存到电脑"), {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Screenshot)
        }))
        .child(button("pt-debug-rec-start", p, if rec_active { zh("正在录屏…（重新开始）") } else { zh("开始录屏") }, {
            let e = entity.clone();
            move |_, cx| {
                spawn_debug(cx, e.clone(), DebugAct::RecordStart);
                e.update(cx, |v, cx| {
                    v.screenrecord_active = true;
                    cx.notify();
                });
            }
        }))
        .child(button("pt-debug-rec-stop", p, zh("停止并保存录屏"), {
            let e = entity.clone();
            move |_, cx| {
                spawn_debug(cx, e.clone(), DebugAct::RecordStop);
                e.update(cx, |v, cx| {
                    v.screenrecord_active = false;
                    cx.notify();
                });
            }
        }))
        .child(button("pt-debug-scrcpy", p, zh("scrcpy 投屏控制"), {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Scrcpy)
        }));
    let screen_hint = div().w_full().text_size(px(11.)).text_color(p.text_tertiary).child(screen_hint_text);

    let save_dir_input_row = h_flex().w_full().gap_2().items_center()
        .child(div().flex_1().min_w(px(260.)).child(field(&view.adb_save_dir)));
    let save_dir_row = h_flex().w_full().gap_2().items_center().flex_wrap()
        .child(button("pt-debug-save-dir-apply", p, zh("使用此目录"), {
            let e = entity.clone();
            let input = view.adb_save_dir.clone();
            move |window, cx| {
                let d = input.read(cx).value().to_string().trim().to_string();
                settings::update(cx, |s| s.adb_save_dir = d.clone());
                crate::wireless_debug::set_adb_save_dir(&d);
                input.update(cx, |inp, cx| inp.set_value(d.clone(), window, cx));
                let msg = if d.is_empty() { zh("已恢复默认保存目录（图片/视频/桌面的 FilesADB）").to_string() } else { zfmt!("截屏/录屏/日志导出将保存到：{d}", d) };
                phone::set_notice(cx, msg.clone());
                e.update(cx, |v, cx| {
                    v.debug_output = msg;
                    cx.notify();
                });
            }
        }))
        .child(button("pt-debug-save-dir-pick", p, zh("选择文件夹…"), {
            let e = entity.clone();
            move |window, cx| {
                let (tx, rx) = futures::channel::oneshot::channel::<Option<std::path::PathBuf>>();
                let title = zh("选择截屏 / 录屏 / 日志保存目录").to_string();
                rf_win::sta::run(move |owner| {
                    let _ = tx.send(rf_win::dialogs::pick(owner, &title, rf_win::dialogs::Pick::Folder));
                });
                let _ = window;
                let e = e.clone();
                cx.spawn(async move |cx| {
                    let Ok(Some(dir)) = rx.await else { return };
                    let d = dir.to_string_lossy().to_string();
                    let d_for_view = d.clone();
                    let _ = cx.update(|cx| {
                        settings::update(cx, |s| s.adb_save_dir = d.clone());
                        crate::wireless_debug::set_adb_save_dir(&d);
                        e.update(cx, |v, cx| {
                            v.pending_save_dir = Some(d_for_view.clone());
                            v.debug_output = zfmt!("截屏/录屏/日志导出将保存到：{d_for_view}", d_for_view);
                            cx.notify();
                        });
                        phone::set_notice(cx, zfmt!("已设置保存目录：{d}", d));
                    });
                })
                .detach();
            }
        }))
        .child(button("pt-debug-save-dir-reset", p, zh("恢复默认"), {
            let e = entity.clone();
            let input = view.adb_save_dir.clone();
            move |window, cx| {
                settings::update(cx, |s| s.adb_save_dir.clear());
                crate::wireless_debug::set_adb_save_dir("");
                input.update(cx, |inp, cx| inp.set_value("", window, cx));
                phone::set_notice(cx, zh("已恢复默认保存目录（图片/视频/桌面的 FilesADB）").to_string());
                e.update(cx, |v, cx| {
                    v.debug_output = zh("已恢复默认保存目录（图片/视频/桌面的 FilesADB）").to_string();
                    cx.notify();
                });
            }
        }));

    // ADB channel file browser
    let file_row = h_flex().w_full().gap_2().items_center()
        .child(div().flex_1().min_w(px(220.)).child(field(&view.adb_remote_path)))
        .child(button("pt-debug-ls", p, zh("列出手机目录"), {
            let e = entity.clone();
            let input = view.adb_remote_path.clone();
            move |_, cx| {
                let pth = input.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::FileLs(pth));
            }
        }))
        .child(button("pt-debug-pull", p, zh("拉取到电脑"), {
            let e = entity.clone();
            let remote = view.adb_remote_path.clone();
            let local = view.adb_local_path.clone();
            move |_, cx| {
                let r = remote.read(cx).value().to_string();
                let l = local.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::Pull(r, l));
            }
        }));
    let local_row = h_flex().w_full().gap_2().items_center()
        .child(div().flex_1().min_w(px(260.)).child(field(&view.adb_local_path)));
    let push_row = h_flex().w_full().gap_2().items_center()
        .child(div().flex_1().min_w(px(220.)).child(field(&view.adb_remote_dest)))
        .child(button("pt-debug-push", p, zh("推送到手机"), {
            let e = entity.clone();
            let local = view.adb_local_path.clone();
            let remote = view.adb_remote_dest.clone();
            move |_, cx| {
                let l = local.read(cx).value().to_string();
                let r = remote.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::Push(l, r));
            }
        }));

    // Port forward / reverse
    let ports_input_row = h_flex().w_full().gap_2().items_center()
        .child(div().flex_1().min_w(px(240.)).child(field(&view.adb_ports)));
    let ports_row = h_flex().w_full().gap_2().items_center().flex_wrap()
        .child(button("pt-debug-port-list", p, zh("查看端口映射"), {
            let e = entity.clone();
            move |_, cx| spawn_debug(cx, e.clone(), DebugAct::Ports("list".to_string(), String::new()))
        }))
        .child(button("pt-debug-port-fwd", p, zh("添加 forward"), {
            let e = entity.clone();
            let input = view.adb_ports.clone();
            move |_, cx| {
                let s = input.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::Ports("forward".to_string(), s));
            }
        }))
        .child(button("pt-debug-port-rev", p, zh("添加 reverse"), {
            let e = entity.clone();
            let input = view.adb_ports.clone();
            move |_, cx| {
                let s = input.read(cx).value().to_string();
                spawn_debug(cx, e.clone(), DebugAct::Ports("reverse".to_string(), s));
            }
        }))
        .child(button("pt-debug-port-rmf", p, zh("删除 forward"), {
            let e = entity.clone();
            let input = view.adb_ports.clone();
            move |_, cx| {
                let s = input.read(cx).value().to_string();
                e.update(cx, |v, cx| {
                    v.confirm_action = Some((zfmt!("确定删除 forward 映射（端口输入：{s}）吗？", s), DebugAct::Ports("remove_forward".to_string(), s.clone())));
                    cx.notify();
                });
            }
        }))
        .child(button("pt-debug-port-rmr", p, zh("删除 reverse"), {
            let e = entity.clone();
            let input = view.adb_ports.clone();
            move |_, cx| {
                let s = input.read(cx).value().to_string();
                e.update(cx, |v, cx| {
                    v.confirm_action = Some((zfmt!("确定删除 reverse 映射（端口输入：{s}）吗？", s), DebugAct::Ports("remove_reverse".to_string(), s.clone())));
                    cx.notify();
                });
            }
        }));

    let confirm_bar = view.confirm_action.clone().map(|(label, act)| {
        let e_yes = entity.clone();
        let e_no = entity.clone();
        h_flex().w_full().gap_2().items_center().flex_wrap()
            .px_2().py_2().rounded(corner(px(6.))).bg(p.danger.opacity(0.08)).border_1().border_color(p.danger.opacity(0.4))
            .child(div().flex_1().min_w(px(200.)).text_size(px(12.)).text_color(p.danger).child(label))
            .child(button("pt-debug-confirm-yes", p, zh("确认执行"), move |_, cx| {
                e_yes.update(cx, |v, cx| {
                    v.confirm_action = None;
                    cx.notify();
                });
                spawn_debug(cx, e_yes.clone(), act.clone());
            }))
            .child(button("pt-debug-confirm-no", p, zh("取消"), move |_, cx| {
                e_no.update(cx, |v, cx| {
                    v.confirm_action = None;
                    cx.notify();
                });
            }))
            .into_any_element()
    });

    if let Some(bar) = confirm_bar {
        card = card.child(bar);
    }

    let connection_open = view.debug_fold_conn;
    let apk_open = view.debug_fold_apk;
    let capture_open = view.debug_fold_capture;
    let apps_open = view.debug_fold_apps;
    let logs_open = view.debug_fold_logs;
    let commands_open = view.debug_fold_commands;

    card = card.child(debug_group_header("pt-debug-group-conn", p, zh("无线调试连接"), connection_open, entity.clone(), DebugGroup::Conn));
    if connection_open {
        card = card
            .child(hint(zh("手机「开发者选项 → 无线调试」：不需要手动安装 adb，找不到时会自动下载官方 Android Platform Tools。手机点「使用配对码配对设备」→ 输入 6 位配对码点「配对」会自动发现并连接；多设备时可指定序列号。")))
            .child(hint_box(p, &crate::wireless_debug::adb_target_hint()))
            .child(pair_code_row)
            .child(target_row)
            .child(connect_row);
    }

    card = card.child(debug_group_header("pt-debug-group-apk", p, zh("安装 APK"), apk_open, entity.clone(), DebugGroup::Apk));
    if apk_open {
        card = card.child(install_path_row).child(install_row);
    }

    card = card.child(debug_group_header("pt-debug-group-capture", p, zh("截屏 / 录屏 / 投屏"), capture_open, entity.clone(), DebugGroup::Capture));
    if capture_open {
        card = card
            .child(save_dir_input_row)
            .child(save_dir_row)
            .child(screen_hint)
            .child(screen_row);
    }

    card = card.child(debug_group_header("pt-debug-group-apps", p, zh("应用与文件"), apps_open, entity.clone(), DebugGroup::Apps));
    if apps_open {
        card = card
            .child(app_info_row)
            .child(app_pkg_row)
            .child(app_row)
            .child(sec(zh("ADB 通道文件浏览（/sdcard 浏览 / pull / push）")))
            .child(file_row)
            .child(local_row)
            .child(push_row)
            .child(sec(zh("端口转发 forward / reverse")))
            .child(ports_input_row)
            .child(ports_row);
    }

    card = card.child(debug_group_header("pt-debug-group-logs", p, zh("日志与性能"), logs_open, entity.clone(), DebugGroup::Logs));
    if logs_open {
        card = card
            .child(hint(zh("实时 logcat 日志流（过滤 / 暂停 / 清空 / 导出 / 崩溃标红）")))
            .child(logcat_filter_row)
            .child(logcat_row1)
            .child(logcat_row2);
    }

    card = card.child(debug_group_header("pt-debug-group-commands", p, zh("手动命令与收藏"), commands_open, entity.clone(), DebugGroup::Commands));
    if commands_open {
        card = card
            .child(command_input_row)
            .child(command_row)
            .child(fav_row)
            .child(hist_row);
    }

    card.child(output_box("pt-debug-output", p, &view.debug_output, zh("自检结果和 ADB 命令输出都会显示在这里。"))).into_any_element()
}

fn hint_box(p: &Palette, text: &str) -> AnyElement {
    div()
        .w_full()
        .px_2()
        .py_1()
        .rounded(corner(px(6.)))
        .bg(p.hover.opacity(0.5))
        .text_size(px(11.))
        .text_color(p.text_secondary)
        .child(text.to_string())
        .into_any_element()
}

fn pick_and_send(device_id: String, folder: bool, cx: &mut App) {
    let (tx, rx) = futures::channel::oneshot::channel::<Vec<PathBuf>>();
    let title = if folder { zh("选择要发送到手机的文件夹").to_string() } else { zh("选择要发送到手机的文件（可多选）").to_string() };
    rf_win::sta::run(move |owner| {
        let paths = if folder {
            rf_win::dialogs::pick(owner, &title, rf_win::dialogs::Pick::Folder).into_iter().collect::<Vec<_>>()
        } else {
            rf_win::dialogs::pick_many(owner, &title, &[(zh("所有文件"), "*.*")])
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
            cx.update(|cx| phone::set_notice(cx, zfmt!("发送失败：{e}", e)));
        }
    })
    .detach();
}
