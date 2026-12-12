//! The network: HTTPS GETs with a size limit and a time budget.

use crate::{Failure, Result};
use std::time::{Duration, Instant};

/// Replies up to this size (the signature, `SHA256SUMS`) are lookups; bigger limits are downloads.
pub const LOOKUP_LIMIT: u64 = 1024 * 1024;
/// The biggest zip the launcher accepts.
pub const ZIP_LIMIT: u64 = 300 * 1024 * 1024;

/// One HTTP GET of at most `limit` bytes.
pub trait Fetch {
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>>;
}

/// The real network. All lookups of one start share one short budget, so a dead network cannot
/// hold the start; the zip download gets its own, longer one.
pub struct HttpFetch {
    started: Instant,
    lookup: Duration,
    download: Duration,
}

impl HttpFetch {
    /// With PhoeCord installed: look quickly, never hold the start.
    pub const LOOKUP_UPDATE: Duration = Duration::from_secs(5);
    /// First start: nothing to launch without the answer, wait longer.
    pub const LOOKUP_FIRST: Duration = Duration::from_secs(20);
    pub const DOWNLOAD: Duration = Duration::from_secs(300);

    pub fn new(lookup: Duration) -> Self {
        HttpFetch {
            started: Instant::now(),
            lookup,
            download: Self::DOWNLOAD,
        }
    }
}

impl Fetch for HttpFetch {
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        if !url.starts_with("https://") {
            return Err(Failure::Refused(format!("not an https:// link: {url}")));
        }
        let timeout = if limit > LOOKUP_LIMIT {
            self.download
        } else {
            // What is left of the budget, but never so little that a request cannot start.
            self.lookup
                .saturating_sub(self.started.elapsed())
                .max(Duration::from_secs(1))
        };
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(5)
            .timeout_global(Some(timeout))
            .user_agent(concat!("PhoeCordPortable/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        let mut resp = agent
            .get(url)
            .call()
            .map_err(|e| Failure::Network(format!("{url}: {e}")))?;
        resp.body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| Failure::Network(format!("{url}: {e}")))
    }
}
