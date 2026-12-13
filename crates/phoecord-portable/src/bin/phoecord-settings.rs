//! `PhoeCord Settings.exe`: opens PhoeCord's settings window from the portable folder. It gets
//! `app\` ready like the launcher does, never starts Discord and never downloads Phoenix.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    std::process::exit(phoecord_portable::entry::start(
        phoecord_portable::run::Mode::Settings,
    ));
}
