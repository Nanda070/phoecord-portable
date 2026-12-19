//! PhoeCord Portable: the launcher.
//!
//! It keeps PhoeCord in `app\` next to itself, updates it from the signed GitHub release and runs
//! `app\phoecord.exe launch --channel phoenix`. PhoeCord's portable mode (`portable.txt`) puts
//! everything else into `data\` and `phoenix\`.

pub mod entry;
pub mod fetch;
pub mod log;
pub mod package;
pub mod phoenix;
pub mod release;
pub mod run;
pub mod stall;
pub mod swap;
pub mod ui;

use std::fmt;

/// Why a step failed. The kind decides what the user is told: a missing network with an
/// installed copy is not worth a window, a refused release is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The network did not answer (offline, timeout, HTTP error).
    Network(String),
    /// Something came back but is not acceptable: bad signature, wrong release, bad hash, bad zip.
    Refused(String),
    /// A file or folder could not be written, moved or removed.
    Disk(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Network(s) => write!(f, "network: {s}"),
            Failure::Refused(s) => write!(f, "refused: {s}"),
            Failure::Disk(s) => write!(f, "disk: {s}"),
        }
    }
}

impl std::error::Error for Failure {}

pub type Result<T> = std::result::Result<T, Failure>;

pub(crate) fn disk(what: &str, e: std::io::Error) -> Failure {
    Failure::Disk(format!("{what}: {e}"))
}
