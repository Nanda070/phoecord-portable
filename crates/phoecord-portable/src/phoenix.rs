//! Discord Phoenix: the launcher does not download it. PhoeCord's own downloader does
//! (`phoecord phoenix install`, which in portable mode puts it into `phoenix\DiscordPhoenix\app`
//! and checks it against Discord's SHA-256 manifest); updates are PhoeCord's too (each
//! `launch` starts `phoecord phoenix-update` in the background). The launcher only starts that
//! command on the first start and shows how far it is.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};

/// The arguments of the install: `--lang en` keeps the human progress lines in one language, so
/// [`percent`] can read them whatever the PC's language is (the fallback for a PhoeCord that has
/// no `--progress`). The terms were accepted in the launcher's own question.
pub const INSTALL_ARGS: [&str; 5] = ["--lang", "en", "phoenix", "install", "--accept-terms"];

/// [`INSTALL_ARGS`] and PhoeCord's machine-readable lines (`progress: <stage> <percent>`) and exit
/// codes (PhoeCord Portable M6). An older PhoeCord rejects the flag: see [`install`].
pub const INSTALL_ARGS_PROGRESS: [&str; 6] = [
    "--lang",
    "en",
    "phoenix",
    "install",
    "--accept-terms",
    "--progress",
];

/// PhoeCord's exit codes of `phoenix install` (M6).
pub const EXIT_NETWORK: i32 = 10;
pub const EXIT_BAD_PACKAGE: i32 = 11;
pub const EXIT_DISK: i32 = 12;

/// The question before the first download.
pub const CONFIRM: &str = "Discord Phoenix is not in this folder yet.\n\n\
PhoeCord will download it from Discord into the phoenix folder next to this program (a few \
hundred MB, checked against Discord's own checksum) and then start it. Nothing is installed on \
this PC outside this folder.\n\n\
Client mods break Discord's Terms of Service and can get an account banned. By pressing OK you \
accept PhoeCord's terms of use: https://github.com/Nanda070/phoecord/blob/main/docs/TERMS.md";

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

/// A machine line of `phoenix install --progress`: `progress: <stage> <percent>`.
pub fn machine_line(line: &str) -> Option<(&str, u8)> {
    let rest = line.trim().strip_prefix("progress:")?;
    let mut parts = rest.split_whitespace();
    let stage = parts.next()?;
    let percent = parts.next()?.parse::<u8>().ok().filter(|p| *p <= 100)?;
    parts.next().is_none().then_some((stage, percent))
}

/// The text of the progress window for one output line of the install.
pub fn status(line: &str) -> Option<String> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    if let Some((stage, p)) = machine_line(line) {
        return Some(match stage {
            "download" => format!("Downloading Discord Phoenix: {p}%"),
            "verify" => "Checking the download...".to_string(),
            "unpack" => "Unpacking Discord Phoenix...".to_string(),
            "done" => "Discord Phoenix is ready".to_string(),
            // A stage a newer PhoeCord adds: shown as it is named.
            other => format!("Discord Phoenix: {other} {p}%"),
        });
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

/// What one run of the install left.
struct Run {
    /// The exit code (`None`: killed by a signal).
    code: Option<i32>,
    success: bool,
    status: String,
    out: String,
    err: String,
    /// A `progress:` line was seen: the PhoeCord understands `--progress`.
    machine: bool,
}

/// Starts `exe` with `args`, no window, and hands every stdout line to `progress`.
fn run_once(
    exe: &Path,
    root: &Path,
    args: &[&str],
    progress: &dyn Fn(&str),
) -> Result<Run, String> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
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
    let mut machine = false;
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            machine |= machine_line(&line).is_some();
            progress(&line);
            out.push_str(&line);
            out.push('\n');
        }
    }
    let status = child.wait().map_err(|e| format!("install: {e}"))?;
    Ok(Run {
        code: status.code(),
        success: status.success(),
        status: status.to_string(),
        out,
        err: errors.join().unwrap_or_default(),
        machine,
    })
}

/// A PhoeCord older than M6 refuses `--progress` before it does anything: it failed, printed no
/// `progress:` line, and its error names the flag.
fn flag_rejected(run: &Run) -> bool {
    !run.success && !run.machine && run.err.contains("--progress")
}

