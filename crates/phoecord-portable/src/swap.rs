//! The folders beside the launcher and the swap between them.
//!
//! `app\` is PhoeCord. A new release is unpacked into `app.new\`, then `app\` becomes `app.old\`
//! and `app.new\` becomes `app\`. `app.old\` stays until the new copy has started once (the
//! next start of the launcher removes it); if the swap or the start fails, the old one comes back.

use crate::{Failure, Result, disk};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const MARKER: &str = "portable.txt";
const MARKER_TEXT: &str = "PhoeCord Portable: this file turns PhoeCord's portable mode on.\r\n\
Everything PhoeCord and Discord keep is in the data folder next to it.\r\n";

/// The executable names PhoeCord looks for in a Phoenix folder (`discord_build::CLIENTS`).
const PHOENIX_CLIENTS: [&str; 4] = [
    "Discord.exe",
    "DiscordDevelopment.exe",
    "DiscordPTB.exe",
    "DiscordCanary.exe",
];

/// `runtime_executable` of a `discord-packaging.json`, when it is a bare file name. Read by hand
/// (one string field) so the launcher needs no JSON library.
fn packaged_name(json: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(json).ok()?;
    let rest = &text[text.find("\"runtime_executable\"")? + "\"runtime_executable\"".len()..];
    let rest = rest
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?;
    let name = &rest[..rest.find('"')?];
    (!name.is_empty() && !name.contains(['\\', '/', ':']) && !name.contains(".."))
        .then(|| name.to_string())
}

/// How long a move waits for a file inside the folder to be let go.
const RENAME_WAIT: Duration = Duration::from_secs(10);

/// Moves a folder. Windows refuses it ("Access is denied") while any file inside is open, and an
/// antivirus opens programs right after they are written: such a refusal is tried again for a while.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let until = Instant::now() + RENAME_WAIT;
    loop {
        match std::fs::rename(from, to) {
            // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION
            Err(e)
                if cfg!(windows)
                    && matches!(e.raw_os_error(), Some(5 | 32))
                    && Instant::now() < until =>
            {
                std::thread::sleep(Duration::from_millis(200));
            }
            done => return done,
        }
    }
}

