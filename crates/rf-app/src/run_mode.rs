//! "How files runs": one choice at the top of Settings › General that sets the switches people kept asking about together
//! (Discord and GitHub, December 2026: "Win+E opens Explorer"). The switches stay where they are, for fine control; the card
//! says "Custom" when they do not match a mode.
//!
//! The two everyday modes are:
//! * beside Explorer: an app, nothing of Windows is changed;
//! * instead of Explorer: folders and Win+E open in files (default file manager, Explorer's folder windows caught), and it keeps
//!   running in the background after it starts. Choosing this mode does not add a Windows sign-in entry; the user can enable
//!   "Start with Windows" separately.
//!
//! The experimental "files as the Windows shell" (Explorer never starts, files owns the desktop/taskbar/Start) and its watchdog
//! were removed together in the lightweight cut. This file is the pure rules; the card is in `settings_view`.

/// What is on now, as the card reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Facts {
    pub default_fm: bool,
    pub catch_explorer: bool,
    pub background: bool,
    pub start_with_windows: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Beside,
    Instead,
}

impl Mode {
    pub const ALL: [Mode; 2] = [Mode::Beside, Mode::Instead];
}

/// The mode the switches make, or `None` ("Custom") when they make none. Starting with Windows is not looked at: it is set when a
/// mode is chosen but turning it off later does not make a different set-up.
pub fn mode_of(f: &Facts) -> Option<Mode> {
    match (f.default_fm, f.catch_explorer, f.background) {
        (false, false, _) => Some(Mode::Beside),
        (true, true, true) => Some(Mode::Instead),
        _ => None,
    }
}

/// What choosing a mode changes: `None` leaves a switch as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Plan {
    pub default_fm: Option<bool>,
    pub catch_explorer: Option<bool>,
    pub background: Option<bool>,
    pub start_with_windows: Option<bool>,
}

/// What choosing `to` changes, from what is on now.
pub fn plan(to: Mode, now: &Facts) -> Plan {
    let mut p = Plan::default();
    let mut set = |slot: &mut Option<bool>, current: bool, want: bool| {
        if current != want {
            *slot = Some(want);
        }
    };
    let (fm, catch, bg, start) = match to {
        Mode::Beside => (false, false, None, None),
        Mode::Instead => (true, true, Some(true), Some(false)),
    };
    set(&mut p.default_fm, now.default_fm, fm);
    set(&mut p.catch_explorer, now.catch_explorer, catch);
    if let Some(bg) = bg {
        set(&mut p.background, now.background, bg);
    }
    if let Some(start) = start {
        set(&mut p.start_with_windows, now.start_with_windows, start);
    }
    p
}

/// The facts of the plain settings (the rest live in Windows' registry and are read by the card).
pub fn facts(s: &crate::settings::Settings, default_fm: bool, start_with_windows: bool) -> Facts {
    Facts { default_fm, catch_explorer: s.catch_explorer_windows, background: s.run_in_background, start_with_windows }
}

/// The plain settings of a plan put into `s` (the registry's part is the card's).
pub fn apply_settings(s: &mut crate::settings::Settings, plan: &Plan) {
    if let Some(v) = plan.catch_explorer {
        s.catch_explorer_windows = v;
    }
    if let Some(v) = plan.background {
        s.run_in_background = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(default_fm: bool, catch_explorer: bool, background: bool) -> Facts {
        Facts { default_fm, catch_explorer, background, start_with_windows: false }
    }

    #[test]
    fn the_switches_make_one_mode_or_custom() {
        assert_eq!(mode_of(&Facts::default()), Some(Mode::Beside));
        assert_eq!(mode_of(&facts(false, false, true)), Some(Mode::Beside), "running in the background alone is still beside");
        assert_eq!(mode_of(&facts(true, true, true)), Some(Mode::Instead));
        // the default file manager alone: neither is one of the modes
        assert_eq!(mode_of(&facts(true, false, false)), None);
    }

    #[test]
    fn choosing_a_mode_makes_the_switches_read_as_that_mode() {
        let starts = [Facts::default(), facts(false, false, false), facts(true, true, true), facts(true, false, true)];
        for now in starts {
            for to in Mode::ALL.into_iter() {
                let p = plan(to, &now);
                let after = Facts {
                    default_fm: p.default_fm.unwrap_or(now.default_fm),
                    catch_explorer: p.catch_explorer.unwrap_or(now.catch_explorer),
                    background: p.background.unwrap_or(now.background),
                    start_with_windows: p.start_with_windows.unwrap_or(now.start_with_windows),
                };
                assert_eq!(mode_of(&after), Some(to), "from {now:?} to {to:?}");
            }
        }
    }

    #[test]
    fn a_mode_changes_only_what_differs() {
        let now = facts(true, true, true);
        let mut started = now;
        started.start_with_windows = true;
        assert_eq!(
            plan(Mode::Instead, &started),
            Plan {
                start_with_windows: Some(false),
                ..Plan::default()
            }
        );
        // Already off: there is no registry write to repeat.
        assert_eq!(plan(Mode::Instead, &now).start_with_windows, None);
        // going back beside leaves the background and the start alone
        let p = plan(Mode::Beside, &now);
        assert_eq!((p.background, p.start_with_windows), (None, None));
    }
}
