//! A small HTTP server that lets a Cast device fetch the audiobook track, or a
//! section of it to hold (`section.rs`).
//!
//! A Chromecast loads media itself, over plain HTTP, from a URL the sender gives it.
//! It cannot trust a certificate issued to a home computer, so HTTPS is not an
//! option; the controls here are what keep that exposure small:
//!
//! - only the named items, each under one random 128-bit token path, `GET`/`HEAD` only;
//! - bound to one local address (the one that routes to the chosen device), on an
//!   ephemeral port, and alive only for the cast session (dropping it stops it);
//! - `Host` must be exactly the bound `ip:port`, which defeats DNS rebinding from a
//!   web page in the user's browser;
//! - bounded header size, connection count and timeouts, and strict single-range
//!   parsing, so malformed or hostile input fails closed without exhausting the app.
//!
//! Range support is required, not optional: the Chromecast opens with
//! `Range: bytes=0-`, probes the tail, and seeks by requesting the byte offset of the
//! target time (Stage 1 spike evidence in `docs/chromecast-casting.md`).
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::Shutdown;
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Requests are tiny; anything larger is not a Cast device.
const MAX_HEADER_BYTES: usize = 8 * 1024;
/// The device keeps 2–3 connections open while buffering and seeking.
const MAX_CONNECTIONS: usize = 8;
// Short in tests so the slow-client test does not stall the suite.
const READ_TIMEOUT: Duration = if cfg!(test) {
    Duration::from_millis(1000)
} else {
    Duration::from_secs(10)
};
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);
const ACCEPT_POLL: Duration = Duration::from_millis(50);
/// How long drop waits for connection threads to finish after their sockets are
/// shut down; they end within milliseconds, this only bounds a stuck one.
const DRAIN_LIMIT: Duration = Duration::from_secs(1);
const FILE_NAME: &str = "playback.wav";
pub const SECTION_AUDIO: &str = "section.ogg";
pub const SECTION_TEXT: &str = "section.json";

/// One thing the server hands out, at `/<token>/<name>`.
struct Item {
    name: &'static str,
    kind: &'static str,
    body: Body,
}

enum Body {
    File(PathBuf),
    Bytes(Vec<u8>),
}

trait Source: Read + Seek {}
impl<T: Read + Seek> Source for T {}

impl Body {
    /// Opens the content and tells its size.
    fn open(&self) -> io::Result<(Box<dyn Source + '_>, u64)> {
        Ok(match self {
            Self::File(path) => {
                let file = File::open(path)?;
                let size = file.metadata()?.len();
                (Box::new(file), size)
            }
            Self::Bytes(bytes) => (Box::new(io::Cursor::new(bytes)), bytes.len() as u64),
        })
    }
}

/// A running server for one cast session. Dropping it stops accepting connections,
/// releases the port, and cuts every open connection, so no audio is sent and no
/// file handle stays open after casting ends (app reset erases the file next).
pub struct MediaServer {
    address: SocketAddr,
    token: String,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    shared: Arc<Shared>,
}

impl MediaServer {
    /// Starts serving `file` on `bind` (a local address that routes to the Cast
    /// device) at an OS-chosen port.
    ///
    /// Example: `MediaServer::start("192.168.1.78".parse()?, track)?.url()` →
    /// `http://192.168.1.78:41023/9f2c…/playback.wav`.
    pub fn start(bind: IpAddr, file: PathBuf) -> io::Result<Self> {
        if !File::open(&file)?.metadata()?.is_file() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file"));
        }
        Self::serve(
            bind,
            vec![Item {
                name: FILE_NAME,
                kind: "audio/wav",
                body: Body::File(file),
            }],
        )
    }

    /// Starts serving a section's audio and text from memory, as `SECTION_AUDIO` and
    /// `SECTION_TEXT`. Any web page may read them, because the TV's page downloads
    /// them with `fetch`; the secret token is what keeps them private.
    ///
    /// Example: `MediaServer::start_section(bind, ogg, json)?.url_of(SECTION_AUDIO)`.
    pub fn start_section(bind: IpAddr, audio: Vec<u8>, text: String) -> io::Result<Self> {
        let item = |name, kind, body| Item {
            name,
            kind,
            body: Body::Bytes(body),
        };
        Self::serve(
            bind,
            vec![
                item(SECTION_AUDIO, "audio/ogg", audio),
                item(SECTION_TEXT, "application/json", text.into_bytes()),
            ],
        )
    }

    /// Opens the port and starts the accept loop for `items`.
    fn serve(bind: IpAddr, items: Vec<Item>) -> io::Result<Self> {
        let listener = TcpListener::bind((bind, 0))?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let token = random_token()?;
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Shared {
            items,
            token: token.clone(),
            host: address.to_string(),
            connections: AtomicUsize::new(0),
            open: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(0),
        });
        let stopping = stop.clone();
        let serving = shared.clone();
        let thread = thread::Builder::new()
            .name("cast-media-server".into())
            .spawn(move || accept_loop(listener, serving, stopping))?;
        Ok(Self {
            address,
            token,
            stop,
            thread: Some(thread),
            shared,
        })
    }

    /// The URL to hand to the Cast device in its `LOAD` request. It contains the
    /// secret token, so it must never be logged.
    pub fn url(&self) -> String {
        self.url_of(FILE_NAME)
    }

    /// Like `url`, for the item called `name`.
    pub fn url_of(&self, name: &str) -> String {
        format!("http://{}/{}/{name}", self.address, self.token)
    }
}

