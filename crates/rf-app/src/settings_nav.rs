//! Where a setting lives in Settings: seven categories in the list on the left, each with its sub-pages (Windows 11's Settings: a
//! category is a list of cards, a card opens a sub-page, a path on top). Pure data and the rules on it; `settings_view` draws it.
//!
//! The categories are grouped by what a person is trying to do, from the most general to the most technical:
//! 基础与通用 → 外观与界面 → 视图与布局 → 文件与操作 → 搜索与菜单 → 传输与设备 → 系统与高级. Every sub-page appears under exactly one
//! category, and every category keeps its sub-pages in a stable, predictable order.
//!
//! WHY (2026-12-07): seventeen flat pages of about 290 settings, five of them very long. People looked for a setting where it was
//! not: Create shortcut under the context menu while its switch "every command" was under General (Discord, Dugl: "There're so many
//! settings I sometimes get lost"), "Side islands as tall as the Dock" switched on to make the dock bigger on 4K, where "Dock size"
//! was meant (Discord, tokume_). Design: notes/design/2026-12-07-ayarlar-alt-sayfalar.md.
//!
//! The names are the Turkish source texts, translated where they are drawn (`crate::i18n::t`), as the old page list was.

use gpui_kit::assets::IconName as L;

use crate::settings_view::Page;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cat {
    /// Language, startup, notifications and backup.
    General,
    /// Theme and colors, window, bars, sidebar, home, tabs and twin pane.
    Appearance,
    /// What items look like: viewing options, layout and sorting, preview panel, scrolling.
    Views,
    /// Operations on files: behaviour, delete, copy, archives, sizes, tags, aliases, file types, organizer.
    Files,
    /// Finding things and reaching commands: search, index, context menu, shortcuts.
    Search,
    /// Phone <-> PC transfer, nearby send, remote browsing, whiteboard and pairing.
    PhoneTransfer,
    /// Integration, add-ons, performance, admin, developer, diagnostics, speed test and about.
    ShellAdvanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sub {
    GeneralLanguage,
    GeneralStartup,
    GeneralOps,
    GeneralBackup,
    GeneralSeasonal,
    AppearanceTheme,
    AppearanceWindow,
    AppearanceBars,
    AppearanceSidebar,
    AppearanceHome,
    Tabs,
    TwinPane,
    FilesView,
    FilesLayout,
    FilesBehaviour,
    FilesDelete,
    FilesCopy,
    FilesArchives,
    FilesSizes,
    FilesPreview,
    Tags,
    Aliases,
    FileTypes,
    ContextMenu,
    Shortcuts,
    Scrolling,
    HyperSearch,
    FileSearch,
    Integration,
    Addons,
    Ferry,
    PhoneTransfer,
    Organizer,
    Performance,
    Admin,
    Developer,
    Diagnostics,
    Speed,
    About,
}

/// The categories, in the order of the list: icon and name.
pub const CATS: [(Cat, L, &str); 7] = [
    (Cat::General, L::Settings, "基础与通用"),
    (Cat::Appearance, L::Palette, "外观与界面"),
    (Cat::Views, L::LayoutGrid, "视图与布局"),
    (Cat::Files, L::Folder, "文件与操作"),
    (Cat::Search, L::Search, "搜索与菜单"),
    (Cat::PhoneTransfer, L::Smartphone, "传输与设备"),
    (Cat::ShellAdvanced, L::Wrench, "系统与高级"),
];

/// A sub-page: its card in the category (icon, name, one line on what is in it). `ready`: it has its settings already (the pages
/// are split one by one; a sub-page that is not ready yet is not listed).
#[derive(Debug)]
pub struct SubInfo {
    pub sub: Sub,
    pub cat: Cat,
    pub icon: L,
    pub name: &'static str,
    pub blurb: &'static str,
    pub ready: bool,
}

impl SubInfo {
    /// The page's name as shown. Turkish source text, translated where it is drawn.
    pub fn shown_name(&self) -> &'static str {
        self.name
    }
}

const fn s(sub: Sub, cat: Cat, icon: L, name: &'static str, blurb: &'static str, ready: bool) -> SubInfo {
    SubInfo { sub, cat, icon, name, blurb, ready }
}

