//! "加密保险箱" window: a local AES-256-GCM container (rf-vault). Locked, it shows only the password prompt; once unlocked
//! it acts as a virtual folder listing the stored documents, letting the user add files, extract them to a folder or remove them.
//! Locking (the button, or five minutes without activity) drops the decrypted contents and key from memory.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName as L;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rf_core::format;
use rf_win::dialogs::Pick;

use crate::t;
use crate::i18n::zh;
use crate::theme::{self, Palette};

const AUTO_LOCK: Duration = Duration::from_secs(300);

pub struct VaultView {
    path_input: Entity<InputState>,
    password: Entity<InputState>,
    vault: Option<rf_vault::Vault>,
    selected: Option<String>,
    status: Option<(String, bool)>,
    busy: bool,
    /// A native file/folder dialog is open: the window losing activation then must not lock the vault.
    picking: bool,
    last_active: Instant,
    focus: FocusHandle,
    _timer: Option<Task<()>>,
    _activation: Option<Subscription>,
}

impl VaultView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let default_path = crate::settings::app_dir()
            .map(|d| d.join("vault").join(zh("我的保险箱.rfvault")))
            .unwrap_or_else(|| PathBuf::from(zh("我的保险箱.rfvault")));
        let path_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder(t!("保险箱文件路径（.rfvault）"));
            s.set_value(default_path.display().to_string(), window, cx);
            s
        });
        let password = cx.new(|cx| InputState::new(window, cx).placeholder(t!("保险箱密码")).masked(true));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut this = Self {
            path_input,
            password,
            vault: None,
            selected: None,
            status: None,
            busy: false,
            picking: false,
            last_active: Instant::now(),
            focus,
            _timer: None,
            _activation: None,
        };
        this._timer = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(20)).await;
                let stop = this
                    .update(cx, |v, cx| {
                        if v.vault.is_some() && v.last_active.elapsed() > AUTO_LOCK {
                            v.vault = None;
                            v.selected = None;
                            v.status = Some((t!("闲置超时，保险箱已自动锁定").to_string(), false));
                            cx.notify();
                        }
                    })
                    .is_err();
                if stop {
                    break;
                }
            }
        }));
        // Leaving the window locks the vault too: a native file/folder picker temporarily takes activation, so
        // the deactivation it causes is ignored while `picking` is set.
        this._activation = Some(cx.observe_window_activation(window, |this: &mut Self, window, cx| {
            if window.is_window_active() || this.picking || this.busy {
                return;
            }
            if this.vault.is_some() {
                this.lock(window, cx);
            }
        }));
        this
    }

    fn path(&self, cx: &App) -> PathBuf {
        PathBuf::from(self.path_input.read(cx).value().trim())
    }

    fn password_text(&self, cx: &App) -> String {
        self.password.read(cx).value().to_string()
    }

    fn unlock_or_create(&mut self, create: bool, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let path = self.path(cx);
        let pw = self.password_text(cx);
        if pw.trim().is_empty() {
            self.status = Some((t!("请输入密码").to_string(), true));
            cx.notify();
            return;
        }
        if path.as_os_str().is_empty() {
            self.status = Some((t!("请选择保险箱文件路径").to_string(), true));
            cx.notify();
            return;
        }
        self.busy = true;
        self.status = Some((t!("正在处理…").to_string(), false));
        cx.notify();
        let work = cx.background_spawn(async move {
            if create { rf_vault::Vault::create(&path, &pw) } else { rf_vault::Vault::open(&path, &pw) }
        });
        cx.spawn(async move |this, cx| {
            let r = work.await;
            let _ = this.update(cx, |v, cx| {
                v.busy = false;
                match r {
                    Ok(vault) => {
                        let n = vault.files.len();
                        v.vault = Some(vault);
                        v.selected = None;
                        v.status = Some((if create { format!("{} ({n})", t!("已创建并解锁保险箱")) } else { format!("{} ({n})", t!("已解锁")) }, false));
                    }
                    Err(e) => {
                        let msg = format!("{e:#}");
                        v.status = Some((if msg.contains("wrong password") { t!("密码错误").to_string() } else { msg }, true));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn lock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.vault = None;
        self.selected = None;
        self.password.update(cx, |s, cx| s.set_value("", window, cx));
        self.status = Some((t!("保险箱已锁定，解密内容已从内存清除").to_string(), false));
        cx.notify();
    }

    fn add_file(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let (tx, rx) = futures::channel::oneshot::channel::<Option<PathBuf>>();
        let title = t!("添加文件到保险箱").to_string();
        self.picking = true;
        rf_win::sta::run(move |owner| {
            let _ = tx.send(rf_win::dialogs::pick(owner, &title, Pick::File { filters: &[] }));
        });
        cx.spawn(async move |this, cx| {
            let picked = rx.await.ok().flatten();
            let _ = this.update(cx, |v, cx| {
                v.picking = false;
                let Some(file) = picked else { cx.notify(); return; };
                let Some(vault) = v.vault.take() else { cx.notify(); return; };
                v.busy = true;
                cx.notify();
                cx.spawn(async move |this, cx| {
                    let work = cx.background_spawn(async move {
                        let mut vault = vault;
                        let res = vault.import_path(&file);
                        (vault, res)
                    });
                    let (vault, r) = work.await;
                    let _ = this.update(cx, |v, cx| {
                        v.busy = false;
                        v.vault = Some(vault);
                        v.status = Some(match r {
                            Ok(name) => (format!("{} {name}", t!("已加入：")), false),
                            Err(e) => (format!("{e:#}"), true),
                        });
                        cx.notify();
                    });
                })
                .detach();
            });
        })
        .detach();
        cx.notify();
    }

    fn extract_all(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(vault) = self.vault.clone() else { return };
        let (tx, rx) = futures::channel::oneshot::channel::<Option<PathBuf>>();
        let title = t!("选择导出到的文件夹").to_string();
        self.picking = true;
        rf_win::sta::run(move |owner| {
            let _ = tx.send(rf_win::dialogs::pick(owner, &title, Pick::Folder));
        });
        cx.spawn(async move |this, cx| {
            let picked = rx.await.ok().flatten();
            let Some(dir) = picked else {
                let _ = this.update(cx, |v, cx| {
                    v.picking = false;
                    cx.notify();
                });
                return;
            };
            let _ = this.update(cx, |v, cx| {
                v.picking = false;
                v.busy = true;
                cx.notify();
            });
            let dir_work = dir.clone();
            let work = cx.background_spawn(async move {
                for f in &vault.files {
                    vault.extract(&f.name, &dir_work)?;
                }
                Ok::<usize, anyhow::Error>(vault.files.len())
            });
            let r = work.await;
            let _ = this.update(cx, |v, cx| {
                v.busy = false;
                v.status = Some(match r {
                    Ok(n) => (format!("{} {n} → {}", t!("已导出文件数："), dir.display()), false),
                    Err(e) => (format!("{e:#}"), true),
                });
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn remove_selected(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(name) = self.selected.clone() else {
            self.status = Some((t!("请先选择要移除的文件").to_string(), true));
            cx.notify();
            return;
        };
        let Some(mut vault) = self.vault.take() else { return };
        self.busy = true;
        cx.notify();
        let name_work = name.clone();
        let work = cx.background_spawn(async move {
            let r = vault.remove(&name_work);
            (vault, r)
        });
        cx.spawn(async move |this, cx| {
            let (vault, r) = work.await;
            let _ = this.update(cx, |v, cx| {
                v.busy = false;
                v.vault = Some(vault);
                v.selected = None;
                v.status = Some(match r {
                    Ok(()) => (format!("{} {name}", t!("已移除：")), false),
                    Err(e) => (format!("{e:#}"), true),
                });
                cx.notify();
            });
        })
        .detach();
    }
}

pub fn open(cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(720.), px(560.)), cx))),
        window_min_size: Some(size(px(520.), px(380.))),
        window_background: crate::theme::cleartype_material(WindowBackgroundAppearance::MicaBackdrop),
        ..gpui_kit::component::TitleBar::window_options()
    };
    match gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| VaultView::new(window, cx))) {
        Ok(_) => {}
        Err(e) => log::error!("vault window: {e:#}"),
    }
}

impl Render for VaultView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_window(window);
        let locked = self.vault.is_none();
        let header = h_flex()
            .px_4()
            .py_3()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(p.divider)
            .child(Icon::new(L::Lock).size(px(18.)).text_color(p.text_secondary))
            .child(div().flex_1().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(t!("加密保险箱")))
            .when(!locked, |d| {
                d.child(crate::settings_view::button("vault-lock", &p, t!("立即锁定"), {
                    let view = cx.entity().clone();
                    move |window, cx| view.update(cx, |v, cx| v.lock(window, cx))
                }))
            });
        let body: AnyElement = if locked {
            let exists = self.path(cx).exists();
            let field = |label: &'static str, input: &Entity<InputState>| {
                h_flex().w_full().gap_3().items_center().py_1().text_size(px(12.))
                    .child(div().w(px(110.)).flex_shrink_0().text_color(p.text_secondary).child(label))
                    .child(
                        div().flex_1().h(px(30.)).px_2().flex().items_center().rounded(theme::radius_sm()).bg(p.hover)
                            .child(crate::text_menu::input(input)),
                    )
                    .into_any_element()
            };
            v_flex()
                .p_5()
                .gap_3()
                .child(div().text_size(px(12.)).text_color(p.text_secondary).child(t!("本地 AES-256-GCM 加密容器。密码只用于本机派生密钥，忘记密码无法找回。")))
                .child(field(t!("保险箱文件"), &self.path_input))
                .child(field(t!("密码"), &self.password))
                .child(
                    h_flex().gap_2().items_center()
                        .when(exists, |d| {
                            d.child(crate::settings_view::button("vault-unlock", &p, t!("解锁"), {
                                let view = cx.entity().clone();
                                move |_, cx| view.update(cx, |v, cx| v.unlock_or_create(false, cx))
                            }))
                        })
                        .when(!exists, |d| {
                            d.child(crate::settings_view::button("vault-create", &p, t!("创建保险箱"), {
                                let view = cx.entity().clone();
                                move |_, cx| view.update(cx, |v, cx| v.unlock_or_create(true, cx))
                            }))
                        }),
                )
                .into_any_element()
        } else {
            let vault = self.vault.as_ref().unwrap();
            let files = vault.files.clone();
            let selected = self.selected.clone();
            let rows: Vec<AnyElement> = if files.is_empty() {
                vec![div().p_5().text_size(px(12.)).text_color(p.text_secondary).child(t!("保险箱还是空的，点击“添加文件…”放入第一个文件。")).into_any_element()]
            } else {
                files
                    .into_iter()
                    .enumerate()
                    .map(|(ix, f)| {
                        let name = f.name.clone();
                        let on = selected.as_deref() == Some(name.as_str());
                        h_flex()
                            .id(("vault-file", ix))
                            .w_full()
                            .px_3()
                            .py_2()
                            .gap_3()
                            .items_center()
                            .rounded(theme::radius_sm())
                            .text_size(px(12.))
                            .when(on, |d| d.bg(p.selection))
                            .when(!on, |d| d.hover(|s| s.bg(p.hover)))
                            .cursor_pointer()
                            .child(Icon::new(L::File).size(px(16.)).text_color(p.text_secondary))
                            .child(div().flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(name.clone()))
                            .child(div().text_color(p.text_secondary).child(format::size(f.data.len() as u64)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected = Some(name.clone());
                                this.last_active = Instant::now();
                                cx.notify();
                            }))
                            .into_any_element()
                    })
                    .collect()
            };
            v_flex()
                .size_full()
                .child(
                    h_flex().px_4().py_3().gap_2().items_center().border_b_1().border_color(p.divider)
                        .child(Icon::new(L::Folder).size(px(16.)).text_color(p.accent))
                        .child(div().flex_1().min_w_0().overflow_hidden().text_ellipsis().text_size(px(12.)).text_color(p.text_secondary).child(vault.path.display().to_string()))
                        .child(crate::settings_view::button("vault-add", &p, t!("添加文件…"), {
                            let view = cx.entity().clone();
                            move |_, cx| view.update(cx, |v, cx| v.add_file(cx))
                        }))
                        .child(crate::settings_view::button("vault-extract", &p, t!("全部导出…"), {
                            let view = cx.entity().clone();
                            move |_, cx| view.update(cx, |v, cx| v.extract_all(cx))
                        }))
                        .child(crate::settings_view::button("vault-remove", &p, t!("移除所选"), {
                            let view = cx.entity().clone();
                            move |_, cx| view.update(cx, |v, cx| v.remove_selected(cx))
                        })),
                )
                .child(
                    div().id("vault-rows").flex_1().min_h_0().overflow_y_scroll().p_2().children(rows),
                )
                .into_any_element()
        };
        v_flex()
            .id("vault-view")
            .track_focus(&self.focus)
            .size_full()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.last_active = Instant::now()))
            .child(header)
            .children(self.status.clone().map(|(s, bad)| {
                div().px_4().py_2().text_size(px(12.)).text_color(if bad { p.danger } else { p.text_secondary }).child(s)
            }))
            .child(body)
    }
}
