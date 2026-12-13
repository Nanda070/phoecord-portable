//! `PhoeCord Portable.exe`: no console window; errors go to a message box and `data\launcher.log`.
//! `--settings` opens PhoeCord's settings window instead of starting Discord.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    let mode = phoecord_portable::entry::mode_from_args(std::env::args_os().skip(1));
    std::process::exit(phoecord_portable::entry::start(mode));
}