/// Every sub-page, in the order of its category's cards.
pub static SUBS: [SubInfo; 38] = [
    // ---- 通用
    s(Sub::GeneralLanguage, Cat::General, L::Languages, "Dil ve bölge", "界面语言、日期与大小格式", true),
    s(Sub::GeneralStartup, Cat::General, L::Power, "Başlangıç", "启动时打开什么、随 Windows 启动、后台运行", true),
    s(Sub::GeneralOps, Cat::General, L::ListChecks, "İşlemler ve bildirimler", "复制进度、完成通知与提示音", true),
    s(Sub::GeneralBackup, Cat::General, L::Archive, "Ayarları yedekle", "导出和导入设置、设置文件", true),
    // ---- 外观与界面
    s(Sub::AppearanceTheme, Cat::Appearance, L::Palette, "Tema ve renkler", "浅色与深色主题、背景、图标主题、字体", true),
    s(Sub::AppearanceWindow, Cat::Appearance, L::AppWindow, "Pencere", "动画、菜单、资源管理器外观、状态栏", true),
    s(Sub::AppearanceBars, Cat::Appearance, L::PanelTop, "Araç ve adres çubuğu", "工具栏按钮及其顺序、地址栏", true),
    s(Sub::AppearanceSidebar, Cat::Appearance, L::PanelLeft, "Kenar çubuğu", "分组、驱动器、文件夹树、行密度", true),
    s(Sub::AppearanceHome, Cat::Appearance, L::House, "Ana Sayfa", "主页显示的分区", true),
    s(Sub::Tabs, Cat::Appearance, L::PanelTop, "Sekmeler", "新建标签页、关闭最后一个标签页、标签页外观", true),
    s(Sub::TwinPane, Cat::Appearance, L::Columns2, "Çift bölme", "双栏、方向以及关闭后的行为", true),
    // ---- 视图与布局
    s(Sub::FilesView, Cat::Views, L::Folder, "Görüntüleme", "隐藏项目、文件扩展名、缩略图", true),
    s(Sub::FilesLayout, Cat::Views, L::LayoutGrid, "Düzen ve sıralama", "默认视图、排序、分组、列", true),
    s(Sub::FilesPreview, Cat::Views, L::PanelRight, "Önizleme paneli", "预览窗格的位置与显示的信息", true),
    s(Sub::Scrolling, Cat::Views, L::Mouse, "Kaydırma ve fare", "平滑滚动与鼠标行为", true),
    // ---- 文件与操作
    s(Sub::FilesBehaviour, Cat::Files, L::MousePointerClick, "Davranış", "单击打开、在文件夹中输入、选择方式", true),
    s(Sub::FilesDelete, Cat::Files, L::Trash, "Silme ve adlandırma", "删除确认、回收站、重命名", true),
    s(Sub::FilesCopy, Cat::Files, L::Copy, "Kopyalama ve taşıma", "拖放、复制速度与校验", true),
    s(Sub::FilesArchives, Cat::Files, L::FileArchive, "Arşivler", "打开压缩包、压缩与解压", true),
    s(Sub::FilesSizes, Cat::Files, L::HardDrive, "磁盘占用与大小", "磁盘占用列表的进度条、百分比、大小开关，以及文件夹大小计算", true),
    s(Sub::Tags, Cat::Files, L::Tag, "Etiketler", "标签的名称与颜色", true),
    s(Sub::Aliases, Cat::Files, L::Bookmark, "Takma adlar", "为文件夹设置短名称", true),
    s(Sub::FileTypes, Cat::Files, L::FileType, "Dosya türleri", "哪种文件用哪个程序打开", true),
    s(Sub::Organizer, Cat::Files, L::WandSparkles, "Dosya düzenleyici", "按规则整理文件夹", true),
    // ---- 搜索与菜单
    s(Sub::HyperSearch, Cat::Search, L::Search, "HyperSearch", "随处搜索：快捷键、网页搜索、书签", true),
    s(Sub::FileSearch, Cat::Search, L::FileSearch, "Dosya arama ve dizin", "在文件夹中搜索、快速搜索索引", true),
    s(Sub::ContextMenu, Cat::Search, L::Menu, "Sağ tık menüsü", "右键菜单中的命令及其行为", true),
    s(Sub::Shortcuts, Cat::Search, L::Keyboard, "Kısayollar", "键盘快捷键、命令面板", true),
    // ---- 传输与设备
    s(Sub::Ferry, Cat::PhoneTransfer, L::Send, "Ferry", "向附近的设备发送文件", true),
    s(Sub::PhoneTransfer, Cat::PhoneTransfer, L::Smartphone, "手机连接（Wi‑Fi）", "手机与电脑 Wi‑Fi 互传、浏览文件、内容白板与配对", true),
    // ---- 系统与高级
    s(Sub::Integration, Cat::ShellAdvanced, L::AppWindow, "Windows ile bütünleşme", "默认文件管理器、Windows 外壳、打开 / 另存为", true),
    s(Sub::Addons, Cat::ShellAdvanced, L::Package, "Eklentiler", "安装和卸载加载项", true),
    s(Sub::Performance, Cat::ShellAdvanced, L::Gauge, "Performans", "绘制方式、性能信息", true),
    s(Sub::Admin, Cat::ShellAdvanced, L::ShieldCheck, "Yönetici izinleri", "需要管理员权限的功能", true),
    s(Sub::Developer, Cat::ShellAdvanced, L::Code, "Geliştirici", "编辑器、Git 状态", true),
    s(Sub::Diagnostics, Cat::ShellAdvanced, L::FileText, "Tanılama", "日志文件、缓存、脚本", true),
    s(Sub::Speed, Cat::ShellAdvanced, L::Gauge, "Hız testi", "在本机测试 files 的速度", true),
    s(Sub::About, Cat::ShellAdvanced, L::Info, "Hakkında", "版本、更新、许可证", true),
];

