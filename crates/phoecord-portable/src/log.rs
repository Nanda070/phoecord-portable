//! `data\launcher.log`: a few lines per start.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Above this size the log is moved to `launcher.log.old` (and a new one started).
const MAX_BYTES: u64 = 256 * 1024;

pub struct Log {
    path: Option<PathBuf>,
}

impl Log {
    /// Logs to `file`; its folder is created. A log that cannot be written is silently dropped.
    pub fn open(file: &Path) -> Log {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if std::fs::metadata(file).is_ok_and(|m| m.len() > MAX_BYTES) {
            let _ = std::fs::rename(file, file.with_extension("log.old"));
        }
        Log {
            path: Some(file.to_path_buf()),
        }
    }

    /// A log that writes nothing.
    pub fn none() -> Log {
        Log { path: None }
    }

    pub fn line(&self, msg: &str) {
        let Some(path) = &self.path else { return };
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{} {msg}", utc(secs));
        }
    }
}

/// `YYYY-MM-DD HH:MM:SS` (UTC) from Unix seconds.
pub fn utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_dates() {
        assert_eq!(utc(0), "1970-01-01 00:00:00");
        assert_eq!(utc(951_782_400), "2000-02-29 00:00:00");
        assert_eq!(utc(1_797_120_000 + 3_661), "2026-12-13 01:01:01");
    }

    #[test]
    fn lines_are_appended_and_a_big_log_is_rotated() {
        let dir = std::env::temp_dir().join(format!("pp-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("data").join("launcher.log");
        let log = Log::open(&file);
        log.line("one");
        log.line("two");
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.lines().next().unwrap().ends_with(" one"));
        std::fs::write(&file, vec![b'x'; (MAX_BYTES + 1) as usize]).unwrap();
        let log = Log::open(&file);
        log.line("fresh");
        assert_eq!(std::fs::read_to_string(&file).unwrap().lines().count(), 1);
        assert!(dir.join("data").join("launcher.log.old").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