impl Drop for MediaServer {
    /// Flow: stop and join the accept loop (no new connections), shut down every
    /// open socket so blocked reads and writes return at once, then wait up to
    /// `DRAIN_LIMIT` for their threads to drop their slots (and file handles).
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        for stream in lock(&self.shared.open).values() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        let until = Instant::now() + DRAIN_LIMIT;
        while self.shared.connections.load(Ordering::Acquire) > 0 && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

struct Shared {
    items: Vec<Item>,
    token: String,
    host: String,
    connections: AtomicUsize,
    /// A handle to each open connection, so drop can shut it down.
    open: Mutex<HashMap<u64, TcpStream>>,
    next_id: AtomicU64,
}

/// Holds one connection slot and returns it (and forgets the connection's handle)
/// when the connection thread ends.
struct Slot(Arc<Shared>, u64);
impl Drop for Slot {
    fn drop(&mut self) {
        lock(&self.0.open).remove(&self.1);
        self.0.connections.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Polls the non-blocking listener until stopped. Each accepted connection gets a
/// thread and a slot; past `MAX_CONNECTIONS` the client gets `503` immediately.
fn accept_loop(listener: TcpListener, shared: Arc<Shared>, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
                let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
                let admitted = shared
                    .connections
                    .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                        (n < MAX_CONNECTIONS).then_some(n + 1)
                    })
                    .is_ok();
                if !admitted {
                    let _ = respond_empty(&mut &stream, 503, &[]);
                    continue;
                }
                let id = shared.next_id.fetch_add(1, Ordering::Relaxed);
                if let Ok(handle) = stream.try_clone() {
                    lock(&shared.open).insert(id, handle);
                }
                let slot = Slot(shared.clone(), id);
                let spawned = thread::Builder::new()
                    .name("cast-media-connection".into())
                    .spawn(move || {
                        let mut stream = stream;
                        if let Err(error) = serve(&mut stream, &slot.0) {
                            log::debug!("cast media connection ended: {}", error.kind());
                        }
                    });
                if spawned.is_err() {
                    log::warn!("cast media server could not start a connection thread");
                }
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => thread::sleep(ACCEPT_POLL),
            Err(error) => {
                log::warn!("cast media server accept failed: {}", error.kind());
                thread::sleep(ACCEPT_POLL);
            }
        }
    }
}

/// A parsed request head: the parts this server acts on.
#[derive(Debug, PartialEq, Eq)]
struct Request {
    method: String,
    path: String,
    host: Option<String>,
    range: Option<String>,
}

/// Handles one request and closes the connection (`Connection: close`), which keeps
/// the server stateless; the device simply reconnects for its next range.
///
/// Flow: read the head (bounded) → method `405` → path `404` → `Host` `421` →
/// range `416` → `200`/`206` with headers, then the body for `GET`.
fn serve(stream: &mut TcpStream, shared: &Shared) -> io::Result<()> {
    let head = match read_head(stream) {
        Ok(head) => head,
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            return respond_empty(stream, 431, &[]);
        }
        Err(error) => return Err(error),
    };
    let Some(request) = parse_request(&head) else {
        return respond_empty(stream, 400, &[]);
    };
    let item = request
        .path
        .strip_prefix('/')
        .and_then(|path| path.split_once('/'))
        .filter(|(token, _)| *token == shared.token)
        .and_then(|(_, name)| shared.items.iter().find(|item| item.name == name));
    let status = if request.method != "GET" && request.method != "HEAD" {
        405
    } else if item.is_none() {
        404
    } else if request.host.as_deref() != Some(shared.host.as_str()) {
        421
    } else {
        0
    };
    // Never log the path: it carries the session token.
    log::info!(
        "cast media {} range={:?} rejected={}",
        request.method,
        request.range,
        status
    );
    if status != 0 {
        let allow = if status == 405 {
            vec![("Allow", "GET, HEAD".to_string())]
        } else {
            vec![]
        };
        return respond_empty(stream, status, &allow);
    }

    let Some(item) = item else {
        return Ok(());
    };
    let (mut body, size) = item.body.open()?;
    let (code, start, end) = match request.range.as_deref().map(|r| parse_range(r, size)) {
        None => (200, 0, size.saturating_sub(1)),
        Some(Some((start, end))) => (206, start, end),
        Some(None) => {
            return respond_empty(stream, 416, &[("Content-Range", format!("bytes */{size}"))]);
        }
    };
    let length = if size == 0 { 0 } else { end - start + 1 };
    let mut headers = vec![
        ("Content-Type", item.kind.to_string()),
        ("Accept-Ranges", "bytes".to_string()),
        ("Cache-Control", "no-store".to_string()),
        ("Content-Length", length.to_string()),
    ];
    if matches!(item.body, Body::Bytes(_)) {
        headers.push(("Access-Control-Allow-Origin", "*".to_string()));
    }
    if code == 206 {
        headers.push(("Content-Range", format!("bytes {start}-{end}/{size}")));
    }
    write_head(stream, code, &headers)?;
    if request.method == "GET" && length > 0 {
        body.seek(SeekFrom::Start(start))?;
        io::copy(&mut body.take(length), stream)?;
    }
    stream.flush()
}