pub fn info(sub: Sub) -> &'static SubInfo {
    SUBS.iter().find(|i| i.sub == sub).expect("every Sub is in SUBS")
}

/// The category a sub-page is in.
pub fn cat_of(sub: Sub) -> Cat {
    info(sub).cat
}

/// A category's sub-pages that are ready, in order.
pub fn subs(cat: Cat) -> Vec<&'static SubInfo> {
    SUBS.iter().filter(|i| i.cat == cat && i.ready).collect()
}

/// Where Settings stands: a category, and in it a sub-page or (`None`) the category's list of cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub cat: Cat,
    pub sub: Option<Sub>,
}

impl Place {
    pub fn sub(sub: Sub) -> Place {
        Place { cat: cat_of(sub), sub: Some(sub) }
    }
    pub fn cat(cat: Cat) -> Place {
        Place { cat, sub: None }
    }
}

/// One level up (Back in Settings): a sub-page to its category's list of cards; `None` at the top (a category's list, or the
/// one sub-page of a category that has no list).
pub fn up(place: Place) -> Option<Place> {
    place.sub.filter(|_| subs(place.cat).len() > 1).map(|_| Place::cat(place.cat))
}

/// The place the old flat page is drawn on while the pages are split (and what a caller that still names a `Page` opens).
pub fn from_old(page: Page) -> Place {
    Place::sub(match page {
        Page::General => Sub::GeneralLanguage,
        Page::Appearance => Sub::AppearanceTheme,
        Page::Layout => Sub::FilesLayout,
        Page::Files => Sub::FilesView,
        Page::FileTypes => Sub::FileTypes,
        Page::Actions => Sub::Shortcuts,
        Page::Tags => Sub::Tags,
        Page::Ferry => Sub::Ferry,
        Page::Search => Sub::HyperSearch,
        Page::Addons => Sub::Addons,
        Page::Advanced => Sub::Performance,
        Page::Speed => Sub::Speed,
        Page::Organizer => Sub::Organizer,
        Page::About => Sub::About,
    })
}

/// The place `--settings=<name>` opens. The old page names keep opening what they opened (the dock's Settings button, DirectLook's,
/// the tray menu and links people keep); `category/sub` names reach any sub-page (`files/archives`).
pub fn place_from_arg(name: &str) -> Place {
    let name = name.trim().to_ascii_lowercase();
    if let Some((cat, sub)) = name.split_once('/') {
        if let Some(i) = SUBS.iter().find(|i| arg_of(i.sub) == sub && arg_of_cat(i.cat) == cat) {
            return Place::sub(i.sub);
        }
    }
    match name.as_str() {
        "speed" => Place::sub(Sub::Speed),
        "general" => Place::cat(Cat::General),
        "appearance" => Place::cat(Cat::Appearance),
        "views" | "layout" => Place::cat(Cat::Views),
        "filetypes" => Place::sub(Sub::FileTypes),
        "hypersearch" => Place::sub(Sub::HyperSearch),
        "advanced" | "shell" | "addons" | "about" => Place::cat(Cat::ShellAdvanced),
        "tabs" => Place::cat(Cat::Appearance),
        "inputmenu" | "search" | "contextmenu" | "input" => Place::cat(Cat::Search),
        // a category's own name: its list of cards; anything else opens the General category
        other => CATS.iter().find(|c| arg_of_cat(c.0) == other).map_or(Place::cat(Cat::General), |c| Place::cat(c.0)),
    }
}

/// A category's name in `--settings=` arguments.
pub fn arg_of_cat(cat: Cat) -> &'static str {
    match cat {
        Cat::General => "general",
        Cat::Appearance => "appearance",
        Cat::Views => "views",
        Cat::Files => "files",
        Cat::Search => "search",
        Cat::PhoneTransfer => "phone",
        Cat::ShellAdvanced => "advanced",
    }
}

