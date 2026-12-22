//! One start of the launcher.

use crate::fetch::{Fetch, LOOKUP_LIMIT, ZIP_LIMIT};
use crate::log::Log;
use crate::swap::Folders;
use crate::ui::Kind;
use crate::{Failure, Result, package, phoenix, release};
use semver::Version;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What a start needs from the outside; tests replace all of it.
pub struct Deps<'a> {
    pub fetch: &'a dyn Fetch,
    /// The minisign public key (`minisign.pub` text) releases are checked with.
    pub key: &'a str,
    /// Starts `exe` as PhoeCord (`launch --channel phoenix`) with the portable root as its folder.
    pub spawn: &'a dyn Fn(&Path, &Path) -> std::io::Result<()>,
    /// Shows a small window with this text until the returned value is dropped.
    pub busy: &'a dyn Fn(&str) -> Box<dyn std::any::Any>,
    /// Shows a message to the user.
    pub notify: &'a dyn Fn(Kind, &str),
    /// Asks an OK / Cancel question; `true` for OK.
    pub confirm: &'a dyn Fn(&str) -> bool,
    /// Runs PhoeCord's Phoenix download (`exe phoenix install`) for the portable root, with a
    /// window that shows how far it is for as long as it runs. `Err` is the whole text to tell
    /// the user (it already says what to do).
    pub install_phoenix: &'a dyn Fn(&Path, &Path) -> std::result::Result<(), String>,
    /// Starts `exe` as PhoeCord's settings window (`app\phoecord-installer.exe`, no arguments)
    /// with the portable root as its folder.
    pub spawn_settings: &'a dyn Fn(&Path, &Path) -> std::io::Result<()>,
}

/// What a start is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// `PhoeCord Portable.exe`: update, get Phoenix, start Discord with PhoeCord.
    Launch,
    /// `PhoeCord Settings.exe` or `--settings`: update, open PhoeCord's settings window only.
    Settings,
}

/// The command-line flag that makes `PhoeCord Portable.exe` behave like `PhoeCord Settings.exe`.
pub const SETTINGS_FLAG: &str = "--settings";

/// What opening the settings window comes to, once the update step is over.
#[derive(Debug, PartialEq, Eq)]
pub enum SettingsTarget {
    /// Start this file.
    Start(PathBuf),
    /// `app\` exists but has no `phoecord-installer.exe` (PhoeCord 1.0.3 or older).
    InstallerMissing,
    /// There is no `app\` at all (the first download failed or was not possible).
    AppMissing,
}

/// Decides what the settings entry starts.
pub fn settings_target(folders: &Folders) -> SettingsTarget {
    if !folders.exe().is_file() {
        SettingsTarget::AppMissing
    } else if folders.installer().is_file() {
        SettingsTarget::Start(folders.installer())
    } else {
        SettingsTarget::InstallerMissing
    }
}

const NO_SETTINGS_YET: &str = "The settings window comes with a newer PhoeCord. This PhoeCord \
     does not have it yet; the launcher will fetch it on the next update. Try again later.";

/// How long a start waits for another one in the same folder (an ordinary start is over by then).
const LOCK_WAIT: Duration = Duration::from_secs(5);

const ALREADY_AT_WORK: &str = "PhoeCord Portable is already starting from this folder. It may \
     still be downloading, or a message of it is open. Wait for it to finish, or answer that \
     message, then start again if needed.";

/// The arguments PhoeCord is started with.
pub const LAUNCH_ARGS: [&str; 3] = ["launch", "--channel", "phoenix"];

/// Checks for a newer release, installs it, starts PhoeCord. Returns the process exit code.
pub fn run(folders: &Folders, deps: &Deps) -> i32 {
    run_mode(Mode::Launch, folders, deps)
}

