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
    stall: Duration,
}

impl HttpFetch {
    /// With PhoeCord installed: look quickly, never hold the start.
    pub const LOOKUP_UPDATE: Duration = Duration::from_secs(5);
    /// First start: nothing to launch without the answer, wait longer.
    pub const LOOKUP_FIRST: Duration = Duration::from_secs(20);
    /// No byte for this long fails the zip download (the download as a whole has no timer: a
    /// slow line may take minutes as long as it keeps moving).
    pub const STALL: Duration = Duration::from_secs(30);

    pub fn new(lookup: Duration) -> Self {
        HttpFetch {
            started: Instant::now(),
            lookup,
            stall: Self::STALL,
        }
    }
}

impl Fetch for HttpFetch {
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        if !url.starts_with("https://") {
            return Err(Failure::Refused(format!("not an https:// link: {url}")));
        }
        if limit > LOOKUP_LIMIT {
            return download(url, limit, self.stall);
        }
        // What is left of the budget, but never so little that a request cannot start.
        let timeout = self
            .lookup
            .saturating_sub(self.started.elapsed())
            .max(Duration::from_secs(1));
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
            .map_err(|e| Failure::Network(format!("{url}: {}", describe(&e))))?;
        resp.body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| Failure::Network(format!("{url}: {e}")))
    }
}

/// Text for a failed request: a timeout says which one.
fn describe(e: &ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(ureq::Timeout::Connect | ureq::Timeout::Resolve) => {
            "timed out connecting (no answer from the server)".into()
        }
        ureq::Error::Timeout(ureq::Timeout::RecvResponse) => {
            "timed out waiting for the server's answer".into()
        }
        ureq::Error::Timeout(ureq::Timeout::Global | ureq::Timeout::PerCall) => {
            "timed out (the network was too slow)".into()
        }
        ureq::Error::Timeout(t) => format!("timed out: {t}"),
        other => other.to_string(),
    }
}

/// The zip: connecting and the server's answer have short limits of their own, then the body may
/// take as long as bytes keep coming; no byte for `stall` fails it, after one more try that
/// continues from the bytes already received.
fn download(url: &str, limit: u64, stall: Duration) -> Result<Vec<u8>> {
    use crate::stall::{self, Opened};
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(5)
        .timeout_resolve(Some(Duration::from_secs(10)))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        // Only so a connection left behind by a stall ends some day.
        .timeout_global(Some(Duration::from_secs(2 * 60 * 60)))
        .user_agent(concat!("PhoeCordPortable/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut bytes = Vec::new();
    stall::download(
        |from| {
            let mut req = agent.get(url);
            if from > 0 {
                req = req.header("Range", format!("bytes={from}-"));
            }
            let resp = req.call().map_err(|e| describe(&e))?;
            let resumed = resp.status().as_u16() == 206;
            Ok(Opened {
                reader: Box::new(resp.into_body().into_with_config().limit(limit).reader()),
                resumed,
            })
        },
        limit,
        stall,
        2,
        |_| std::thread::sleep(Duration::from_secs(2)),
        |chunk| {
            bytes.extend_from_slice(chunk);
            Ok(())
        },
    )
    .map_err(|e| Failure::Network(format!("{url}: {e}")))?;
    Ok(bytes)
}
