//! The network: HTTPS GETs with a size limit and a time budget.

use crate::{Failure, Result};
use std::cell::Cell;
use std::time::Duration;

/// Replies up to this size (the signature, `SHA256SUMS`) are lookups; bigger limits are downloads.
pub const LOOKUP_LIMIT: u64 = 1024 * 1024;
/// The biggest zip the launcher accepts.
pub const ZIP_LIMIT: u64 = 300 * 1024 * 1024;

/// One HTTP GET of at most `limit` bytes.
pub trait Fetch {
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>>;
}

/// The real network. The first lookup of a start has a short limit, so a dead network cannot hold
/// the start; the next one is only made once a newer release is known, and gets
/// [`HttpFetch::LOOKUP_FIRST`]. The zip download has no such limit.
pub struct HttpFetch {
    answered: Cell<bool>,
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
            answered: Cell::new(false),
            lookup,
            stall: Self::STALL,
        }
    }

    /// How long the next lookup may take.
    fn lookup_limit(&self) -> Duration {
        if self.answered.get() {
            Self::LOOKUP_FIRST
        } else {
            self.lookup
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
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(5)
            .timeout_global(Some(self.lookup_limit()))
            .user_agent(concat!("PhoeCordPortable/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        let mut resp = agent
            .get(url)
            .call()
            .map_err(|e| Failure::Network(format!("{url}: {}", describe(&e))))?;
        let body = resp
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| Failure::Network(format!("{url}: {e}")))?;
        self.answered.set(true);
        Ok(body)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The list of a newer release was given what was left of the 5 seconds (at worst 1 s), so on
    /// a slow line the update never came.
    #[test]
    fn a_slow_first_answer_does_not_shorten_the_next_lookup() {
        let f = HttpFetch::new(HttpFetch::LOOKUP_UPDATE);
        assert_eq!(f.lookup_limit(), HttpFetch::LOOKUP_UPDATE);
        f.answered.set(true);
        assert_eq!(f.lookup_limit(), HttpFetch::LOOKUP_FIRST);
    }
}
