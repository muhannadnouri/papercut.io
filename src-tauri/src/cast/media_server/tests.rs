use super::*;
use std::net::Ipv4Addr;
use std::time::Instant;

/// A unique temp file with `len` bytes of a repeating 0..=250 pattern, removed on drop.
struct Track(PathBuf);
impl Track {
    fn new(len: usize) -> Self {
        let path =
            std::env::temp_dir().join(format!("papercut-cast-{}.wav", random_token().unwrap()));
        std::fs::write(&path, (0..len).map(|i| (i % 251) as u8).collect::<Vec<_>>()).unwrap();
        Self(path)
    }
}
impl Drop for Track {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn server(len: usize) -> (MediaServer, Track) {
    let track = Track::new(len);
    (
        MediaServer::start(Ipv4Addr::LOCALHOST.into(), track.0.clone()).unwrap(),
        track,
    )
}

/// Sends a raw request and returns (status code, headers text, body).
fn send(server: &MediaServer, raw: &str) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(server.address).unwrap();
    stream.write_all(raw.as_bytes()).unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    let split = response.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8(response[..split].to_vec()).unwrap();
    let code = head[9..12].parse().unwrap();
    (code, head, response[split + 4..].to_vec())
}

fn get(server: &MediaServer, method: &str, range: Option<&str>) -> (u16, String, Vec<u8>) {
    let path = format!("/{}/{FILE_NAME}", server.token);
    let range = range.map(|r| format!("Range: {r}\r\n")).unwrap_or_default();
    send(
        server,
        &format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\n{range}\r\n",
            server.address
        ),
    )
}

#[test]
fn range_parsing_matches_rfc_single_ranges_and_rejects_the_rest() {
    assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
    assert_eq!(parse_range("bytes=900-", 1000), Some((900, 999)));
    assert_eq!(parse_range("bytes=-10", 1000), Some((990, 999)));
    assert_eq!(parse_range("bytes=-5000", 1000), Some((0, 999)));
    assert_eq!(parse_range("bytes=0-5000", 1000), Some((0, 999)));
    for bad in [
        "bytes=1000-",
        "bytes=5-1",
        "bytes=0-1,5-6",
        "items=0-1",
        "bytes=-0",
        "bytes=-",
        "bytes=a-1",
        "bytes= 0-1",
        "bytes=99999999999999999999999-",
    ] {
        assert_eq!(parse_range(bad, 1000), None, "{bad}");
    }
    assert_eq!(parse_range("bytes=0-", 0), None);
}

#[test]
fn request_parsing_keeps_only_what_the_server_acts_on() {
    let request = parse_request(
        b"GET /t/playback.wav HTTP/1.1\r\nhOsT: 10.0.0.2:5\r\nRange: bytes=0-\r\nX: y",
    )
    .unwrap();
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, "/t/playback.wav");
    assert_eq!(request.host.as_deref(), Some("10.0.0.2:5"));
    assert_eq!(request.range.as_deref(), Some("bytes=0-"));
    for bad in [
        &b"GET /t HTTP/2\r\n"[..],
        b"GET /t",
        b"GET  /t HTTP/1.1",
        b"GET /t HTTP/1.1\r\nno-colon",
        "GET /é HTTP/1.1".as_bytes(),
    ] {
        assert!(parse_request(bad).is_none());
    }
}

#[test]
fn serves_full_head_and_ranged_reads_of_the_one_file() {
    let (server, _track) = server(1000);
    let (code, head, body) = get(&server, "GET", None);
    assert_eq!(code, 200);
    assert!(head.contains("Content-Length: 1000") && head.contains("Accept-Ranges: bytes"));
    assert!(head.contains("Content-Type: audio/wav") && head.contains("Cache-Control: no-store"));
    assert_eq!(body.len(), 1000);

    let (code, head, body) = get(&server, "HEAD", None);
    assert_eq!((code, body.len()), (200, 0));
    assert!(head.contains("Content-Length: 1000"));

    let (code, head, body) = get(&server, "GET", Some("bytes=500-"));
    assert_eq!(code, 206);
    assert!(head.contains("Content-Range: bytes 500-999/1000"));
    assert_eq!(
        body,
        (500..1000).map(|i| (i % 251) as u8).collect::<Vec<_>>()
    );

    let (code, _, body) = get(&server, "GET", Some("bytes=-10"));
    assert_eq!((code, body.len()), (206, 10));

    let (code, head, _) = get(&server, "GET", Some("bytes=1000-"));
    assert_eq!(code, 416);
    assert!(head.contains("Content-Range: bytes */1000"));
}