/// Same first-start and update steps as `run`, then what `mode` asks for. Returns the exit code.
pub fn run_mode(mode: Mode, folders: &Folders, deps: &Deps) -> i32 {
    let log = match folders.ensure() {
        Ok(()) => Log::open(&folders.log()),
        Err(e) => {
            (deps.notify)(Kind::Error, &format!("Cannot use this folder.\n\n{e}"));
            return 1;
        }
    };
    // Two at once would unpack into and move the same folders.
    let Some(_lock) = folders.lock(LOCK_WAIT) else {
        log.line("another start is still at work in this folder; stopped");
        (deps.notify)(Kind::Warning, ALREADY_AT_WORK);
        return 1;
    };
    log.line(&format!(
        "start {} ({mode:?}) in {}",
        env!("CARGO_PKG_VERSION"),
        folders.root().display()
    ));
    for line in folders.tidy() {
        log.line(&line);
    }

    let installed = folders.installed();
    let have_app = folders.exe().is_file();
    log.line(&match &installed {
        Some(v) => format!("installed: {v}"),
        None if have_app => {
            "installed: an app with a file missing or no readable version.txt".to_string()
        }
        None => "installed: nothing".to_string(),
    });

    let mut swapped = false;
    match update(folders, deps, installed.as_ref(), have_app, &log) {
        Ok(Some(v)) => {
            log.line(&format!("updated to {v}"));
            swapped = true;
        }
        Ok(None) => log.line("up to date"),
        Err(e) => {
            log.line(&format!("update failed: {e}"));
            if !have_app {
                (deps.notify)(Kind::Error, &first_start_message(&e));
                return 1;
            }
            // Offline with an installed copy is normal. A refused release or a folder that cannot
            // take the update is not: every start would download it again for nothing.
            let hint = match e {
                Failure::Network(_) => None,
                Failure::Refused(_) => Some(""),
                Failure::Disk(_) => Some(
                    "Check that the disk has free space and the folder can be written to, and \
                     close Discord completely (also in the tray).\n\n",
                ),
            };
            if let Some(hint) = hint {
                (deps.notify)(
                    Kind::Warning,
                    &format!(
                        "The newest PhoeCord release was not installed:\n\n{e}\n\n{hint}\
                         The installed version is started instead."
                    ),
                );
            }
        }
    }

    if mode == Mode::Settings {
        return open_settings(folders, deps, &log);
    }

    if !folders.phoenix_installed() && !first_phoenix(folders, deps, &log) {
        return 1;
    }

    match (deps.spawn)(&folders.exe(), folders.root()) {
        Ok(()) => {
            log.line("started app\\phoecord.exe launch --channel phoenix");
            0
        }
        Err(e) => {
            log.line(&format!("could not start app\\phoecord.exe: {e}"));
            if swapped {
                return fall_back(folders, deps, &log, &e);
            }
            (deps.notify)(
                Kind::Error,
                &format!("Could not start PhoeCord:\n\n{e}\n\nSee data\\launcher.log."),
            );
            1
        }
    }
}

/// Starts the settings window. Never touches Discord or Phoenix.
fn open_settings(folders: &Folders, deps: &Deps, log: &Log) -> i32 {
    match settings_target(folders) {
        SettingsTarget::Start(exe) => match (deps.spawn_settings)(&exe, folders.root()) {
            Ok(()) => {
                log.line("started app\\phoecord-installer.exe");
                0
            }
            Err(e) => {
                log.line(&format!("could not start app\\phoecord-installer.exe: {e}"));
                (deps.notify)(
                    Kind::Error,
                    &format!(
                        "Could not start the PhoeCord settings window:\n\n{e}\n\nSee data\\launcher.log."
                    ),
                );
                1
            }
        },
        SettingsTarget::InstallerMissing => {
            log.line("settings: app\\phoecord-installer.exe is missing (an older PhoeCord)");
            (deps.notify)(Kind::Warning, NO_SETTINGS_YET);
            1
        }
        SettingsTarget::AppMissing => {
            log.line("settings: no app");
            (deps.notify)(
                Kind::Error,
                "PhoeCord is not installed in this folder yet. Check the internet connection and \
                 start again.",
            );
            1
        }
    }
}

/// Discord Phoenix is not in `phoenix\`: asks, then has PhoeCord download it. `false` when nothing
/// can be started (declined, or the download failed). Updates of Phoenix are PhoeCord's own:
/// every `launch` starts them in the background.
fn first_phoenix(folders: &Folders, deps: &Deps, log: &Log) -> bool {
    log.line("phoenix: not installed");
    if !(deps.confirm)(phoenix::CONFIRM) {
        log.line("phoenix: download declined");
        return false;
    }
    log.line("phoenix: downloading through phoecord.exe phoenix install");
    match (deps.install_phoenix)(&folders.exe(), folders.root()) {
        Ok(()) if folders.phoenix_installed() => {
            log.line("phoenix: installed");
            true
        }
        Ok(()) => {
            log.line("phoenix: install finished but no client is in phoenix\\DiscordPhoenix\\app");
            (deps.notify)(
                Kind::Error,
                "Discord Phoenix was downloaded, but no client was found in the phoenix folder.\n\n\
                 Start again; if it repeats, see data\\launcher.log and data\\phoecord\\phoecord.log.",
            );
            false
        }
        Err(why) => {
            log.line(&format!("phoenix: install failed: {why}"));
            (deps.notify)(Kind::Error, &format!("{why}\n\nSee data\\launcher.log."));
            false
        }
    }
}

