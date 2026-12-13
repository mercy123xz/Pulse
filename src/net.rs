//! Small HTTP helpers shared by the Deezer client, the YouTube setup and the audio engine.

use std::io::Read;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

pub const USER_AGENT: &str = concat!("Pulse/", env!("CARGO_PKG_VERSION"), " (https://github.com/mercy123xz/Pulse)");

/// Client for small API calls (fails fast if the network is down).
pub fn api() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent(USER_AGENT)
            .build()
            .into()
    })
}

/// Client for audio and file downloads: no limit on how long a body may take.
pub fn downloads() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .user_agent(USER_AGENT)
            .build()
            .into()
    })
}

pub fn friendly_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(429) => "The server is rate-limiting us. Wait a few seconds and try again.".into(),
        ureq::Error::StatusCode(code) => format!("The server returned an error (HTTP {code})."),
        ureq::Error::Timeout(_) => "The request timed out. Check your internet connection.".into(),
        ureq::Error::Io(_) | ureq::Error::ConnectionFailed | ureq::Error::HostNotFound => {
            "Couldn't connect. Check your internet connection.".into()
        }
        other => format!("Network error: {other}"),
    }
}

/// One HTTP response body for a byte range of a file.
pub struct RangeResponse {
    pub body: Box<dyn Read + Send>,
    /// Size of the whole file, if the server said.
    pub total: Option<u64>,
    /// True if the server sent only the requested range (206), false if it sent the whole file.
    pub partial: bool,
}

/// Requests bytes `start..=end` (or `start..` if `end` is None) of `url`.
pub fn get_range(url: &str, headers: &[(String, String)], start: u64, end: Option<u64>) -> Result<RangeResponse, String> {
    get_range_or_eof(url, headers, start, end)?.ok_or_else(|| "The requested range is past the end of the file.".into())
}

/// Like `get_range`, but a 416 confirming the file ends exactly at `start` is EOF.
/// A failed request, or a 416 with no matching file size, remains an error.
pub fn get_range_or_eof(url: &str, headers: &[(String, String)], start: u64, end: Option<u64>) -> Result<Option<RangeResponse>, String> {
    let range = match end {
        Some(e) => format!("bytes={start}-{e}"),
        None => format!("bytes={start}-"),
    };
    let mut req = downloads().get(url).header("Range", &range);
    for (k, v) in headers {
        // Our own Range header wins; skip ones that would confuse the server.
        if !k.eq_ignore_ascii_case("range") && !k.eq_ignore_ascii_case("accept-encoding") {
            req = req.header(k.as_str(), v.as_str());
        }
    }
    // Pieces of songs: a server that doesn't answer within seconds is treated as broken, so
    // the song can go on another way (try again, or a new link) within about 5 seconds.
    // The cap on the whole body only ends a connection that went quiet for good (see
    // `IdleLimited`, which gives up on it much sooner).
    let resp = req
        .config()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(4)))
        .timeout_recv_response(Some(Duration::from_secs(3)))
        .timeout_recv_body(Some(Duration::from_secs(600)))
        .build()
        .call()
        .map_err(friendly_error)?;
    let header = |name: &str| resp.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
    if resp.status() == 416 && start > 0
        && header("content-range").and_then(|cr| cr.trim().strip_prefix("bytes */").and_then(|n| n.parse::<u64>().ok())) == Some(start)
    {
        return Ok(None);
    }
    if resp.status().is_client_error() || resp.status().is_server_error() {
        return Err(friendly_error(ureq::Error::StatusCode(resp.status().as_u16())));
    }
    let partial = resp.status() == 206;
    if !partial && start > 0 {
        return Err("The server can't resume this download.".into());
    }
    let total = if partial {
        header("content-range").and_then(|cr| cr.rsplit('/').next().and_then(|t| t.trim().parse::<u64>().ok()))
    } else {
        header("content-length").and_then(|v| v.parse::<u64>().ok())
    };
    let body = resp.into_body().into_with_config().limit(u64::MAX).reader();
    Ok(Some(RangeResponse { body: Box::new(IdleLimited::new(Box::new(body))), total, partial }))
}

/// How long a download may receive nothing before it counts as dropped. A server can stop
/// sending and still keep the connection open; without a limit that waits forever. Short,
/// so a song that stalls plays again within about 5 seconds; a slow but working connection
/// that trips it only costs one more request, which picks up from the same byte.
pub static IDLE_LIMIT_MS: AtomicU64 = AtomicU64::new(2_000);

/// A response body read on a helper thread, so that a read which receives nothing for
/// `IDLE_LIMIT_MS` can give up (a timed-out error) instead of waiting forever.
struct IdleLimited {
    rx: Receiver<std::io::Result<Vec<u8>>>,
    chunk: Vec<u8>,
    at: usize,
}

impl IdleLimited {
    fn new(mut body: Box<dyn Read + Send>) -> Self {
        let (tx, rx) = std::sync::mpsc::sync_channel(8);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let r = body.read(&mut buf).map(|n| buf[..n].to_vec());
                let stop = !matches!(&r, Ok(v) if !v.is_empty());
                // Nobody is reading any more (the song moved on): stop.
                if tx.send(r).is_err() || stop {
                    return;
                }
            }
        });
        IdleLimited { rx, chunk: vec![], at: 0 }
    }
}

impl Read for IdleLimited {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.at == self.chunk.len() {
            match self.rx.recv_timeout(Duration::from_millis(IDLE_LIMIT_MS.load(Ordering::Relaxed))) {
                Ok(Ok(v)) => (self.chunk, self.at) = (v, 0),
                Ok(Err(e)) => return Err(e),
                Err(RecvTimeoutError::Timeout) => return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "nothing arrived for a while")),
                Err(RecvTimeoutError::Disconnected) => return Ok(0),
            }
        }
        let n = out.len().min(self.chunk.len() - self.at);
        out[..n].copy_from_slice(&self.chunk[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// Downloads `url` into memory, reporting progress as (bytes so far, total if known).
pub fn download(url: &str, mut progress: impl FnMut(u64, Option<u64>)) -> Result<Vec<u8>, String> {
    let resp = downloads().get(url).call().map_err(friendly_error)?;
    let total = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let mut reader = resp.into_body().into_with_config().limit(u64::MAX).reader();
    let mut out = Vec::with_capacity(total.unwrap_or(0) as usize);
    let mut chunk = vec![0u8; 256 * 1024];
    loop {
        let n = reader.read(&mut chunk).map_err(|e| format!("Download interrupted ({e})"))?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..n]);
        progress(out.len() as u64, total);
    }
    Ok(out)
}

/// Downloads a small text file (like a checksum list).
pub fn get_text(url: &str) -> Result<String, String> {
    let mut resp = downloads().get(url).call().map_err(friendly_error)?;
    resp.body_mut().read_to_string().map_err(|e| format!("Download interrupted ({e})"))
}

/// Downloads a web page as text, the way a browser asks for it.
pub fn get_page(url: &str) -> Result<String, String> {
    let mut resp = api()
        .get(url)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36 Pulse")
        .header("Accept-Language", "en-US,en;q=0.9")
        .call()
        .map_err(friendly_error)?;
    resp.body_mut().with_config().limit(20 * 1024 * 1024).read_to_string().map_err(|e| format!("Download interrupted ({e})"))
}

/// Percent-encodes text for use inside a URL.
pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
