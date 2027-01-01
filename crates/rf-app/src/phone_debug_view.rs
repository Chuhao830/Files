//! The wireless-debug toolbox shown on the "无线调试" tab: ADB pairing, APK install, logcat,
//! screenshots, commands and the live self-check. Split out of `phone_transfer_view.rs` so the
//! transfer page only holds transfer UI; it reads the parent view's private state directly.

use super::*;

#[derive(Clone)]
pub(super) enum DebugAct {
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

pub(super) fn wireless_debug_panel(p: &Palette, snap: &PhoneSnapshot, view: &PhoneTransferView, cx: &mut Context<PhoneTransferView>, force_open: bool) -> AnyElement {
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
        (p.progress, zfmt!("当前设备：{url}", url), zh("闪传服务运行中，可在下方自检或连接手机。").to_string())
    } else {
        (p.danger, zh("当前设备：未连接").to_string(), zh("闪传服务未运行，请先在「设备」页开启手机传输。").to_string())
    };
    let mut overview = h_flex().w_full().gap_2().items_center().flex_wrap()
        .child(div().flex_1().min_w(px(260.)).child(
            v_flex().gap_0p5()
                .child(h_flex().gap_2().items_center()
                    .child(div().size(px(8.)).rounded(crate::theme::radius_full()).bg(status_color))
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
