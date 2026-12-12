//! Unpacking the release zip into a folder, with its layout checked.
//!
//! The zip has no top folder: `phoecord.exe`, `loader/version.dll` and the licence files.

use crate::{Failure, Result, disk};
use std::io::{Cursor, Read as _};
use std::path::{Path, PathBuf};

/// Files that must be in the zip (relative, `/`-separated).
pub const REQUIRED: [&str; 2] = ["phoecord.exe", "loader/version.dll"];
/// Everything unpacked together may not be bigger than this (a zip bomb stops here).
const MAX_UNPACKED: u64 = 1024 * 1024 * 1024;

/// Unpacks `bytes` into `dest` (created; it must not hold anything yet). Every name is checked
/// to stay inside `dest`. When the layout is wrong the half-unpacked folder is removed.
pub fn unpack(bytes: &[u8], dest: &Path) -> Result<()> {
    let result = unpack_inner(bytes, dest);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(dest);
    }
    result
}

fn unpack_inner(bytes: &[u8], dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| Failure::Refused(format!("not a zip: {e}")))?;
    std::fs::create_dir_all(dest).map_err(|e| disk("create the unpack folder", e))?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| Failure::Refused(format!("bad zip entry: {e}")))?;
        let rel: PathBuf = entry.enclosed_name().ok_or_else(|| {
            let raw = String::from_utf8_lossy(entry.name_raw()).into_owned();
            Failure::Refused(format!("unsafe path in the zip: {raw}"))
        })?;
        let out = dest.join(&rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| disk("create a folder", e))?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| disk("create a folder", e))?;
        }
        let mut file = std::fs::File::create(&out).map_err(|e| disk("create a file", e))?;
        // Count what is really written, not what the entry says.
        let mut limited = (&mut entry).take(MAX_UNPACKED.saturating_sub(total) + 1);
        let n = std::io::copy(&mut limited, &mut file).map_err(|e| disk("unpack a file", e))?;
        total += n;
        if total > MAX_UNPACKED {
            return Err(Failure::Refused("the zip unpacks to too much data".into()));
        }
    }
    check_layout(dest)
}

/// The unpacked folder holds the files PhoeCord needs.
pub fn check_layout(dir: &Path) -> Result<()> {
    for rel in REQUIRED {
        if !dir.join(rel).is_file() {
            return Err(Failure::Refused(format!("the zip has no {rel}")));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod testzip {
    use std::io::Write as _;

    /// A zip with the given `(name, content)` files.
    pub fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in files {
            w.start_file(*name, opts).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    /// The layout a release has.
    pub fn release(marker: &str) -> Vec<u8> {
        zip(&[
            ("phoecord.exe", marker.as_bytes()),
            ("loader/version.dll", b"dll"),
            ("LICENSE", b"gpl"),
            ("LICENSES/x.txt", b"x"),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::testzip::*;
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pp-pkg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_release_zip_unpacks_without_a_top_folder() {
        let dest = tmp("ok");
        unpack(&release("exe-1"), &dest).unwrap();
        assert_eq!(std::fs::read(dest.join("phoecord.exe")).unwrap(), b"exe-1");
        assert!(dest.join("loader").join("version.dll").is_file());
        assert!(dest.join("LICENSES").join("x.txt").is_file());
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn a_missing_file_refuses_and_leaves_nothing() {
        let dest = tmp("nodll");
        let bytes = zip(&[("phoecord.exe", b"x")]);
        let err = unpack(&bytes, &dest).unwrap_err();
        assert!(err.to_string().contains("loader/version.dll"), "{err}");
        assert!(!dest.exists());
        // A top folder is the wrong layout too.
        let wrapped = zip(&[
            ("phoecord/phoecord.exe", b"x"),
            ("phoecord/loader/version.dll", b"d"),
        ]);
        assert!(unpack(&wrapped, &dest).is_err());
        assert!(!dest.exists());
    }

    #[test]
    fn paths_outside_the_folder_are_refused() {
        let dest = tmp("slip");
        let bytes = zip(&[
            ("phoecord.exe", b"x"),
            ("loader/version.dll", b"d"),
            ("../evil.txt", b"no"),
        ]);
        assert!(matches!(unpack(&bytes, &dest), Err(Failure::Refused(_))));
        assert!(!dest.parent().unwrap().join("evil.txt").exists());
        assert!(!dest.exists());
    }

    #[test]
    fn something_that_is_not_a_zip_is_refused() {
        let dest = tmp("junk");
        assert!(matches!(
            unpack(b"<html>rate limited</html>", &dest),
            Err(Failure::Refused(_))
        ));
        assert!(!dest.exists());
    }
}