/// Reads up to the blank line that ends the request head. Fails with
/// `InvalidData` past `MAX_HEADER_BYTES`, and with `TimedOut` once `READ_TIMEOUT`
/// has passed since the first read, however the bytes trickle in (slowloris), so
/// neither can hold a slot for long.
fn read_head(stream: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut head = Vec::with_capacity(1024);
    let mut byte = [0u8; 512];
    let deadline = Instant::now() + READ_TIMEOUT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
        let read = stream.read(&mut byte)?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        head.extend_from_slice(&byte[..read]);
        let end = head.windows(4).position(|w| w == b"\r\n\r\n");
        if end.unwrap_or(head.len()) > MAX_HEADER_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if let Some(end) = end {
            head.truncate(end);
            return Ok(head);
        }
        if head.len() > MAX_HEADER_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
}

/// Parses `METHOD SP PATH SP HTTP/1.x` plus the `Host` and `Range` headers.
/// Anything not ASCII, not HTTP/1.x, or with a malformed line returns `None` (400).
///
/// Example: `"GET /t/playback.wav HTTP/1.1\r\nHost: 10.0.0.2:41023\r\nRange: bytes=0-"`.
fn parse_request(head: &[u8]) -> Option<Request> {
    let text = std::str::from_utf8(head).ok().filter(|t| t.is_ascii())?;
    let mut lines = text.split("\r\n");
    let mut parts = lines.next()?.split(' ');
    let (method, path, version) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || !version.starts_with("HTTP/1.") || method.is_empty() {
        return None;
    }
    let mut request = Request {
        method: method.to_string(),
        path: path.to_string(),
        host: None,
        range: None,
    };
    for line in lines {
        let (name, value) = line.split_once(':')?;
        let value = value.trim().to_string();
        if name.eq_ignore_ascii_case("host") {
            request.host = Some(value);
        } else if name.eq_ignore_ascii_case("range") {
            request.range = Some(value);
        }
    }
    Some(request)
}

/// Resolves a single `Range` value against the file size to an inclusive byte span,
/// or `None` for anything unsatisfiable or unsupported (→ `416`).
///
/// Examples for a 1000-byte file: `bytes=0-99` → `(0, 99)`; `bytes=900-` →
/// `(900, 999)`; `bytes=-10` → `(990, 999)`; `bytes=0-5000` → `(0, 999)`;
/// `bytes=1000-`, `bytes=5-1`, `bytes=0-1,5-6` and `items=0-1` → `None`.
fn parse_range(value: &str, size: u64) -> Option<(u64, u64)> {
    let spec = value.strip_prefix("bytes=")?;
    let (first, last) = spec.split_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if size == 0 {
        return None;
    }
    match (digits(first), digits(last)) {
        (true, true) => {
            let (start, end) = (first.parse::<u64>().ok()?, last.parse::<u64>().ok()?);
            (start <= end && start < size).then(|| (start, end.min(size - 1)))
        }
        (true, false) if last.is_empty() => {
            let start = first.parse::<u64>().ok()?;
            (start < size).then(|| (start, size - 1))
        }
        (false, true) if first.is_empty() => {
            let suffix = last.parse::<u64>().ok()?;
            (suffix > 0).then(|| (size - suffix.min(size), size - 1))
        }
        _ => None,
    }
}

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        206 => "Partial Content",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        416 => "Range Not Satisfiable",
        421 => "Misdirected Request",
        431 => "Request Header Fields Too Large",
        _ => "Service Unavailable",
    }
}

fn write_head(stream: &mut impl Write, code: u16, headers: &[(&str, String)]) -> io::Result<()> {
    let mut head = format!("HTTP/1.1 {code} {}\r\nConnection: close\r\n", reason(code));
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())
}

fn respond_empty(stream: &mut impl Write, code: u16, headers: &[(&str, String)]) -> io::Result<()> {
    let mut all = headers.to_vec();
    all.push(("Content-Length", "0".to_string()));
    write_head(stream, code, &all)?;
    stream.flush()
}

/// 128 random bits as 32 hex characters, from the OS CSPRNG.
/// 128 random bits as 32 hex characters: media URL tokens and reader sessions.
pub(super) fn random_token() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| io::Error::other("no system randomness"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests;
