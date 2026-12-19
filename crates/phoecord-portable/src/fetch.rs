//! The network: HTTPS GETs with a size limit and a time budget.

use crate::{Failure, Result};
use std::io::Read;
use std::sync::mpsc;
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
/// hold the start. A download has no total time limit (a 49 MB zip on a slow line is fine): it
/// needs a connection, an answer, and then bytes that keep coming; it fails when none arrive for
/// [`HttpFetch::STALL`].
pub struct HttpFetch {
    started: Instant,
    lookup: Duration,
}

impl HttpFetch {
    /// With PhoeCord installed: look quickly, never hold the start.
    pub const LOOKUP_UPDATE: Duration = Duration::from_secs(5);
    /// First start: nothing to launch without the answer, wait longer.
    pub const LOOKUP_FIRST: Duration = Duration::from_secs(20);
    /// Download: time to open the connection.
    pub const CONNECT: Duration = Duration::from_secs(20);
    /// Download: time to the response headers.
    pub const HEADERS: Duration = Duration::from_secs(30);
    /// Download: no bytes for this long means the download stalled.
    pub const STALL: Duration = Duration::from_secs(30);
    /// Download: tries (one more after a transient error).
    pub const TRIES: u32 = 2;

    pub fn new(lookup: Duration) -> Self {
        HttpFetch {
            started: Instant::now(),
            lookup,
        }
    }

    fn agent(timeout: Option<Duration>, download: bool) -> ureq::Agent {
        let mut b = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(5)
            .user_agent(concat!("PhoeCordPortable/", env!("CARGO_PKG_VERSION")));
        b = if download {
            b.timeout_global(None)
                .timeout_connect(Some(Self::CONNECT))
                .timeout_recv_response(Some(Self::HEADERS))
        } else {
            b.timeout_global(timeout)
        };
        b.build().into()
    }

    fn download(url: &str, limit: u64) -> Result<Vec<u8>> {
        let resp = Self::agent(None, true)
            .get(url)
            .call()
            .map_err(|e| Failure::Network(format!("{url}: {e}")))?;
        let reader = resp.into_body().into_with_config().limit(limit).reader();
        read_stalling(reader, Self::STALL).map_err(|e| Failure::Network(format!("{url}: {e}")))
    }
}

/// Why a streamed read ended early.
#[derive(Debug, PartialEq, Eq)]
pub enum StreamError {
    /// No bytes arrived for the stall time.
    Stalled(Duration),
    Io(String),
}

impl std::fmt::Display for StreamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StreamError::Stalled(d) => {
                write!(f, "the download stalled (no data for {} s)", d.as_secs())
            }
            StreamError::Io(s) => f.write_str(s),
        }
    }
}

/// Reads `reader` to the end on a helper thread; fails when no chunk arrives for `stall`. A
/// stalled helper thread is left behind (the launcher ends soon after a failed download).
pub fn read_stalling<R: Read + Send + 'static>(
    mut reader: R,
    stall: Duration,
) -> std::result::Result<Vec<u8>, StreamError> {
    let (tx, rx) = mpsc::channel::<std::io::Result<Vec<u8>>>();
    std::thread::spawn(move || {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => {
                    let _ = tx.send(Ok(Vec::new()));
                    return;
                }
                Ok(n) => {
                    if tx.send(Ok(buf[..n].to_vec())).is_err() {
                        return;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            }
        }
    });
    let mut out = Vec::new();
    loop {
        match rx.recv_timeout(stall) {
            Ok(Ok(chunk)) if chunk.is_empty() => return Ok(out),
            Ok(Ok(chunk)) => out.extend_from_slice(&chunk),
            Ok(Err(e)) => return Err(StreamError::Io(e.to_string())),
            Err(mpsc::RecvTimeoutError::Timeout) => return Err(StreamError::Stalled(stall)),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(StreamError::Io("the connection closed".into()));
            }
        }
    }
}

impl Fetch for HttpFetch {
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        if !url.starts_with("https://") {
            return Err(Failure::Refused(format!("not an https:// link: {url}")));
        }
        if limit > LOOKUP_LIMIT {
            let mut last = None;
            for _ in 0..Self::TRIES {
                match Self::download(url, limit) {
                    Ok(bytes) => return Ok(bytes),
                    Err(e) => last = Some(e),
                }
            }
            return Err(last.expect("TRIES is at least 1"));
        }
        // What is left of the budget, but never so little that a request cannot start.
        let timeout = self
            .lookup
            .saturating_sub(self.started.elapsed())
            .max(Duration::from_secs(1));
        let mut resp = Self::agent(Some(timeout), false)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct Slow(u8);
    impl Read for Slow {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.0 == 0 {
                self.0 = 1;
                buf[0] = 7;
                return Ok(1);
            }
            std::thread::sleep(Duration::from_millis(400));
            Ok(0)
        }
    }

    struct Hang;
    impl Read for Hang {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            std::thread::sleep(Duration::from_secs(3));
            Ok(0)
        }
    }

    #[test]
    fn a_long_but_steady_download_is_not_cut() {
        // The stall time is measured between chunks, not over the whole read.
        let got = read_stalling(Slow(0), Duration::from_millis(1500)).unwrap();
        assert_eq!(got, vec![7]);
        let data = vec![1u8; 300_000];
        assert_eq!(
            read_stalling(Cursor::new(data.clone()), Duration::from_secs(1)).unwrap(),
            data
        );
    }

    #[test]
    fn a_stall_is_reported_as_a_stall() {
        let e = read_stalling(Hang, Duration::from_millis(200)).unwrap_err();
        assert_eq!(e, StreamError::Stalled(Duration::from_millis(200)));
        assert!(e.to_string().contains("stalled"));
    }

    #[test]
    fn downloads_have_no_global_timeout() {
        let a = HttpFetch::agent(None, true);
        let c = a.config();
        assert_eq!(c.timeouts().global, None);
        assert_eq!(c.timeouts().connect, Some(HttpFetch::CONNECT));
        assert_eq!(c.timeouts().recv_response, Some(HttpFetch::HEADERS));
        let l = HttpFetch::agent(Some(Duration::from_secs(5)), false);
        assert_eq!(l.config().timeouts().global, Some(Duration::from_secs(5)));
    }
}