/// The folder is taken by this launcher ([`Folders::lock`]).
pub struct Lock(#[allow(dead_code)] Option<std::fs::File>);

/// The folders of one portable install.
#[derive(Clone, Debug)]
pub struct Folders {
    root: PathBuf,
}

impl Folders {
    pub fn new(root: impl Into<PathBuf>) -> Folders {
        Folders { root: root.into() }
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn marker(&self) -> PathBuf {
        self.root.join(MARKER)
    }
    pub fn data(&self) -> PathBuf {
        self.root.join("data")
    }
    pub fn log(&self) -> PathBuf {
        self.data().join("launcher.log")
    }
    pub fn app(&self) -> PathBuf {
        self.root.join("app")
    }
    pub fn app_new(&self) -> PathBuf {
        self.root.join("app.new")
    }
    pub fn app_old(&self) -> PathBuf {
        self.root.join("app.old")
    }
    pub fn exe(&self) -> PathBuf {
        self.app().join("phoecord.exe")
    }
    /// PhoeCord's settings window, shipped in PhoeCord's release zip after 1.0.3.
    pub fn installer(&self) -> PathBuf {
        self.app().join("phoecord-installer.exe")
    }

    pub fn version_file(&self) -> PathBuf {
        self.app().join("version.txt")
    }

    /// `phoenix\`: Discord Phoenix, downloaded and updated by PhoeCord (never by the launcher).
    pub fn phoenix(&self) -> PathBuf {
        self.root.join("phoenix")
    }
    /// Where PhoeCord's portable mode installs and finds Phoenix: `phoenix\DiscordPhoenix\app`.
    pub fn phoenix_app(&self) -> PathBuf {
        self.phoenix().join("DiscordPhoenix").join("app")
    }
    /// Whether a Phoenix client is in `phoenix\DiscordPhoenix\app`: the executable
    /// `discord-packaging.json` names, else one of the names PhoeCord knows.
    pub fn phoenix_installed(&self) -> bool {
        let app = self.phoenix_app();
        let named = std::fs::read(app.join("discord-packaging.json"))
            .ok()
            .and_then(|b| packaged_name(&b))
            .is_some_and(|n| app.join(n).is_file());
        named || PHOENIX_CLIENTS.iter().any(|name| app.join(name).is_file())
    }

    /// `portable.txt` and `data\` exist.
    pub fn ensure(&self) -> Result<()> {
        std::fs::create_dir_all(self.data()).map_err(|e| disk("create data", e))?;
        if !self.marker().exists() {
            std::fs::write(self.marker(), MARKER_TEXT)
                .map_err(|e| disk("write portable.txt", e))?;
        }
        Ok(())
    }

    /// Takes this folder for one launcher at a time, waiting up to `wait` for another to finish.
    /// `None`: another one is still at work. Held until the value is dropped (or the process ends).
    pub fn lock(&self, wait: Duration) -> Option<Lock> {
        let until = Instant::now() + wait;
        loop {
            let mut open = std::fs::OpenOptions::new();
            open.create(true).truncate(false).write(true);
            #[cfg(windows)]
            std::os::windows::fs::OpenOptionsExt::share_mode(&mut open, 0);
            match open.open(self.data().join("launcher.lock")) {
                Ok(f) => return Some(Lock(Some(f))),
                // ERROR_SHARING_VIOLATION
                Err(e) if cfg!(windows) && e.raw_os_error() == Some(32) => {
                    if Instant::now() >= until {
                        return None;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                // A folder that cannot be written: nothing to guard.
                Err(_) => return Some(Lock(None)),
            }
        }
    }

    /// The installed version, from `app\version.txt`. `None` also when a file PhoeCord needs is
    /// gone (an antivirus took the loader): that `app\` has to be downloaded again.
    pub fn installed(&self) -> Option<semver::Version> {
        crate::package::check_layout(&self.app()).ok()?;
        let text = std::fs::read_to_string(self.version_file()).ok()?;
        semver::Version::parse(text.trim()).ok()
    }

    /// Housekeeping at the start of a run. Returns what it did, for the log.
    ///
    /// - A start that died between the two renames left no `app\`: the old one comes back.
    /// - `app.old\` with a working `app\` means the new copy has been started once: it goes.
    /// - `app.new\` is a leftover of a download that did not finish: it goes.
    pub fn tidy(&self) -> Vec<String> {
        let mut did = Vec::new();
        if !self.app().exists() && self.app_old().exists() {
            match rename(&self.app_old(), &self.app()) {
                Ok(()) => did.push("restored app from app.old".to_string()),
                Err(e) => did.push(format!("could not restore app from app.old: {e}")),
            }
        } else if self.exe().is_file() && self.app_old().exists() {
            match std::fs::remove_dir_all(self.app_old()) {
                Ok(()) => did.push("removed app.old".to_string()),
                Err(e) => did.push(format!("could not remove app.old: {e}")),
            }
        }
        if self.app_new().exists() {
            match std::fs::remove_dir_all(self.app_new()) {
                Ok(()) => did.push("removed a leftover app.new".to_string()),
                Err(e) => did.push(format!("could not remove app.new: {e}")),
            }
        }
        did
    }

    /// `app.new\` becomes `app\`, the previous `app\` (if any) becomes `app.old\`.
    /// On any failure the old app stays (or is put back) and `app.new\` is left for the caller.
    pub fn swap_in(&self) -> Result<()> {
        let (app, new, old) = (self.app(), self.app_new(), self.app_old());
        if old.exists() {
            std::fs::remove_dir_all(&old).map_err(|e| disk("remove app.old", e))?;
        }
        let had_app = app.exists();
        if had_app {
            rename(&app, &old).map_err(|e| disk("move app to app.old", e))?;
        }
        if let Err(e) = rename(&new, &app) {
            if had_app && let Err(back) = rename(&old, &app) {
                return Err(Failure::Disk(format!(
                    "move app.new to app: {e}; and putting the old app back failed: {back}"
                )));
            }
            return Err(disk("move app.new to app", e));
        }
        Ok(())
    }

    /// Undoes [`Self::swap_in`] after the new app did not start: `app.old\` comes back, or, on a
    /// first install, `app\` is removed so the next start downloads again.
    pub fn roll_back(&self) -> Result<()> {
        let (app, old) = (self.app(), self.app_old());
        // The failed copy is moved away first (it may be locked); removing it is best effort.
        let failed = self.root.join("app.failed");
        let _ = std::fs::remove_dir_all(&failed);
        if app.exists() {
            rename(&app, &failed).map_err(|e| disk("move the failed app away", e))?;
        }
        if old.exists() {
            rename(&old, &app).map_err(|e| disk("restore app.old", e))?;
        }
        let _ = std::fs::remove_dir_all(&failed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders(name: &str) -> Folders {
        let d = std::env::temp_dir().join(format!("pp-swap-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Folders::new(d)
    }

    fn put(dir: &Path, marker: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("phoecord.exe"), marker).unwrap();
        std::fs::create_dir_all(dir.join("loader")).unwrap();
        std::fs::write(dir.join("loader").join("version.dll"), "dll").unwrap();
    }

    fn marker(dir: &Path) -> String {
        std::fs::read_to_string(dir.join("phoecord.exe")).unwrap()
    }

    #[test]
    fn phoenix_is_found_by_a_known_name_or_by_discord_packaging_json() {
        let f = folders("phoenix");
        assert!(!f.phoenix_installed());
        let app = f.phoenix_app();
        assert!(app.ends_with(Path::new("phoenix").join("DiscordPhoenix").join("app")));
        std::fs::create_dir_all(&app).unwrap();
        assert!(!f.phoenix_installed(), "an empty folder is not an install");
        std::fs::write(app.join("Other.exe"), "x").unwrap();
        assert!(!f.phoenix_installed());
        std::fs::write(
            app.join("discord-packaging.json"),
            r#"{ "runtime_executable" : "Other.exe" }"#,
        )
        .unwrap();
        assert!(f.phoenix_installed());
        std::fs::remove_file(app.join("Other.exe")).unwrap();
        std::fs::write(app.join("DiscordCanary.exe"), "x").unwrap();
        assert!(f.phoenix_installed());
    }

    #[test]
    fn a_packaging_name_with_a_path_is_ignored() {
        assert_eq!(
            packaged_name(br#"{"runtime_executable":"A.exe"}"#).as_deref(),
            Some("A.exe")
        );
        assert_eq!(
            packaged_name(br#"{"runtime_executable":"..\\A.exe"}"#),
            None
        );
        assert_eq!(
            packaged_name(br#"{"runtime_executable":"sub/A.exe"}"#),
            None
        );
        assert_eq!(packaged_name(br#"{"x":1}"#), None);
    }

    #[test]
    fn ensure_makes_the_marker_and_data_once() {
        let f = folders("ensure");
        f.ensure().unwrap();
        assert!(f.data().is_dir());
        assert!(f.marker().is_file());
        std::fs::write(f.marker(), "mine").unwrap();
        f.ensure().unwrap();
        assert_eq!(std::fs::read_to_string(f.marker()).unwrap(), "mine");
    }

    #[test]
    fn installed_needs_an_exe_and_a_readable_version() {
        let f = folders("installed");
        assert!(f.installed().is_none());
        std::fs::create_dir_all(f.app()).unwrap();
        std::fs::write(f.version_file(), "1.0.2\n").unwrap();
        assert!(f.installed().is_none(), "no exe");
        put(&f.app(), "x");
        assert_eq!(f.installed().unwrap().to_string(), "1.0.2");
        std::fs::write(f.version_file(), "garbage").unwrap();
        assert!(f.installed().is_none());
    }

    #[test]
    fn a_swap_keeps_the_old_app_beside() {
        let f = folders("swap");
        put(&f.app(), "old");
        put(&f.app_new(), "new");
        f.swap_in().unwrap();
        assert_eq!(marker(&f.app()), "new");
        assert_eq!(marker(&f.app_old()), "old");
        assert!(!f.app_new().exists());
    }

    /// An antivirus holds a program it scans; the folder around it cannot be moved until then.
    #[cfg(windows)]
    #[test]
    fn a_file_held_for_a_moment_does_not_fail_the_swap() {
        let f = folders("held");
        put(&f.app(), "old");
        put(&f.app_new(), "new");
        let held = std::fs::File::open(f.app_new().join("phoecord.exe")).unwrap();
        assert!(std::fs::rename(f.app_new(), f.root().join("x")).is_err());
        let scan = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(700));
            drop(held);
        });
        f.swap_in().unwrap();
        scan.join().unwrap();
        assert_eq!(marker(&f.app()), "new");
    }

    #[test]
    fn a_first_install_needs_no_old_app() {
        let f = folders("first");
        put(&f.app_new(), "new");
        f.swap_in().unwrap();
        assert_eq!(marker(&f.app()), "new");
        assert!(!f.app_old().exists());
    }

    #[test]
    fn a_failed_swap_keeps_the_old_app() {
        let f = folders("fail");
        put(&f.app(), "old");
        // No app.new: the second rename fails.
        assert!(f.swap_in().is_err());
        assert_eq!(marker(&f.app()), "old");
        assert!(!f.app_old().exists());
    }

    #[test]
    fn a_stale_app_old_is_replaced_by_the_next_swap() {
        let f = folders("stale");
        put(&f.app(), "cur");
        put(&f.app_old(), "ancient");
        put(&f.app_new(), "new");
        f.swap_in().unwrap();
        assert_eq!(marker(&f.app_old()), "cur");
    }

    #[test]
    fn rollback_brings_the_old_app_back() {
        let f = folders("roll");
        put(&f.app(), "old");
        put(&f.app_new(), "new");
        f.swap_in().unwrap();
        f.roll_back().unwrap();
        assert_eq!(marker(&f.app()), "old");
        assert!(!f.app_old().exists());
        assert!(!f.root().join("app.failed").exists());
    }

    #[test]
    fn rollback_of_a_first_install_removes_it() {
        let f = folders("roll1");
        put(&f.app_new(), "new");
        f.swap_in().unwrap();
        f.roll_back().unwrap();
        assert!(!f.app().exists());
    }

    #[test]
    fn tidy_removes_old_after_a_working_start_and_leftovers() {
        let f = folders("tidy");
        put(&f.app(), "cur");
        put(&f.app_old(), "old");
        put(&f.app_new(), "half");
        let did = f.tidy();
        assert_eq!(did.len(), 2, "{did:?}");
        assert!(!f.app_old().exists() && !f.app_new().exists());
        assert_eq!(marker(&f.app()), "cur");
    }

    #[test]
    fn tidy_restores_the_old_app_after_a_crash_between_the_renames() {
        let f = folders("crash");
        put(&f.app_old(), "old");
        put(&f.app_new(), "new");
        f.tidy();
        assert_eq!(marker(&f.app()), "old");
        assert!(!f.app_new().exists());
    }
}