/// The new copy did not start: the old one comes back and is started.
fn fall_back(folders: &Folders, deps: &Deps, log: &Log, why: &std::io::Error) -> i32 {
    match folders.roll_back() {
        Ok(()) => log.line("rolled back to the previous app"),
        Err(e) => log.line(&format!("rollback failed: {e}")),
    }
    if folders.exe().is_file() && (deps.spawn)(&folders.exe(), folders.root()).is_ok() {
        log.line("started the previous app");
        (deps.notify)(
            Kind::Warning,
            &format!(
                "The new PhoeCord did not start ({why}). The previous version was started instead."
            ),
        );
        return 0;
    }
    (deps.notify)(
        Kind::Error,
        &format!("Could not start PhoeCord:\n\n{why}\n\nSee data\\launcher.log."),
    );
    1
}

fn first_start_message(e: &Failure) -> String {
    match e {
        Failure::Network(_) => format!(
            "PhoeCord could not be downloaded. Check the internet connection and start again.\n\n{e}"
        ),
        Failure::Refused(_) => {
            format!("The PhoeCord download was refused and nothing was installed.\n\n{e}")
        }
        Failure::Disk(_) => format!(
            "PhoeCord could not be saved in this folder. Move it to a folder you can write to.\n\n{e}"
        ),
    }
}

