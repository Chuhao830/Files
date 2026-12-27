//! Phone over Wi-Fi, the Windows side: runs the local server from `crates/rf-phone` while the setting is on, only on a Wi-Fi
//! network, and draws its settings section at the end of the Ferry page (URL, pairing code, save folder, trusted devices).
//!
//! Trusted devices: a phone that paired once gets a token kept in `data/phone/trusted.json`; later visits use the token and need no
//! code. The list here shows every trusted phone and lets the user revoke one.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::*;
use rf_phone::{Config, PhoneServer};

use crate::settings::{self, Settings};
use crate::t;
use crate::theme::Palette;

#[derive(Clone, PartialEq, Eq)]
struct Started {
    name: String,
    inbox: String,
    date_folders: bool,
}

/// The running phone server and what it was started with.
pub struct Phone {
    server: Option<PhoneServer>,
    started: Option<Started>,
    problem: Option<String>,
    /// Last seen trusted-device signature, so the page is redrawn when a phone pairs or is revoked elsewhere.
    signature: String,
}

impl Global for Phone {}

impl Default for Phone {
    fn default() -> Self {
        Self { server: None, started: None, problem: None, signature: String::new() }
    }
}

/// At start, in the main process only.
pub fn init(cx: &mut App) {
    cx.set_global(Phone::default());
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_millis(1500)).await;
            let changed = cx.update(|cx| {
                let Some(f) = cx.try_global::<Phone>() else { return false };
                let Some(server) = f.server.as_ref() else { return false };
                let sig = signature(&server.trusted());
                if sig == f.signature {
                    return false;
                }
                cx.global_mut::<Phone>().signature = sig;
                true
            });
            if changed {
                cx.update(|cx| cx.refresh_windows());
            }
        }
    })
    .detach();
    apply(cx);
}

fn signature(devices: &[rf_phone::TrustedDevice]) -> String {
    devices.iter().map(|d| format!("{}:{}:{}", d.id, d.name, d.last_seen)).collect::<Vec<_>>().join("|")
}

fn name_of(s: &Settings) -> String {
    let n = s.ferry_name.trim();
    if !n.is_empty() {
        return n.to_string();
    }
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| "Files".into())
}

pub fn inbox_of(s: &Settings) -> PathBuf {
    let custom = s.phone_inbox.trim();
    if !custom.is_empty() {
        return PathBuf::from(custom);
    }
    dirs::download_dir().or_else(|| dirs::home_dir().map(|h| h.join("Downloads"))).unwrap_or_default().join("手机传输")
}

/// Follows the settings: starts, stops, or restarts when the name, folder or date-folder choice changed.
pub fn apply(cx: &mut App) {
    if cx.try_global::<Phone>().is_none() {
        return;
    }
    let s = cx.global::<Settings>();
    let want = s.phone_enabled.then(|| Started { name: name_of(s), inbox: inbox_of(s).to_string_lossy().into_owned(), date_folders: s.phone_date_folders });
    if cx.global::<Phone>().started != want {
        stop(cx);
        if let Some(w) = want {
            start(w, cx);
        }
        cx.refresh_windows();
    }
}

fn start(w: Started, cx: &mut App) {
    let Some(state_dir) = settings::app_dir().map(|d| d.join("phone")) else {
        cx.global_mut::<Phone>().problem = Some(t!("找不到应用数据目录").to_string());
        return;
    };
    // The phone feature is Wi-Fi only: the server never starts on Ethernet, mobile or loopback-only links.
    let link = rf_win::network::lan_link();
    if !matches!(link, Some((rf_win::network::LinkType::Wifi, _))) {
        let problem = t!("请先连接 Wi‑Fi（或手机热点），再开启手机传输；数据线 USB 传输不受影响。").to_string();
        cx.global_mut::<Phone>().problem = Some(problem);
        return;
    }
    let Some(ip) = rf_phone::local_ipv4() else {
        cx.global_mut::<Phone>().problem = Some(t!("找不到本机的 Wi‑Fi 地址").to_string());
        return;
    };
    let config = Config {
        name: w.name.clone(),
        bind: SocketAddr::from((ip, 0)),
        save_dir: PathBuf::from(&w.inbox),
        date_folders: w.date_folders,
        state_dir,
    };
    let f = cx.global_mut::<Phone>();
    match PhoneServer::start(config) {
        Ok(server) => {
            f.signature = signature(&server.trusted());
            f.server = Some(server);
            f.started = Some(w);
            f.problem = None;
        }
        Err(e) => {
            log::warn!("phone: cannot start: {e}");
            f.problem = Some(e.to_string());
        }
    }
}

fn stop(cx: &mut App) {
    let f = cx.global_mut::<Phone>();
    f.server = None;
    f.started = None;
    f.problem = None;
    f.signature.clear();
}