/// What to tell the user about a failed install. `Some` for PhoeCord's own exit codes, `None` for
/// anything else (an older PhoeCord, which only ever exits with 1).
pub fn failure_text(code: Option<i32>) -> Option<&'static str> {
    match code? {
        EXIT_NETWORK => Some(
            "Discord Phoenix could not be downloaded: the connection to Discord failed. Check the \
             internet connection and start again; the download continues where it stopped.",
        ),
        EXIT_BAD_PACKAGE => Some(
            "The Discord Phoenix download is damaged (its checksum does not match Discord's). It \
             was thrown away; start again to download it anew.",
        ),
        EXIT_DISK => Some(
            "Discord Phoenix could not be saved: the disk is full or this folder is not writable. \
             Free some space or move the folder to a writable place, then start again.",
        ),
        _ => None,
    }
}

/// Runs `exe phoenix install` for the portable folder `root`, with no window. `progress` gets
/// every line it prints. `Err` is the whole text to tell the user. It asks for `--progress`; a
/// PhoeCord that rejects the flag is run again without it (and its human percent line is read).
pub fn install(exe: &Path, root: &Path, progress: &dyn Fn(&str)) -> Result<(), String> {
    let mut run = run_once(exe, root, &INSTALL_ARGS_PROGRESS, progress)?;
    if flag_rejected(&run) {
        run = run_once(exe, root, &INSTALL_ARGS, progress)?;
    }
    if run.success {
        return Ok(());
    }
    if let Some(text) = failure_text(run.code) {
        return Err(text.to_string());
    }
    let why = if run.err.trim().is_empty() {
        run.out
    } else {
        run.err
    };
    Err(format!(
        "Discord Phoenix could not be downloaded. Check the internet connection and start again; \
         the download continues where it stopped.\n\n{}: {}",
        run.status,
        tail(&why)
    ))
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
    fn the_progress_install_adds_one_flag() {
        assert_eq!(INSTALL_ARGS_PROGRESS[..5], INSTALL_ARGS);
        assert_eq!(INSTALL_ARGS_PROGRESS[5], "--progress");
    }

    #[test]
    fn machine_lines_are_read() {
        assert_eq!(
            machine_line("progress: download 42"),
            Some(("download", 42))
        );
        assert_eq!(machine_line("  progress: unpack 0\r"), Some(("unpack", 0)));
        assert_eq!(machine_line("progress: done 100"), Some(("done", 100)));
        assert_eq!(machine_line("progress: download 101"), None);
        assert_eq!(machine_line("progress: download"), None);
        assert_eq!(machine_line("progress: download 5 6"), None);
        assert_eq!(machine_line("Discord Phoenix: downloading (30%)"), None);
    }

    #[test]
    fn machine_lines_make_status_text() {
        assert_eq!(
            status("progress: download 7").as_deref(),
            Some("Downloading Discord Phoenix: 7%")
        );
        assert_eq!(
            status("progress: verify 100").as_deref(),
            Some("Checking the download...")
        );
        assert_eq!(
            status("progress: unpack 0").as_deref(),
            Some("Unpacking Discord Phoenix...")
        );
        assert_eq!(
            status("progress: done 100").as_deref(),
            Some("Discord Phoenix is ready")
        );
        assert_eq!(
            status("progress: later 3").as_deref(),
            Some("Discord Phoenix: later 3%")
        );
    }

    fn run(success: bool, machine: bool, err: &str) -> Run {
        Run {
            code: Some(if success { 0 } else { 2 }),
            success,
            status: String::new(),
            out: String::new(),
            err: err.into(),
            machine,
        }
    }

    #[test]
    fn an_old_phoecord_that_rejects_the_flag_is_run_again_without_it() {
        let clap = "error: unexpected argument '--progress' found";
        assert!(flag_rejected(&run(false, false, clap)));
        // A failure of the install itself, or one after progress lines, is not a rejection.
        assert!(!flag_rejected(&run(
            false,
            false,
            "error: network: timed out"
        )));
        assert!(!flag_rejected(&run(false, true, clap)));
        assert!(!flag_rejected(&run(true, false, clap)));
    }

    #[test]
    fn exit_codes_have_their_own_texts() {
        let net = failure_text(Some(EXIT_NETWORK)).unwrap();
        let bad = failure_text(Some(EXIT_BAD_PACKAGE)).unwrap();
        let disk = failure_text(Some(EXIT_DISK)).unwrap();
        assert!(net.contains("connection"));
        assert!(bad.contains("damaged"));
        assert!(disk.contains("disk is full") && disk.contains("writable"));
        assert!(net != bad && bad != disk && net != disk);
        assert_eq!(failure_text(Some(1)), None);
        assert_eq!(failure_text(Some(2)), None);
        assert_eq!(failure_text(None), None);
    }

    #[test]
    fn a_program_that_cannot_start_is_an_error_not_a_panic() {
        let e = install(Path::new("Z:\\no\\such.exe"), Path::new("."), &|_| {}).unwrap_err();
        assert!(e.contains("could not start"), "{e}");
    }
}