#[test]
fn rejects_wrong_token_method_host_and_oversized_or_malformed_heads() {
    let (server, _track) = server(10);
    let host = server.address;
    let path = format!("/{}/{FILE_NAME}", server.token);
    let cases = [
        (
            format!(
                "GET /{}/other.wav HTTP/1.1\r\nHost: {host}\r\n\r\n",
                server.token
            ),
            404,
        ),
        (
            format!("GET /../{FILE_NAME} HTTP/1.1\r\nHost: {host}\r\n\r\n"),
            404,
        ),
        (format!("POST {path} HTTP/1.1\r\nHost: {host}\r\n\r\n"), 405),
        (
            format!("GET {path} HTTP/1.1\r\nHost: evil.example:80\r\n\r\n"),
            421,
        ),
        (format!("GET {path} HTTP/1.1\r\n\r\n"), 421),
        ("NONSENSE\r\n\r\n".to_string(), 400),
        (
            format!(
                "GET {path} HTTP/1.1\r\nX: {}\r\n\r\n",
                "a".repeat(MAX_HEADER_BYTES)
            ),
            431,
        ),
    ];
    for (raw, expected) in cases {
        let (code, head, body) = send(&server, &raw);
        assert_eq!(code, expected, "{raw:.60}");
        assert!(body.is_empty());
        if expected == 405 {
            assert!(head.contains("Allow: GET, HEAD"));
        }
    }
}

#[test]
fn a_silent_client_is_dropped_and_its_slot_returned() {
    let (server, _track) = server(10);
    let started = Instant::now();
    let mut idle = TcpStream::connect(server.address).unwrap();
    let mut buffer = Vec::new();
    // The server times out the read and closes without a response.
    assert_eq!(idle.read_to_end(&mut buffer).unwrap(), 0);
    assert!(started.elapsed() < READ_TIMEOUT * 10);
    assert_eq!(get(&server, "GET", None).0, 200);
}

#[test]
fn connections_beyond_the_limit_get_503_and_drop_frees_the_port() {
    let (server, _track) = server(10);
    let held: Vec<_> = (0..MAX_CONNECTIONS)
        .map(|_| TcpStream::connect(server.address).unwrap())
        .collect();
    // Let the accept loop admit every held connection (well inside READ_TIMEOUT).
    thread::sleep(Duration::from_millis(150));
    // The 503 is written on accept, before any request is read; sending one first
    // would race the close and surface as a reset instead.
    let mut extra = TcpStream::connect(server.address).unwrap();
    let mut response = String::new();
    extra.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 503 "));
    drop(held);

    let address = server.address;
    drop(server);
    assert!(TcpListener::bind(address).is_ok());
}

#[test]
fn url_carries_the_bound_address_and_a_fresh_token() {
    let (a, _ta) = server(1);
    let (b, _tb) = server(1);
    assert!(a.url().starts_with(&format!("http://{}/", a.address)));
    assert!(a.url().ends_with("/playback.wav"));
    assert_eq!(a.token.len(), 32);
    assert_ne!(a.token, b.token);
}

/// Manual device check: serves a real track for two minutes so a Cast device can be
/// pointed at it (for example with pychromecast against the Default Media Receiver).
/// `PAPERCUT_CAST_TEST_WAV=/path/playback.wav PAPERCUT_CAST_TEST_BIND=192.168.1.78
/// cargo test --lib manual_media_server -- --ignored --nocapture`
#[test]
#[ignore]
fn manual_media_server() {
    let file = std::env::var("PAPERCUT_CAST_TEST_WAV").expect("PAPERCUT_CAST_TEST_WAV");
    let bind = std::env::var("PAPERCUT_CAST_TEST_BIND").expect("PAPERCUT_CAST_TEST_BIND");
    let server = MediaServer::start(bind.parse().unwrap(), file.into()).unwrap();
    println!("CAST_URL {}", server.url());
    thread::sleep(Duration::from_secs(120));
}
