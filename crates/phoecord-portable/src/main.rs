//! `PhoeCord Portable.exe`: no console window; errors go to a message box and `data\launcher.log`.
#![cfg_attr(windows, windows_subsystem = "windows")]

use phoecord_portable::fetch::HttpFetch;
use phoecord_portable::run::{Deps, LAUNCH_ARGS, run};
use phoecord_portable::swap::Folders;
use phoecord_portable::{phoenix, release, ui};
use std::path::Path;

fn spawn(exe: &Path, root: &Path) -> std::io::Result<()> {
    let mut cmd = std::process::Command::new(exe);
    cmd.args(LAUNCH_ARGS).current_dir(root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    // PhoeCord keeps running on its own; the launcher does not wait for it.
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

fn main() {
    let root = match std::env::current_exe() {
        Ok(exe) => exe.parent().map(Path::to_path_buf),
        Err(_) => None,
    };
    let Some(root) = root else {
        ui::message(ui::Kind::Error, "Cannot find the folder of this program.");
        std::process::exit(1);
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
        notify: &ui::message,
        confirm: &ui::confirm,
        install_phoenix: &install_phoenix,
    };
    std::process::exit(run(&folders, &deps));
}
