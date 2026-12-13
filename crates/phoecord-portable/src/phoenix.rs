//! Discord Phoenix: the launcher does not download it. PhoeCord's own downloader does
//! (`phoecord phoenix install`, which in portable mode puts it into `phoenix\DiscordPhoenix\app`
//! and checks it against Discord's SHA-256 manifest); updates are PhoeCord's too (each
//! `launch` starts `phoecord phoenix-update` in the background). The launcher only starts that
//! command on the first start and shows how far it is.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};

/// The arguments of the install: `--lang en` keeps the progress lines in one language, so
/// [`percent`] can read them whatever the PC's language is. The terms were accepted in the
/// launcher's own question.
pub const INSTALL_ARGS: [&str; 5] = ["--lang", "en", "phoenix", "install", "--accept-terms"];

/// The question before the first download.
pub const CONFIRM: &str = "Discord Phoenix is not in this folder yet.\n\n\
PhoeCord will download it from Discord into the phoenix folder next to this program (a few \
hundred MB, checked against Discord's own checksum) and then start it. Nothing is installed on \
this PC outside this folder.\n\n\
Client mods break Discord's Terms of Service and can get an account banned. By pressing OK you \
accept PhoeCord's terms of use: https://github.com/Nanda070/phoecord/blob/main/TERMS.md";

/// The percent in a progress line (`Discord Phoenix: downloading the newest stable build (30%)`).
pub fn percent(line: &str) -> Option<u8> {
    let end = line.find('%')?;
    let digits: String = line[..end]
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse::<u8>().ok().filter(|p| *p <= 100)
}

/// The text of the progress window for one output line of the install.
pub fn status(line: &str) -> Option<String> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    Some(match percent(line) {
        Some(p) => format!("Downloading Discord Phoenix: {p}%"),
        None => format!("Discord Phoenix: {line}"),
    })
}

/// What a failed install says: the last few lines it wrote, without blank ones.
pub fn tail(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines[lines.len().saturating_sub(4)..].join("\n")
}

/// Runs `exe phoenix install` for the portable folder `root`, with no window. `progress` gets
/// every line it prints. `Err` carries what to tell the user.
pub fn install(exe: &Path, root: &Path, progress: &dyn Fn(&str)) -> Result<(), String> {
    let mut cmd = Command::new(exe);
    cmd.args(INSTALL_ARGS)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("could not start {}: {e}", exe.display()))?;
    // stderr is read on its own thread so a full pipe cannot stop the install.
    let mut err = child.stderr.take();
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(e) = err.as_mut() {
            let _ = e.read_to_string(&mut text);
        }
        text
    });
    let mut out = String::new();
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            progress(&line);
            out.push_str(&line);
            out.push('\n');
        }
    }
    let status = child.wait().map_err(|e| format!("install: {e}"))?;
    let errors = errors.join().unwrap_or_default();
    if status.success() {
        return Ok(());
    }
    let why = if errors.trim().is_empty() {
        out
    } else {
        errors
    };
    Err(format!("{status}: {}", tail(&why)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_percent_is_read_from_phoecords_progress_line() {
        assert_eq!(
            percent("Discord Phoenix: downloading the newest stable build (30%)"),
            Some(30)
        );
        assert_eq!(percent("downloading (100%)"), Some(100));
        assert_eq!(percent("downloading (0%)"), Some(0));
        assert_eq!(percent("Discord Phoenix 1.2 is installed in C:\\x"), None);
        assert_eq!(percent("(300%)"), None);
        assert_eq!(percent("%"), None);
    }

    #[test]
    fn status_lines() {
        assert_eq!(
            status("x (40%)").as_deref(),
            Some("Downloading Discord Phoenix: 40%")
        );
        assert_eq!(status("  "), None);
        assert_eq!(
            status("unpacking").as_deref(),
            Some("Discord Phoenix: unpacking")
        );
    }

    #[test]
    fn a_failure_shows_its_last_lines() {
        let text = "a\n\nb\nc\nd\ne\nf\n";
        assert_eq!(tail(text), "c\nd\ne\nf");
        assert_eq!(tail(""), "");
    }

    #[test]
    fn the_install_runs_in_portable_mode_with_the_terms_flag_and_english_output() {
        assert_eq!(
            INSTALL_ARGS,
            ["--lang", "en", "phoenix", "install", "--accept-terms"]
        );
    }

    #[test]
    fn a_program_that_cannot_start_is_an_error_not_a_panic() {
        let e = install(Path::new("Z:\\no\\such.exe"), Path::new("."), &|_| {}).unwrap_err();
        assert!(e.contains("could not start"), "{e}");
    }
}
