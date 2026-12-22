//! What both executables do: `PhoeCord Portable.exe` and `PhoeCord Settings.exe` differ only in the
//! [`Mode`] they start with.

use crate::fetch::HttpFetch;
use crate::run::{Deps, LAUNCH_ARGS, Mode, SETTINGS_FLAG, run_mode};
use crate::swap::Folders;
use crate::{phoenix, release, ui};
use std::ffi::OsStr;
use std::path::Path;

/// `--settings` among the arguments (after the program name) turns the launcher into the settings
/// entry; anything else is ignored.
pub fn mode_from_args<S: AsRef<OsStr>>(args: impl IntoIterator<Item = S>) -> Mode {
    if args
        .into_iter()
        .any(|a| a.as_ref() == OsStr::new(SETTINGS_FLAG))
    {
        Mode::Settings
    } else {
        Mode::Launch
    }
}

#[cfg(windows)]
fn no_window(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn no_window(_: &mut std::process::Command) {}

fn spawn(exe: &Path, root: &Path) -> std::io::Result<()> {
    let mut cmd = std::process::Command::new(exe);
    cmd.args(LAUNCH_ARGS).current_dir(root);
    no_window(&mut cmd);
    // PhoeCord keeps running on its own; the launcher does not wait for it.
    cmd.spawn().map(drop)
}

/// The settings window is a GUI program: no arguments, detached, not waited for.
fn spawn_settings(exe: &Path, root: &Path) -> std::io::Result<()> {
    let mut cmd = std::process::Command::new(exe);
    cmd.current_dir(root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn().map(drop)
}

/// PhoeCord's own downloader, with a window that says how far it is.
fn install_phoenix(exe: &Path, root: &Path) -> Result<(), String> {
    let window = ui::Progress::open("Downloading Discord Phoenix (first start only)...");
    phoenix::install(exe, root, &|line| {
        if let Some(text) = phoenix::status(line) {
            window.set(&text);
        }
    })
}

/// Runs one start in `mode` and returns the process exit code.
pub fn start(mode: Mode) -> i32 {
    let root = match std::env::current_exe() {
        Ok(exe) => exe.parent().map(Path::to_path_buf),
        Err(_) => None,
    };
    let Some(root) = root else {
        ui::message(ui::Kind::Error, "Cannot find the folder of this program.");
        return 1;
    };
    let folders = Folders::new(root);
    let lookup = if folders.exe().is_file() {
        HttpFetch::LOOKUP_UPDATE
    } else {
        HttpFetch::LOOKUP_FIRST
    };
    let fetch = HttpFetch::new(lookup);
    let deps = Deps {
        fetch: &fetch,
        key: release::UPDATE_KEY_2,
        spawn: &spawn,
        busy: &|text| Box::new(ui::Progress::open(text)),
        notify: &ui::message,
        confirm: &ui::confirm,
        install_phoenix: &install_phoenix,
        spawn_settings: &spawn_settings,
    };
    run_mode(mode, &folders, &deps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_flag_picks_the_settings_mode() {
        assert_eq!(mode_from_args(["--settings"]), Mode::Settings);
        assert_eq!(mode_from_args(["x", "--settings"]), Mode::Settings);
        assert_eq!(mode_from_args(Vec::<String>::new()), Mode::Launch);
        assert_eq!(mode_from_args(["--setting"]), Mode::Launch);
    }
}