/// Installs the latest release when it is newer than `installed` (or nothing is installed).
/// `Ok(Some(version))` when `app\` was swapped.
fn update(
    folders: &Folders,
    deps: &Deps,
    installed: Option<&Version>,
    have_app: bool,
    log: &Log,
) -> Result<Option<Version>> {
    let sig = deps.fetch.get(
        &format!("{}/{}", release::LATEST, release::SUMS_SIG),
        LOOKUP_LIMIT,
    )?;
    let latest = release::version_of_signature(&sig)?;
    log.line(&format!("latest release: {latest}"));
    if have_app && !release::is_newer(installed, &latest) {
        return Ok(None);
    }

    // Minutes on a slow line, and nothing else is on the screen yet.
    let _window = (deps.busy)(&format!("Downloading PhoeCord {latest}..."));
    let base = format!("{}/{}", release::RELEASES, release::tag(&latest));
    let sums = deps
        .fetch
        .get(&format!("{base}/{}", release::SUMS), LOOKUP_LIMIT)?;
    release::verify_sums(deps.key, &sums, &sig, &latest)?;
    let sums_text = String::from_utf8_lossy(&sums);
    let (name, want) = release::zip_entry(&release::parse_sums(&sums_text), &latest)?;
    log.line("signature ok");

    log.line(&format!("downloading {name}"));
    let zip = deps.fetch.get(&format!("{base}/{name}"), ZIP_LIMIT)?;
    let got = release::sha256_hex(&zip);
    if got != want {
        return Err(Failure::Refused(format!(
            "{name} does not match SHA256SUMS (got {got})"
        )));
    }
    log.line(&format!("downloaded {} bytes, hash ok", zip.len()));

    let new = folders.app_new();
    if new.exists() {
        std::fs::remove_dir_all(&new).map_err(|e| crate::disk("remove app.new", e))?;
    }
    package::unpack(&zip, &new)?;
    std::fs::write(new.join("version.txt"), format!("{latest}\n"))
        .map_err(|e| crate::disk("write version.txt", e))?;
    if let Err(e) = folders.swap_in() {
        let _ = std::fs::remove_dir_all(&new);
        return Err(e);
    }
    Ok(Some(latest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::testzip::release as release_zip;
    use crate::release::testkey::TestKey;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::PathBuf;

    struct FakeFetch {
        files: HashMap<String, Vec<u8>>,
        asked: RefCell<Vec<String>>,
    }

    impl Fetch for FakeFetch {
        fn get(&self, url: &str, _limit: u64) -> Result<Vec<u8>> {
            self.asked.borrow_mut().push(url.to_string());
            self.files
                .get(url)
                .cloned()
                .ok_or_else(|| Failure::Network(format!("{url}: offline")))
        }
    }

    fn put_phoenix(f: &Folders) {
        std::fs::create_dir_all(f.phoenix_app()).unwrap();
        std::fs::write(f.phoenix_app().join("Discord.exe"), "x").unwrap();
    }

    /// A published release `version` signed by `key`.
    fn publish(files: &mut HashMap<String, Vec<u8>>, key: &TestKey, version: &str, exe: &str) {
        let v = Version::parse(version).unwrap();
        let zip = release_zip(exe);
        let name = release::zip_name(&v);
        let sums = format!("{}  {name}\n", release::sha256_hex(&zip)).into_bytes();
        let sig = key.sign(&sums, &release::trusted_comment(&v));
        let base = format!("{}/v{version}", release::RELEASES);
        files.insert(format!("{base}/{name}"), zip);
        files.insert(format!("{base}/{}", release::SUMS), sums);
        files.insert(format!("{base}/{}", release::SUMS_SIG), sig.clone());
        files.insert(format!("{}/{}", release::LATEST, release::SUMS_SIG), sig);
    }

    struct Rig {
        folders: Folders,
        key: TestKey,
        files: HashMap<String, Vec<u8>>,
        spawned: RefCell<Vec<String>>,
        said: RefCell<Vec<(Kind, String)>>,
        fail_spawn_of: RefCell<Option<String>>,
        /// `Some(false)`: the user cancels the question.
        answer: RefCell<bool>,
        /// What the fake download does: `Ok(true)` puts a client in `phoenix\`.
        phoenix_result: RefCell<std::result::Result<bool, String>>,
        installs: RefCell<Vec<String>>,
        settings_spawned: RefCell<Vec<PathBuf>>,
        asked_user: RefCell<Vec<String>>,
        windows: RefCell<Vec<String>>,
    }

    impl Rig {
        fn new(name: &str) -> Rig {
            let d: PathBuf =
                std::env::temp_dir().join(format!("pp-run-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Rig {
                folders: Folders::new(d),
                key: TestKey::new(7),
                files: HashMap::new(),
                spawned: RefCell::new(vec![]),
                said: RefCell::new(vec![]),
                fail_spawn_of: RefCell::new(None),
                answer: RefCell::new(true),
                phoenix_result: RefCell::new(Ok(true)),
                installs: RefCell::new(vec![]),
                settings_spawned: RefCell::new(vec![]),
                asked_user: RefCell::new(vec![]),
                windows: RefCell::new(vec![]),
            }
        }

        /// Phoenix is already in `phoenix\`.
        fn have_phoenix(&self) {
            put_phoenix(&self.folders);
        }

        fn install(&self, version: &str, exe: &str) {
            std::fs::create_dir_all(self.folders.app()).unwrap();
            std::fs::write(self.folders.exe(), exe).unwrap();
            let loader = self.folders.app().join("loader");
            std::fs::create_dir_all(&loader).unwrap();
            std::fs::write(loader.join("version.dll"), "dll").unwrap();
            std::fs::write(self.folders.version_file(), version).unwrap();
            self.have_phoenix();
        }

        fn go(&self) -> (i32, Vec<String>) {
            self.go_mode(Mode::Launch)
        }

        fn go_mode(&self, mode: Mode) -> (i32, Vec<String>) {
            let fetch = FakeFetch {
                files: self.files.clone(),
                asked: RefCell::new(vec![]),
            };
            let key = self.key.public();
            let spawn = |exe: &Path, root: &Path| -> std::io::Result<()> {
                assert_eq!(root, self.folders.root());
                let marker = std::fs::read_to_string(exe).unwrap();
                if self.fail_spawn_of.borrow().as_deref() == Some(marker.as_str()) {
                    return Err(std::io::Error::other("blocked"));
                }
                self.spawned.borrow_mut().push(marker);
                Ok(())
            };
            let notify = |k: Kind, t: &str| self.said.borrow_mut().push((k, t.to_string()));
            let busy = |t: &str| -> Box<dyn std::any::Any> {
                self.windows.borrow_mut().push(t.to_string());
                Box::new(())
            };
            let confirm = |t: &str| {
                self.asked_user.borrow_mut().push(t.to_string());
                *self.answer.borrow()
            };
            let install = |exe: &Path, root: &Path| -> std::result::Result<(), String> {
                assert_eq!(root, self.folders.root());
                self.installs
                    .borrow_mut()
                    .push(std::fs::read_to_string(exe).unwrap());
                match &*self.phoenix_result.borrow() {
                    Ok(put) => {
                        if *put {
                            put_phoenix(&self.folders);
                        }
                        Ok(())
                    }
                    Err(e) => Err(e.clone()),
                }
            };
            let spawn_settings = |exe: &Path, root: &Path| -> std::io::Result<()> {
                assert_eq!(root, self.folders.root());
                self.settings_spawned.borrow_mut().push(exe.to_path_buf());
                Ok(())
            };
            let deps = Deps {
                fetch: &fetch,
                key: &key,
                spawn: &spawn,
                busy: &busy,
                notify: &notify,
                confirm: &confirm,
                install_phoenix: &install,
                spawn_settings: &spawn_settings,
            };
            let code = run_mode(mode, &self.folders, &deps);
            (code, fetch.asked.into_inner())
        }

        fn log(&self) -> String {
            std::fs::read_to_string(self.folders.log()).unwrap_or_default()
        }
    }

    /// An installed app of the newest version, with the settings window beside it.
    fn install_with_settings(r: &Rig) {
        r.install("1.0.3", "mine");
        std::fs::write(r.folders.installer(), "settings").unwrap();
    }

    #[test]
    fn settings_target_tells_installer_missing_and_app_missing_apart() {
        let r = Rig::new("target");
        assert_eq!(settings_target(&r.folders), SettingsTarget::AppMissing);
        r.install("1.0.3", "mine");
        assert_eq!(
            settings_target(&r.folders),
            SettingsTarget::InstallerMissing
        );
        std::fs::write(r.folders.installer(), "settings").unwrap();
        assert_eq!(
            settings_target(&r.folders),
            SettingsTarget::Start(r.folders.installer())
        );
    }

    #[test]
    fn settings_starts_the_installer_and_nothing_of_discord() {
        let mut r = Rig::new("settings-ok");
        publish(&mut r.files, &r.key, "1.0.3", "exe-1.0.3");
        install_with_settings(&r);
        // No Phoenix in the folder: settings must not ask about it or download it.
        std::fs::remove_dir_all(r.folders.phoenix()).unwrap();
        let (code, _) = r.go_mode(Mode::Settings);
        assert_eq!(code, 0, "{:?}", r.said.borrow());
        assert_eq!(*r.settings_spawned.borrow(), [r.folders.installer()]);
        assert!(r.spawned.borrow().is_empty());
        assert!(r.installs.borrow().is_empty());
        assert!(r.asked_user.borrow().is_empty());
        assert!(r.said.borrow().is_empty());
    }

    #[test]
    fn settings_with_an_old_app_says_a_newer_phoecord_brings_it() {
        let r = Rig::new("settings-old");
        r.install("1.0.3", "mine");
        let (code, _) = r.go_mode(Mode::Settings);
        assert_eq!(code, 1);
        assert!(r.settings_spawned.borrow().is_empty());
        assert!(r.spawned.borrow().is_empty());
        let said = r.said.borrow();
        assert_eq!(said.len(), 1);
        assert!(said[0].1.contains("newer PhoeCord"));
        assert!(said[0].1.contains("next update"));
    }

    #[test]
    fn settings_on_a_first_start_unpacks_the_app_first_then_reports_a_missing_installer() {
        let mut r = Rig::new("settings-first");
        publish(&mut r.files, &r.key, "1.0.3", "exe-1.0.3");
        let (code, asked) = r.go_mode(Mode::Settings);
        // The packaged test release (an old one) has no installer, but the download happened.
        assert!(asked.iter().any(|u| u.ends_with(".zip")), "{asked:?}");
        assert_eq!(r.folders.installed().unwrap().to_string(), "1.0.3");
        assert_eq!(code, 1);
        assert!(r.spawned.borrow().is_empty());
        assert!(r.installs.borrow().is_empty());
        assert!(r.asked_user.borrow().is_empty());
        assert!(r.said.borrow()[0].1.contains("newer PhoeCord"));
    }

    #[test]
    fn settings_with_no_app_and_no_network_says_so() {
        let r = Rig::new("settings-offline");
        let (code, _) = r.go_mode(Mode::Settings);
        assert_eq!(code, 1);
        assert!(r.settings_spawned.borrow().is_empty());
        assert_eq!(r.said.borrow().len(), 1);
        assert_eq!(r.said.borrow()[0].0, Kind::Error);
    }

    #[test]
    fn first_start_installs_and_launches() {
        let mut r = Rig::new("first");
        publish(&mut r.files, &r.key, "1.0.3", "exe-1.0.3");
        let (code, _) = r.go();
        assert_eq!(code, 0, "{:?}", r.said.borrow());
        assert!(r.folders.marker().is_file());
        assert!(r.folders.data().is_dir());
        assert_eq!(r.folders.installed().unwrap().to_string(), "1.0.3");
        assert!(r.folders.app().join("loader").join("version.dll").is_file());
        assert_eq!(*r.spawned.borrow(), ["exe-1.0.3"]);
        assert!(r.said.borrow().is_empty());
        assert!(r.log().contains("signature ok"));
        assert!(!r.folders.app_new().exists());
        // Phoenix is downloaded by the PhoeCord that was just installed, after the question.
        assert_eq!(r.asked_user.borrow().len(), 1);
        assert!(r.asked_user.borrow()[0].contains("TERMS.md"));
        assert_eq!(*r.installs.borrow(), ["exe-1.0.3"]);
        assert!(r.folders.phoenix_installed());
        assert!(r.log().contains("phoenix: installed"));
    }

    #[test]
    fn phoenix_in_its_folder_is_not_downloaded_or_asked_about_again() {
        let mut r = Rig::new("have-phoenix");
        publish(&mut r.files, &r.key, "1.0.3", "exe-1.0.3");
        r.install("1.0.3", "mine");
        let (code, _) = r.go();
        assert_eq!(code, 0);
        assert!(r.asked_user.borrow().is_empty());
        assert!(r.installs.borrow().is_empty());
        assert_eq!(*r.spawned.borrow(), ["mine"]);
    }

    #[test]
    fn a_missing_phoenix_next_to_an_installed_app_is_downloaded_before_the_start() {
        let r = Rig::new("no-phoenix");
        r.install("1.0.3", "mine");
        std::fs::remove_dir_all(r.folders.phoenix()).unwrap();
        let (code, _) = r.go();
        assert_eq!(code, 0, "offline is fine, the app is installed");
        assert_eq!(*r.installs.borrow(), ["mine"]);
        assert_eq!(*r.spawned.borrow(), ["mine"]);
        assert!(r.said.borrow().is_empty());
    }

    #[test]
    fn declining_the_phoenix_download_starts_nothing() {
        let r = Rig::new("decline");
        r.install("1.0.3", "mine");
        std::fs::remove_dir_all(r.folders.phoenix()).unwrap();
        *r.answer.borrow_mut() = false;
        let (code, _) = r.go();
        assert_eq!(code, 1);
        assert!(r.installs.borrow().is_empty());
        assert!(r.spawned.borrow().is_empty());
        assert!(r.log().contains("declined"));
    }

    #[test]
    fn a_failed_phoenix_download_is_a_message_box_and_starts_nothing() {
        let r = Rig::new("phoenix-fail");
        r.install("1.0.3", "mine");
        std::fs::remove_dir_all(r.folders.phoenix()).unwrap();
        *r.phoenix_result.borrow_mut() = Err("exit code: 1: no connection".into());
        let (code, _) = r.go();
        assert_eq!(code, 1);
        assert!(r.spawned.borrow().is_empty());
        let said = r.said.borrow();
        assert_eq!(said.len(), 1);
        assert_eq!(said[0].0, Kind::Error);
        assert!(said[0].1.contains("no connection"));
        assert!(said[0].1.contains("launcher.log"));
        assert!(r.log().contains("phoenix: install failed"));
    }

    #[test]
    fn a_download_that_leaves_no_client_is_an_error_too() {
        let r = Rig::new("phoenix-empty");
        r.install("1.0.3", "mine");
        std::fs::remove_dir_all(r.folders.phoenix()).unwrap();
        *r.phoenix_result.borrow_mut() = Ok(false);
        let (code, _) = r.go();
        assert_eq!(code, 1);
        assert!(r.spawned.borrow().is_empty());
        assert_eq!(r.said.borrow()[0].0, Kind::Error);
    }

    #[test]
    fn the_app_is_updated_before_it_downloads_phoenix() {
        // A new PhoeCord may know better how to install Phoenix: the swap comes first.
        let mut r = Rig::new("order");
        publish(&mut r.files, &r.key, "1.0.4", "exe-1.0.4");
        r.install("1.0.3", "exe-1.0.3");
        std::fs::remove_dir_all(r.folders.phoenix()).unwrap();
        let (code, _) = r.go();
        assert_eq!(code, 0);
        assert_eq!(*r.installs.borrow(), ["exe-1.0.4"]);
    }

    #[cfg(windows)]
    #[test]
    fn a_second_start_leaves_the_folder_to_the_first() {
        let mut r = Rig::new("twice");
        publish(&mut r.files, &r.key, "1.0.4", "exe-1.0.4");
        r.install("1.0.3", "exe-1.0.3");
        // The first start is unpacking the update.
        r.folders.ensure().unwrap();
        let first = r.folders.lock(Duration::ZERO).unwrap();
        std::fs::create_dir_all(r.folders.app_new()).unwrap();
        let (code, asked) = r.go();
        assert_eq!(code, 1);
        assert!(asked.is_empty() && r.spawned.borrow().is_empty());
        assert!(r.folders.app_new().exists(), "the first one's work stays");
        assert!(r.said.borrow()[0].1.contains("already starting"));
        // A first start that ends soon is waited for.
        let ends = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            drop(first);
        });
        let (code, _) = r.go();
        ends.join().unwrap();
        assert_eq!(code, 0);
        assert_eq!(*r.spawned.borrow(), ["exe-1.0.4"]);
    }

    #[test]
    fn a_current_install_downloads_only_the_signature() {
        let mut r = Rig::new("current");
        publish(&mut r.files, &r.key, "1.0.3", "exe-1.0.3");
        r.install("1.0.3", "mine");
        let (code, asked) = r.go();
        assert_eq!(code, 0);
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert_eq!(*r.spawned.borrow(), ["mine"]);
    }

    #[test]
    fn a_newer_release_is_swapped_in_and_the_old_one_kept_until_the_next_start() {
        let mut r = Rig::new("newer");
        publish(&mut r.files, &r.key, "1.0.4", "exe-1.0.4");
        r.install("1.0.3", "exe-1.0.3");
        let (code, _) = r.go();
        assert_eq!(code, 0);
        assert_eq!(*r.spawned.borrow(), ["exe-1.0.4"]);
        assert_eq!(r.folders.installed().unwrap().to_string(), "1.0.4");
        assert_eq!(
            std::fs::read_to_string(r.folders.app_old().join("phoecord.exe")).unwrap(),
            "exe-1.0.3"
        );
        // The next start has nothing newer and drops app.old.
        let (code, _) = r.go();
        assert_eq!(code, 0);
        assert!(!r.folders.app_old().exists());
        assert_eq!(*r.spawned.borrow(), ["exe-1.0.4", "exe-1.0.4"]);
    }

    #[test]
    fn a_download_shows_a_window_and_a_plain_start_does_not() {
        let mut r = Rig::new("window");
        publish(&mut r.files, &r.key, "1.0.4", "exe-1.0.4");
        r.install("1.0.3", "exe-1.0.3");
        r.go();
        assert_eq!(*r.windows.borrow(), ["Downloading PhoeCord 1.0.4..."]);
        r.go();
        assert_eq!(r.windows.borrow().len(), 1, "nothing to download");
    }

    #[test]
    fn an_update_that_cannot_be_saved_is_said_and_the_installed_one_starts() {
        let mut r = Rig::new("nodisk");
        publish(&mut r.files, &r.key, "1.0.4", "exe-1.0.4");
        r.install("1.0.3", "exe-1.0.3");
        // Nothing can be made at this name.
        std::fs::write(r.folders.app_new(), "").unwrap();
        let (code, _) = r.go();
        assert_eq!(code, 0);
        assert_eq!(*r.spawned.borrow(), ["exe-1.0.3"]);
        let said = r.said.borrow();
        assert_eq!(said.len(), 1);
        assert_eq!(said[0].0, Kind::Warning);
        assert!(said[0].1.contains("free space"), "{}", said[0].1);
    }

    #[test]
    fn an_app_whose_loader_is_gone_is_downloaded_again() {
        let mut r = Rig::new("noloader");
        publish(&mut r.files, &r.key, "1.0.3", "exe-1.0.3");
        r.install("1.0.3", "exe-1.0.3");
        let dll = r.folders.app().join("loader").join("version.dll");
        std::fs::remove_file(&dll).unwrap();
        let (code, _) = r.go();
        assert_eq!(code, 0);
        assert!(dll.is_file());
    }

    #[test]
    fn offline_with_an_app_just_launches_it() {
        let r = Rig::new("offline");
        r.install("1.0.3", "mine");
        let (code, _) = r.go();
        assert_eq!(code, 0);
        assert_eq!(*r.spawned.borrow(), ["mine"]);
        assert!(
            r.said.borrow().is_empty(),
            "no window for a missing network"
        );
        assert!(r.log().contains("update failed"));
    }

    #[test]
    fn offline_on_the_first_start_says_so_and_launches_nothing() {
        let r = Rig::new("offline1");
        let (code, _) = r.go();
        assert_eq!(code, 1);
        assert!(r.spawned.borrow().is_empty());
        let said = r.said.borrow();
        assert_eq!(said.len(), 1);
        assert_eq!(said[0].0, Kind::Error);
        assert!(said[0].1.contains("internet connection"));
        assert!(!r.folders.app().exists());
    }

    #[test]
    fn a_bad_signature_installs_nothing() {
        let mut r = Rig::new("badsig");
        // Published, but signed by a key that is not the launcher's.
        let other = TestKey::new(9);
        publish(&mut r.files, &other, "1.0.4", "evil");
        r.install("1.0.3", "mine");
        let (code, _) = r.go();
        assert_eq!(code, 0);
        assert_eq!(
            *r.spawned.borrow(),
            ["mine"],
            "the installed one is started"
        );
        assert_eq!(r.folders.installed().unwrap().to_string(), "1.0.3");
        assert!(!r.folders.app_new().exists() && !r.folders.app_old().exists());
        let said = r.said.borrow();
        assert_eq!(said.len(), 1);
        assert_eq!(said[0].0, Kind::Warning);
    }

    #[test]
    fn a_bad_signature_on_the_first_start_is_an_error() {
        let mut r = Rig::new("badsig1");
        publish(&mut r.files, &TestKey::new(9), "1.0.4", "evil");
        let (code, _) = r.go();
        assert_eq!(code, 1);
        assert!(r.spawned.borrow().is_empty());
        assert!(!r.folders.app().exists());
        assert_eq!(r.said.borrow()[0].0, Kind::Error);
    }

    #[test]
    fn a_zip_that_does_not_match_the_list_is_not_unpacked() {
        let mut r = Rig::new("hash");
        publish(&mut r.files, &r.key, "1.0.4", "exe-1.0.4");
        let url = format!(
            "{}/v1.0.4/phoecord-v1.0.4-windows-x86_64.zip",
            release::RELEASES
        );
        r.files.insert(url, release_zip("swapped-in-transit"));
        r.install("1.0.3", "mine");
        let (code, _) = r.go();
        assert_eq!(code, 0);
        assert_eq!(*r.spawned.borrow(), ["mine"]);
        assert!(r.log().contains("does not match SHA256SUMS"));
        assert!(!r.folders.app_new().exists());
    }

    #[test]
    fn a_new_app_that_does_not_start_is_rolled_back() {
        let mut r = Rig::new("rollback");
        publish(&mut r.files, &r.key, "1.0.4", "exe-1.0.4");
        r.install("1.0.3", "exe-1.0.3");
        *r.fail_spawn_of.borrow_mut() = Some("exe-1.0.4".into());
        let (code, _) = r.go();
        assert_eq!(code, 0);
        assert_eq!(*r.spawned.borrow(), ["exe-1.0.3"]);
        assert_eq!(r.folders.installed().unwrap().to_string(), "1.0.3");
        assert!(!r.folders.app_old().exists());
        assert_eq!(r.said.borrow()[0].0, Kind::Warning);
    }

    #[test]
    fn a_first_install_that_does_not_start_is_removed_for_the_next_try() {
        let mut r = Rig::new("rollback1");
        publish(&mut r.files, &r.key, "1.0.4", "exe-1.0.4");
        *r.fail_spawn_of.borrow_mut() = Some("exe-1.0.4".into());
        let (code, _) = r.go();
        assert_eq!(code, 1);
        assert!(!r.folders.app().exists());
        assert_eq!(r.said.borrow()[0].0, Kind::Error);
    }

    #[test]
    fn an_installed_version_newer_than_the_release_is_left_alone() {
        let mut r = Rig::new("downgrade");
        publish(&mut r.files, &r.key, "1.0.3", "exe-1.0.3");
        r.install("1.1.0", "dev");
        let (code, asked) = r.go();
        assert_eq!(code, 0);
        assert_eq!(asked.len(), 1);
        assert_eq!(*r.spawned.borrow(), ["dev"]);
    }
}