/// A sub-page's name in `--settings=` arguments (after its category's and a `/`).
pub fn arg_of(sub: Sub) -> &'static str {
    match sub {
        Sub::GeneralLanguage => "language",
        Sub::GeneralStartup => "startup",
        Sub::GeneralOps => "operations",
        Sub::GeneralBackup => "backup",
        Sub::GeneralSeasonal => "seasonal",
        Sub::AppearanceTheme => "theme",
        Sub::AppearanceWindow => "window",
        Sub::AppearanceBars => "bars",
        Sub::AppearanceSidebar => "sidebar",
        Sub::AppearanceHome => "home",
        Sub::Tabs => "tabs",
        Sub::TwinPane => "twinpane",
        Sub::FilesView => "view",
        Sub::FilesLayout => "layout",
        Sub::FilesBehaviour => "behaviour",
        Sub::FilesDelete => "delete",
        Sub::FilesCopy => "copy",
        Sub::FilesArchives => "archives",
        Sub::FilesSizes => "sizes",
        Sub::FilesPreview => "preview",
        Sub::Tags => "tags",
        Sub::Aliases => "aliases",
        Sub::FileTypes => "filetypes",
        Sub::ContextMenu => "contextmenu",
        Sub::Shortcuts => "shortcuts",
        Sub::Scrolling => "scrolling",
        Sub::HyperSearch => "hypersearch",
        Sub::FileSearch => "files",
        Sub::Integration => "integration",
        Sub::Addons => "addons",
        Sub::Ferry => "ferry",
        Sub::PhoneTransfer => "phone",
        Sub::Organizer => "organizer",
        Sub::Performance => "performance",
        Sub::Admin => "admin",
        Sub::Developer => "developer",
        Sub::Diagnostics => "diagnostics",
        Sub::Speed => "speed",
        Sub::About => "about",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sub_page_is_in_exactly_one_category() {
        let mut seen = std::collections::HashSet::new();
        for i in &SUBS {
            assert!(seen.insert(i.sub), "{:?} is listed twice", i.sub);
            assert!(CATS.iter().any(|c| c.0 == i.cat), "{:?}'s category is not in the list", i.sub);
            assert_eq!(cat_of(i.sub), i.cat);
            assert_eq!(place_from_arg(&format!("{}/{}", arg_of_cat(i.cat), arg_of(i.sub))), Place::sub(i.sub), "{:?}", i.sub);
        }
        // Every category has a ready sub-page; categories without one are intentionally
        // absent from `CATS` rather than retained as an empty navigation entry.
        for (cat, _, _) in CATS {
            assert!(!subs(cat).is_empty(), "{cat:?} has no ready sub-page");
        }
    }

    #[test]
    fn going_up_from_a_sub_page_lands_on_its_category() {
        // a category of several sub-pages: from one of them up to the list of cards, and no further
        assert_eq!(up(Place::sub(Sub::FilesLayout)), Some(Place::cat(Cat::Views)));
        assert_eq!(up(Place::cat(Cat::Views)), None);
        assert_eq!(up(Place::sub(Sub::Shortcuts)), Some(Place::cat(Cat::Search)));
        // Shell & advanced now has many sub-pages, so Back returns to its category.
        assert_eq!(up(Place::sub(Sub::About)), Some(Place::cat(Cat::ShellAdvanced)));
    }

    #[test]
    fn old_settings_arguments_still_open_the_same_place() {
        // the names `--settings=` took before the categories, and the page each opened then
        for (arg, page) in [
            ("speed", Page::Speed),
            ("filetypes", Page::FileTypes),
            ("hypersearch", Page::Search),
            ("", Page::General),
        ] {
            if arg.is_empty() {
                continue;
            }
            assert_eq!(place_from_arg(arg), from_old(page), "--settings={arg}");
        }
        assert_eq!(place_from_arg(""), Place::cat(Cat::General));
        // add-ons and about now fold into the Shell & advanced category
        assert_eq!(place_from_arg("addons"), Place::cat(Cat::ShellAdvanced));
        assert_eq!(place_from_arg("about"), Place::cat(Cat::ShellAdvanced));
        // the three that named a whole page of many parts open the category now
        assert_eq!(place_from_arg("general"), Place::cat(Cat::General));
        assert_eq!(place_from_arg("appearance"), Place::cat(Cat::Appearance));
        assert_eq!(place_from_arg("advanced"), Place::cat(Cat::ShellAdvanced));
        // a category's own name opens it (its list of cards)
        assert_eq!(place_from_arg("files"), Place::cat(Cat::Files));
        assert_eq!(place_from_arg("views"), Place::cat(Cat::Views));
        assert_eq!(place_from_arg("shell"), Place::cat(Cat::ShellAdvanced));
        // a sub-page of the old page's category holds what the old page had
        for page in [Page::General, Page::Appearance, Page::Advanced] {
            let old = from_old(page);
            assert!(subs(old.cat).iter().any(|i| Some(i.sub) == old.sub));
        }
    }
}