/// The phone section added at the end of Settings > Ferry.
pub(crate) fn page(p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    use crate::settings_view::{button, card, section, switch};
    let on = s.phone_enabled;
    let mut v = vec![section(p, t!("手机连接（Wi‑Fi）"))];
    v.push(card(
        p,
        L::Smartphone,
        t!("通过 Wi‑Fi 从手机传输文件"),
        Some(t!("手机和电脑连同一个 Wi‑Fi（或手机热点），用手机浏览器或 Android 伴侣 App 打开下面的地址即可传文件。传输不走移动数据、USB、蓝牙或云端；原有数据线 USB 传输继续保留。")),
        switch("phone-on", p, on, move |_, cx| settings::update(cx, |s| s.phone_enabled = !on)),
    ));
    if !on {
        return v;
    }
    let (server, problem) = cx.try_global::<Phone>().map(|f| (f.server.as_ref().map(|s| (s.url(), s.pair_code().to_string(), s.trusted())), f.problem.clone())).unwrap_or_default();
    if let Some(problem) = problem {
        v.push(card(p, L::TriangleAlert, t!("手机传输尚未启动"), Some(problem.as_str()), div().into_any_element()));
        return v;
    }
    let Some((url, code, trusted)) = server else {
        v.push(card(p, L::TriangleAlert, t!("手机传输尚未启动"), Some(t!("正在检查网络…")), div().into_any_element()));
        return v;
    };
    v.push(card(
        p,
        L::Wifi,
        t!("手机访问地址"),
        Some(t!("在手机浏览器里打开这个地址（手机需与电脑在同一 Wi‑Fi）。")),
        h_flex()
            .gap_2()
            .items_center()
            .child(div().text_size(px(13.)).child(url.clone()))
            .child({
                let url = url.clone();
                button("phone-copy-url", p, t!("复制地址"), move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                })
            })
            .into_any_element(),
    ));
    v.push(card(
        p,
        L::ShieldCheck,
        t!("配对码"),
        Some(t!("第一次连接时在手机上输入这 6 位数字。配对成功后该手机会成为信任设备，之后不用再扫码或输入配对码。")),
        h_flex()
            .gap_2()
            .items_center()
            .child(div().text_size(px(22.)).child(code.clone()))
            .child({
                let code = code.clone();
                button("phone-copy-code", p, t!("复制配对码"), move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                })
            })
            .into_any_element(),
    ));
    // QR code for the phone camera: opens the page with the pairing code already filled in.
    let qr_text = format!("{url}?code={code}");
    let qr = rf_phone::qr_matrix(&qr_text);
    let mut grid = v_flex().gap_0();
    for row in &qr {
        let mut line = h_flex().gap_0();
        for &dark in row {
            line = line.child(div().size(px(4.)).bg(if dark { rgb(0x111111) } else { rgb(0xffffff) }));
        }
        grid = grid.child(line);
    }
    v.push(card(
        p,
        L::QrCode,
        t!("扫码配对"),
        Some(t!("手机相机或浏览器扫描二维码，会打开配对页并自动填入配对码（手机需与电脑在同一 Wi‑Fi）。配对一次后即成为信任设备，下次直接打开地址即可，无需再扫码。")),
        div().p_2().rounded(px(6.)).bg(rgb(0xffffff)).child(grid).into_any_element(),
    ));
    let inbox = inbox_of(s).to_string_lossy().into_owned();
    let custom = !s.phone_inbox.trim().is_empty();
    v.push(card(
        p,
        L::FolderDown,
        t!("手机文件保存位置"),
        Some(inbox.as_str()),
        h_flex()
            .gap_2()
            .children(custom.then(|| button("phone-inbox-reset", p, t!("Varsayılan"), |_, cx| settings::update(cx, |s| s.phone_inbox.clear()))))
            .child(button("phone-inbox", p, t!("Değiştir…"), |_, cx| {
                let (tx, rx) = futures::channel::oneshot::channel::<Option<PathBuf>>();
                let title = t!("选择手机文件保存到的文件夹");
                rf_win::sta::run(move |owner| {
                    let _ = tx.send(rf_win::dialogs::pick(owner, title, rf_win::dialogs::Pick::Folder));
                });
                cx.spawn(async move |cx| {
                    if let Ok(Some(path)) = rx.await {
                        let _ = cx.update(|cx| settings::update(cx, |s| s.phone_inbox = path.to_string_lossy().into_owned()));
                    }
                })
                .detach();
            }))
            .into_any_element(),
    ));
    let date = s.phone_date_folders;
    v.push(card(
        p,
        L::Folder,
        t!("按日期分目录"),
        Some(t!("照片和视频按年 / 月 / 日期 归档到保存位置下，方便查找。")),
        switch("phone-date", p, date, move |_, cx| settings::update(cx, |s| s.phone_date_folders = !date)),
    ));
    if trusted.is_empty() {
        v.push(card(p, L::Smartphone, t!("信任设备"), Some(t!("还没有信任设备。手机第一次输入配对码后会出现在这里。")), div().into_any_element()));
    } else {
        v.push(section(p, t!("信任设备")));
        for (i, dev) in trusted.iter().enumerate() {
            let id = dev.id.clone();
            let seen = if dev.last_seen > 0 { format!("{}", dev.last_seen) } else { String::new() };
            let desc = if seen.is_empty() { t!("已信任，无需再次配对").to_string() } else { format!("{} · {}", t!("已信任，无需再次配对"), seen) };
            v.push(card(
                p,
                L::ShieldCheck,
                &dev.name,
                Some(desc.as_str()),
                button(("phone-revoke", i), p, t!("移除信任"), move |_, cx| {
                    let sig = cx.try_global::<Phone>().and_then(|f| f.server.as_ref()).map(|server| {
                        server.revoke(&id);
                        signature(&server.trusted())
                    });
                    if let Some(sig) = sig {
                        cx.global_mut::<Phone>().signature = sig;
                    }
                    cx.refresh_windows();
                }),
            ));
        }
    }
    v
}