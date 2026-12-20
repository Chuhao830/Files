//! "How files runs": one choice at the top of Settings › General that sets the switches people kept asking about together
//! (Discord and GitHub, December 2026: "the Windows key opens Windows' Start", "am I in shell mode?", "Win+E opens Explorer"). The
//! switches stay where they are, for fine control; the card says "Custom" when they do not match a mode.
//!
//! The two everyday modes are:
//! * beside Explorer: an app, nothing of Windows is changed;
//! * instead of Explorer: folders and Win+E open in files (default file manager, Explorer's folder windows caught), and it starts
//!   with Windows and waits in the background so Win+E is caught at once;
//! * the Windows shell (experimental): Explorer does not start from the next sign-in.
//!
//! Left out on purpose: files in other programs' Open / Save dialogs (it runs inside those programs and has its own risks,
//! issue 1162), and the parts' own troubleshooting values. This file is the pure rules; the card is in `settings_view`.

/// What is on now, as the card reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Facts {
    pub default_fm: bool,
    pub catch_explorer: bool,
    pub background: bool,
    pub start_with_windows: bool,
    /// The shell switch (the Winlogon value naming our guard): `None` where there is no guard (a portable or Store copy).
    pub shell: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Beside,
    Instead,
    Shell,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Beside, Mode::Instead, Mode::Shell];
}

/// The mode the switches make, or `None` ("Custom") when they make none. Starting with Windows is not looked at: it is set when a
/// mode is chosen but turning it off later does not make a different set-up.
pub fn mode_of(f: &Facts) -> Option<Mode> {
    let shell = f.shell.unwrap_or(false);
    match (f.default_fm, f.catch_explorer, f.background, shell) {
        (false, false, _, false) => Some(Mode::Beside),
        (true, true, true, false) => Some(Mode::Instead),
        (true, _, _, true) => Some(Mode::Shell),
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
    pub shell: Option<bool>,
}

/// What choosing `to` changes, from what is on now. `running_as_shell`: this sign-in has no Explorer (files is the shell now,
/// whatever the switch says for the next one).
pub fn plan(to: Mode, now: &Facts, running_as_shell: bool) -> Plan {
    let mut p = Plan::default();
    let mut set = |slot: &mut Option<bool>, current: bool, want: bool| {
        if current != want {
            *slot = Some(want);
        }
    };
    let (fm, catch, bg, start, shell) = match to {
        Mode::Beside => (false, false, None, None, false),
        Mode::Instead => (true, true, Some(true), Some(true), false),
        Mode::Shell => (true, true, Some(true), None, true),
    };
    set(&mut p.default_fm, now.default_fm, fm);
    set(&mut p.catch_explorer, now.catch_explorer, catch);
    if let Some(bg) = bg {
        set(&mut p.background, now.background, bg);
    }
    if let Some(start) = start {
        set(&mut p.start_with_windows, now.start_with_windows, start);
    }
    let _ = running_as_shell;
    if let Some(on) = now.shell {
        set(&mut p.shell, on, shell);
    }
    p
}

/// The facts of the plain settings (the rest live in Windows' registry and are read by the card).
pub fn facts(s: &crate::settings::Settings, default_fm: bool, start_with_windows: bool, shell: Option<bool>) -> Facts {
    Facts { default_fm, catch_explorer: s.catch_explorer_windows, background: s.run_in_background, start_with_windows, shell }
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

    fn facts(default_fm: bool, catch_explorer: bool, background: bool, shell: bool) -> Facts {
        Facts { default_fm, catch_explorer, background, start_with_windows: false, shell: Some(shell) }
    }

    #[test]
    fn the_switches_make_one_mode_or_custom() {
        assert_eq!(mode_of(&Facts::default()), Some(Mode::Beside));
        assert_eq!(mode_of(&facts(false, false, true, false)), Some(Mode::Beside), "running in the background alone is still beside");
        assert_eq!(mode_of(&facts(true, true, true, false)), Some(Mode::Instead));
        assert_eq!(mode_of(&facts(true, true, true, true)), Some(Mode::Shell));
        // the default file manager alone: neither is one of the modes
        assert_eq!(mode_of(&facts(true, false, false, false)), None);
        // no guard (portable): the shell is read as off
        assert_eq!(mode_of(&Facts { shell: None, ..facts(true, true, true, false) }), Some(Mode::Instead));
    }

    #[test]
    fn choosing_a_mode_makes_the_switches_read_as_that_mode() {
        let starts = [Facts::default(), facts(false, false, false, false), facts(true, true, true, true), facts(true, false, true, false)];
        for now in starts {
            // (the shell is offered only where there is a guard: `shell: None` has no switch to set)
            for to in Mode::ALL.into_iter().filter(|m| *m != Mode::Shell || now.shell.is_some()) {
                let p = plan(to, &now, false);
                let after = Facts {
                    default_fm: p.default_fm.unwrap_or(now.default_fm),
                    catch_explorer: p.catch_explorer.unwrap_or(now.catch_explorer),
                    background: p.background.unwrap_or(now.background),
                    start_with_windows: p.start_with_windows.unwrap_or(now.start_with_windows),
                    shell: p.shell.or(now.shell),
                };
                assert_eq!(mode_of(&after), Some(to), "from {now:?} to {to:?}");
            }
        }
    }

    #[test]
    fn a_mode_changes_only_what_differs() {
        let now = facts(true, true, true, false);
        assert_eq!(plan(Mode::Instead, &Facts { start_with_windows: true, ..now }, false), Plan::default());
        // going back beside leaves the background and the start alone
        let p = plan(Mode::Beside, &now, false);
        assert_eq!((p.background, p.start_with_windows), (None, None));
    }

    #[test]
    fn without_a_guard_the_shell_switch_is_not_touched() {
        let now = Facts { shell: None, ..facts(false, false, false, false) };
        assert_eq!(plan(Mode::Shell, &now, false).shell, None);
    }
}
