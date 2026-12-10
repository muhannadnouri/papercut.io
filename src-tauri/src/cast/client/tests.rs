use super::*;
use crate::cast::media_server::MediaServer;
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection};
use std::net::TcpListener;

fn player(state: &str, idle: Option<&str>, at: Instant) -> Shared {
    Shared {
        transport: Some("t1".into()),
        player: Some(Player {
            state: state.into(),
            idle_reason: idle.map(str::to_string),
            current: 10.0,
            duration: 100.0,
            rate: 1.5,
            at,
        }),
        ..Shared::default()
    }
}

#[test]
fn snapshot_maps_device_states_to_native_audio_states() {
    let at = Instant::now();
    let later = at + Duration::from_secs(4);
    let playing = snapshot(&player("PLAYING", None, at), later);
    assert_eq!(
        (playing.status, playing.is_playing, playing.connected),
        ("playing", true, true)
    );
    assert!(
        (playing.current_time - 16.0).abs() < 1e-9,
        "extrapolated at 1.5x"
    );
    let overrun = snapshot(&player("PLAYING", None, at), at + Duration::from_secs(500));
    assert_eq!(overrun.current_time, 100.0, "capped at the duration");
    let paused = snapshot(&player("PAUSED", None, at), later);
    assert_eq!((paused.status, paused.current_time), ("idle", 10.0));
    let buffering = snapshot(&player("BUFFERING", None, at), later);
    assert_eq!((buffering.status, buffering.buffering), ("playing", true));
    assert_eq!(
        snapshot(&player("IDLE", Some("FINISHED"), at), later).status,
        "ended"
    );
    let failed = snapshot(&player("IDLE", Some("ERROR"), at), later);
    assert_eq!(failed.status, "error");
    assert!(failed.error.is_some());
    let loading = Shared {
        loading: true,
        ..Shared::default()
    };
    assert_eq!(snapshot(&loading, later).status, "loading");
    assert_eq!(snapshot(&Shared::default(), later).status, "idle");
}

#[test]
fn media_status_keeps_fields_partial_updates_leave_out() {
    let mut state = Shared {
        loading: true,
        ..Shared::default()
    };
    let at = Instant::now();
    let full = json!({"status": [{"mediaSessionId": 7, "playerState": "BUFFERING",
        "currentTime": 3.0, "playbackRate": 1.0, "media": {"duration": 90.5}}]});
    apply_media_status(&mut state, &full, at);
    assert_eq!(state.media_session, Some(7));
    assert!(!state.loading);
    let partial = json!({"status": [{"playerState": "PLAYING", "currentTime": 4.0}]});
    apply_media_status(&mut state, &partial, at);
    let player = state.player.as_ref().unwrap();
    assert_eq!(
        (player.state.as_str(), player.current, player.duration),
        ("PLAYING", 4.0, 90.5)
    );
    // Hostile numbers never reach the clock.
    let hostile = json!({"status": [{"playerState": "PLAYING", "currentTime": -5,
        "playbackRate": 0, "media": {"duration": "long"}}]});
    apply_media_status(&mut state, &hostile, at);
    let player = state.player.as_ref().unwrap();
    assert_eq!(
        (player.current, player.rate, player.duration),
        (4.0, 1.0, 90.5)
    );
    apply_media_status(&mut state, &json!({"status": []}), at);
    assert!(state.player.is_some(), "empty status is ignored");
}

#[test]
fn media_session_we_did_not_load_is_a_takeover() {
    // The sequence a second Papercut sender saw on a real Chromecast.
    let at = Instant::now();
    let status = |id: i64, request: u64, player: &str| json!({"requestId": request, "status": [{"mediaSessionId": id, "playerState": player}]});
    let mut state = Shared::default();
    // Joins a TV already playing someone's session 1: followed, not judged.
    apply_media_status(&mut state, &status(1, 0, "PLAYING"), at);
    assert_eq!(
        (state.media_session, state.error.as_deref()),
        (Some(1), None)
    );
    // Our LOAD (request 5) is in flight; the device answers with session 2.
    state.own_load = Some(5);
    apply_media_status(&mut state, &status(2, 5, "BUFFERING"), at);
    assert_eq!((state.media_session, state.own_load), (Some(2), None));
    // Session 1's late "interrupted" status: stale, ignored.
    let stale = json!({"status": [{"mediaSessionId": 1, "playerState": "IDLE", "idleReason": "INTERRUPTED"}]});
    apply_media_status(&mut state, &stale, at);
    assert_eq!(state.player.as_ref().unwrap().state, "BUFFERING");
    assert!(state.error.is_none());
    // Another sender's LOAD: a higher id we did not ask for.
    apply_media_status(&mut state, &status(3, 0, "BUFFERING"), at);
    assert_eq!(
        state.error.as_deref(),
        Some("Another app took over the Cast device")
    );
}

#[test]
fn a_held_section_keeps_the_book_clock_and_is_not_a_takeover() {
    let at = Instant::now();
    let status = |id: i64, player: &str, idle: Value, seconds: f64, hold: &str| {
        json!({"status": [{"mediaSessionId": id, "playerState": player, "idleReason": idle,
            "currentTime": seconds, "media": {"duration": 1000.0, "customData":
                {"id": "b", "offset": 300.0, "duration": 5000.0, "hold": hold}}}]})
    };
    let mut state = Shared {
        media_session: Some(1),
        offered: "token".into(),
        player: Some(Player {
            current: 605.0,
            ..player("PLAYING", None, at).player.unwrap()
        }),
        ..Shared::default()
    };
    // How a real Chromecast reports its own swap: the stream ended, with the section
    // it is loading; the new session, buffering at 0; then the section, in full.
    let full = status(2, "PLAYING", Value::Null, 306.0, "token");
    let ended = json!({"status": [{"mediaSessionId": 1, "playerState": "IDLE",
        "idleReason": "INTERRUPTED", "currentTime": 0,
        "extendedStatus": {"playerState": "LOADING", "media": full["status"][0]["media"]}}]});
    let buffering = json!({"status": [{"mediaSessionId": 2, "playerState": "BUFFERING",
        "currentTime": 0}]});
    // Held once it plays: until then it can still fail, and streaming needs the app.
    for (status, expected, held) in [
        (&ended, 605.0, false),
        (&buffering, 605.0, false),
        (&full, 606.0, true),
    ] {
        apply_media_status(&mut state, status, at);
        let out = snapshot(&state, at);
        assert_eq!((out.status, out.current_time), ("playing", expected));
        assert_eq!((out.duration, out.held, out.error), (5000.0, held, None));
    }
    // Its end is not the book's, unless nothing can stream the rest.
    apply_media_status(
        &mut state,
        &status(2, "IDLE", json!("FINISHED"), 0.0, "token"),
        at,
    );
    assert_eq!(snapshot(&state, at).status, "ended");
    state.track = Some(track());
    assert_eq!(snapshot(&state, at).status, "playing");
    // A section this app did not offer.
    apply_media_status(
        &mut state,
        &status(3, "PLAYING", Value::Null, 0.0, "other"),
        at,
    );
    assert!(state.error.is_some());
}

#[test]
fn a_tv_that_ended_the_book_during_a_drop_ends_the_session() {
    let empty = json!({"status": []});
    let mut state = player("PAUSED", None, Instant::now());
    state.media_session = Some(1);
    apply_media_status(&mut state, &empty, Instant::now());
    assert!(state.error.is_none());
    state.rejoining = true;
    apply_media_status(&mut state, &empty, Instant::now());
    assert!(state.error.is_some());
}

#[test]
fn a_seek_waits_for_our_load_and_a_new_load_plays() {
    let (commands, inbox) = mpsc::channel();
    let mut state = player("PAUSED", None, Instant::now());
    state.media_session = Some(7);
    state.media = Some(Media {
        id: "b".into(),
        offset: 300.0,
        end: 1300.0,
        duration: 5000.0,
        hold: Some("token".into()),
    });
    state.track = Some(track());
    let session = Session {
        commands,
        shared: Arc::new(Mutex::new(state)),
    };
    session.seek(20.0).unwrap(); // Outside the section: reloads, still paused.
    assert!(
        matches!(inbox.try_recv(), Ok(Command::Load { start, play: false, .. }) if start == 20.0)
    );
    session.seek(500.0).unwrap();
    assert!(inbox.try_recv().is_err(), "not sent to the old session");
    assert_eq!(lock(&session.shared).seek_due, Some(500.0));
    // The LOAD is answered, then a newer seek comes before the worker sends that one.
    lock(&session.shared).own_load = None;
    session.seek(700.0).unwrap();
    assert!(matches!(inbox.try_recv(), Ok(Command::Seek(at)) if at == 700.0));
    assert_eq!(lock(&session.shared).seek_due, None);
    lock(&session.shared).seek_due = Some(500.0);
    // Pressing Play on another book.
    if let Some(player) = &mut lock(&session.shared).player {
        player.state = "PAUSED".into();
    }
    lock(&session.shared).media = Some(Media {
        id: "b".into(),
        offset: 0.0,
        end: 10.0,
        duration: 10.0,
        hold: Some("token".into()),
    });
    session.load("u".into(), "t".into(), 0.0).unwrap();
    assert!(matches!(
        inbox.try_recv(),
        Ok(Command::Load { play: true, .. })
    ));
    assert_eq!(lock(&session.shared).seek_due, None);
}

fn track() -> Track {
    Track {
        id: "b".into(),
        wav: std::env::temp_dir().join(format!("papercut-hold-{}.wav", std::process::id())),
        url: "http://127.0.0.1:1/a.wav".into(),
        title: "Book".into(),
        bind: std::net::Ipv4Addr::LOCALHOST.into(),
    }
}

#[test]
fn receiver_status_and_need_parsing_are_bounded() {
    let status = json!({"status": {"applications": [
        {"appId": "OTHER", "sessionId": "x", "transportId": "x"},
        {"appId": "CC1AD845", "sessionId": "s1", "transportId": "t1",
         "namespaces": [{"name": MEDIA}, {"name": READER}]}
    ]}});
    assert_eq!(
        parse_app(&status, "CC1AD845"),
        Some(App {
            transport: "t1".into(),
            session: "s1".into(),
            reader: true
        })
    );
    assert_eq!(parse_app(&status, "MISSING"), None);
    let long = json!({"status": {"applications": [
        {"appId": "A", "sessionId": "s", "transportId": "t".repeat(129)}]}});
    assert_eq!(parse_app(&long, "A"), None);

    let need = json!({"v": 1, "type": "need", "session": "abc", "from": 140});
    assert_eq!(
        parse_need(&need),
        Some(Need {
            session: "abc".into(),
            from: Some(140),
            at_sec: None,
        })
    );
    let seek = json!({"v": 1, "type": "need", "session": "abc", "atSec": 801.5});
    assert_eq!(parse_need(&seek).unwrap().at_sec, Some(801.5));
    for bad in [
        json!({"v": 2, "session": "abc", "from": 1}),
        json!({"v": 1, "session": "x".repeat(65), "from": 1}),
        json!({"v": 1, "session": "abc", "from": -1}),
        json!({"v": 1, "session": "abc", "from": 5_000_000_000u64}),
        json!({"v": 1, "session": "abc", "atSec": -1.0}),
        json!({"v": 1, "session": "abc", "from": 1, "atSec": 2.0}),
        json!({"v": 1, "session": "abc"}),
    ] {
        assert_eq!(parse_need(&bad), None, "{bad}");
    }
}

/// Fetches `url` the way a Chromecast opens a track (`Range: bytes=0-`, `Host` from
/// the URL) and returns the raw HTTP response.
///
/// Example: `fetch("http://127.0.0.1:41023/9f2c…/playback.wav")` → `b"HTTP/1.1 206 …"`.
fn fetch(url: &str) -> Vec<u8> {
    let (host, path) = url
        .strip_prefix("http://")
        .unwrap()
        .split_once('/')
        .unwrap();
    let mut stream = TcpStream::connect(host).unwrap();
    write!(
        stream,
        "GET /{path} HTTP/1.1\r\nHost: {host}\r\nRange: bytes=0-\r\n\r\n"
    )
    .unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    response
}

/// TLS for a scripted device: a fresh self-signed certificate, as the sender
/// checks only handshake signatures.
fn server_config() -> ServerConfig {
    let certified = rcgen::generate_simple_self_signed(["cast.local".to_string()]).unwrap();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(certified.key_pair.serialize_der()));
    ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certified.cert.der().clone()], key)
        .unwrap()
}

/// What the scripted device received, and its fetch of the LOADed track.
type Seen = (Vec<CastMessage>, Option<Vec<u8>>);

/// A scripted Cast device: answers the launch handshake like a real receiver, then
/// reports playback and records everything the sender wrote. On LOAD it fetches
/// the media URL like a real device and returns that response too. On the first
/// text window it asks for chunk 40 twice, under a stale session (must be ignored)
/// and under the window's own; `answered` fires when the second window arrives.
fn fake_device() -> (SocketAddr, mpsc::Receiver<()>, thread::JoinHandle<Seen>) {
    let (answered, answered_rx) = mpsc::channel();
    let config = server_config();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let device = thread::spawn(move || {
        let (socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut tls = StreamOwned::new(ServerConnection::new(Arc::new(config)).unwrap(), socket);
        let reply = |tls: &mut StreamOwned<ServerConnection, TcpStream>,
                     from: &str,
                     ns: &str,
                     payload: Value| {
            let frame = wire::encode(&CastMessage {
                source: from.into(),
                destination: SENDER.into(),
                namespace: ns.into(),
                payload: payload.to_string(),
            })
            .unwrap();
            tls.write_all(&frame).unwrap();
        };
        let app = json!({"status": {"applications": [{"appId": "CC1AD845", "sessionId": "s1",
            "transportId": "t1", "namespaces": [{"name": MEDIA}, {"name": READER}]}]}});
        let mut seen = Vec::new();
        let mut fetched = None;
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let read = match tls.read(&mut chunk) {
                Ok(0) | Err(_) => return (seen, fetched),
                Ok(read) => read,
            };
            buffer.extend_from_slice(&chunk[..read]);
            while let Some(message) = wire::take_frame(&mut buffer).unwrap() {
                let payload: Value = serde_json::from_str(&message.payload).unwrap();
                match (
                    message.namespace.as_str(),
                    payload["type"].as_str().unwrap(),
                ) {
                    (RECEIVER, "GET_STATUS") => reply(
                        &mut tls,
                        RECEIVER_ID,
                        RECEIVER,
                        json!({"type": "RECEIVER_STATUS",
                            "status": {"applications": []}}),
                    ),
                    (RECEIVER, "LAUNCH") => {
                        let mut status = app.clone();
                        status["type"] = "RECEIVER_STATUS".into();
                        reply(&mut tls, RECEIVER_ID, RECEIVER, status)
                    }
                    (MEDIA, "GET_STATUS") => reply(
                        &mut tls,
                        "t1",
                        MEDIA,
                        json!({"type": "MEDIA_STATUS", "status": []}),
                    ),
                    (MEDIA, "LOAD") => {
                        fetched = Some(fetch(payload["media"]["contentId"].as_str().unwrap()));
                        reply(
                            &mut tls,
                            "t1",
                            MEDIA,
                            json!({"type": "MEDIA_STATUS", "requestId": payload["requestId"], "status": [{
                            "mediaSessionId": 1, "playerState": "PLAYING", "currentTime": 12.0,
                            "playbackRate": 1.0, "media": {"duration": 100.0}}]}),
                        );
                    }
                    (READER, "window") => {
                        let windows = seen
                            .iter()
                            .filter(|m: &&CastMessage| m.namespace == READER)
                            .count();
                        if windows == 0 {
                            for session in ["stale", payload["session"].as_str().unwrap()] {
                                reply(
                                    &mut tls,
                                    "t1",
                                    READER,
                                    json!({"v": 1, "type": "need", "session": session, "from": 40}),
                                );
                            }
                        } else {
                            let _ = answered.send(());
                        }
                    }
                    (RECEIVER, "STOP") => {
                        seen.push(message);
                        return (seen, fetched);
                    }
                    _ => {}
                }
                seen.push(message);
            }
        }
    });
    (address, answered_rx, device)
}

fn wait_for(session: &Session, what: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let state = session.snapshot();
        if what(&state) {
            return state;
        }
        assert!(Instant::now() < deadline, "timed out in {state:?}");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn session_launches_loads_and_stops_against_a_scripted_device() {
    // The real media server on loopback: the device fetches the URL the LOAD carries.
    let track =
        std::env::temp_dir().join(format!("papercut-cast-client-{}.wav", std::process::id()));
    std::fs::write(&track, b"RIFF-track-bytes").unwrap();
    let server = MediaServer::start(std::net::Ipv4Addr::LOCALHOST.into(), track.clone()).unwrap();
    let (address, answered, device) = fake_device();
    let session = Session::start(address, "CC1AD845", || {}).unwrap();
    // Chunks every 2 s, so the load at 12 s opens on chunk 6.
    let chunks = (0..100)
        .map(|i| crate::cast::reader::Chunk {
            start_sec: f64::from(i) * 2.0,
            duration_sec: 2.0,
            text: format!("Chunk {i}"),
        })
        .collect();
    session.set_reader(chunks).unwrap();
    session.load(server.url(), "Book".into(), 12.0).unwrap();
    let state = wait_for(&session, |s| s.status == "playing");
    assert!(state.connected);
    answered
        .recv_timeout(Duration::from_secs(5))
        .expect("the worker answered the need without the frontend");
    session.seek(50.0).unwrap();
    assert!(
        session.snapshot().current_time >= 50.0,
        "seek moves the clock at once"
    );
    session.stop().unwrap();
    let (seen, fetched) = device.join().unwrap();
    let _ = std::fs::remove_file(&track);
    let response = String::from_utf8(fetched.expect("device fetched the track")).unwrap();
    assert!(response.starts_with("HTTP/1.1 206 "), "{response}");
    assert!(
        response.contains("Content-Type: audio/wav\r\n"),
        "{response}"
    );
    assert!(response.ends_with("\r\n\r\nRIFF-track-bytes"), "{response}");
    let kinds: Vec<_> = seen
        .iter()
        .map(|m| {
            let payload: Value = serde_json::from_str(&m.payload).unwrap_or_default();
            format!(
                "{} {}",
                m.destination,
                payload["type"].as_str().unwrap_or("?")
            )
        })
        .collect();
    let expected = [
        "receiver-0 CONNECT",
        "receiver-0 GET_STATUS",
        "receiver-0 LAUNCH",
        "t1 CONNECT",
        "t1 GET_STATUS",
        "t1 LOAD",
        "t1 window",
        "t1 window",
        "t1 SEEK",
        "receiver-0 STOP",
    ];
    let filtered: Vec<_> = kinds.iter().filter(|k| !k.ends_with("PING")).collect();
    assert_eq!(filtered, expected, "{kinds:?}");
    let load: Value = serde_json::from_str(
        &seen
            .iter()
            .find(|m| m.payload.contains("LOAD"))
            .unwrap()
            .payload,
    )
    .unwrap();
    assert_eq!(load["media"]["contentType"], "audio/wav");
    assert_eq!(load["currentTime"], 12.0);
    let windows: Vec<Value> = seen
        .iter()
        .filter(|m| m.namespace == READER)
        .map(|m| serde_json::from_str(&m.payload).unwrap())
        .collect();
    assert_eq!(
        windows[0]["from"], 6,
        "first window opens at the load position"
    );
    assert_eq!(
        windows[1]["from"], 40,
        "answers the need, not the stale one"
    );
    assert_eq!(windows[0]["session"], windows[1]["session"]);
    assert_eq!(windows[0]["session"].as_str().unwrap().len(), 32);
    let stop = seen.last().unwrap();
    assert!(stop.payload.contains(r#""sessionId":"s1""#));
}

#[test]
fn unreachable_device_ends_in_an_error_without_hanging() {
    // Bound then dropped: nothing listens, so each attempt is refused at once.
    let address = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let session = Session::start(address, "CC1AD845", || {}).unwrap();
    let deadline = Instant::now() + Duration::from_secs(12);
    while session.snapshot().error.is_none() {
        assert!(Instant::now() < deadline, "no error after retries");
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(session.snapshot().status, "error");
}

/// A device that drops the link on the first `drop_on` message ("LOAD" or
/// "window") without answering it, then accepts the reconnect with Papercut still
/// running and, if `playing`, media loaded. Hangs up after the second link's
/// window. Returns the `[LOADs, windows]` each connection received.
///
/// Example: `dropping_device("LOAD", false)` is a TV that never got the `LOAD`.
fn dropping_device(
    drop_on: &'static str,
    playing: bool,
) -> (SocketAddr, thread::JoinHandle<[[usize; 2]; 2]>) {
    let config = Arc::new(server_config());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let device = thread::spawn(move || {
        let mut counts = [[0; 2]; 2];
        for (link, [loads, windows]) in counts.iter_mut().enumerate() {
            let (socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut tls = StreamOwned::new(ServerConnection::new(config.clone()).unwrap(), socket);
            let reply = |tls: &mut StreamOwned<ServerConnection, TcpStream>,
                         from: &str,
                         ns: &str,
                         payload: Value| {
                let frame = wire::encode(&CastMessage {
                    source: from.into(),
                    destination: SENDER.into(),
                    namespace: ns.into(),
                    payload: payload.to_string(),
                })
                .unwrap();
                tls.write_all(&frame).unwrap();
            };
            let app = json!({"type": "RECEIVER_STATUS", "status": {"applications": [{
                "appId": "CC1AD845", "sessionId": "s1", "transportId": "t1",
                "namespaces": [{"name": MEDIA}, {"name": READER}]}]}});
            let (mut buffer, mut chunk) = (Vec::new(), [0u8; 4096]);
            'link: loop {
                let read = match tls.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => read,
                };
                buffer.extend_from_slice(&chunk[..read]);
                while let Some(message) = wire::take_frame(&mut buffer).unwrap() {
                    let payload: Value = serde_json::from_str(&message.payload).unwrap();
                    let kind = payload["type"].as_str().unwrap();
                    *loads += usize::from(kind == "LOAD");
                    *windows += usize::from(kind == "window");
                    if kind == if link == 0 { drop_on } else { "window" } {
                        break 'link;
                    }
                    match (message.namespace.as_str(), kind) {
                        // Papercut is already running on both links.
                        (RECEIVER, "GET_STATUS") => {
                            reply(&mut tls, RECEIVER_ID, RECEIVER, app.clone())
                        }
                        (MEDIA, "LOAD") => reply(
                            &mut tls,
                            "t1",
                            MEDIA,
                            json!({
                            "type": "MEDIA_STATUS", "requestId": payload["requestId"],
                            "status": [{"mediaSessionId": 1, "playerState": "PLAYING",
                                "currentTime": 0.0, "media": {"duration": 100.0}}]}),
                        ),
                        (MEDIA, "GET_STATUS") if link == 1 && playing => reply(
                            &mut tls,
                            "t1",
                            MEDIA,
                            json!({
                            "type": "MEDIA_STATUS", "status": [{"mediaSessionId": 1,
                                "playerState": "PLAYING", "currentTime": 4.0,
                                "media": {"duration": 100.0}}]}),
                        ),
                        _ => {}
                    }
                }
            }
        }
        counts
    });
    (address, device)
}

/// Loads a ten-chunk book on a `dropping_device` and returns what it counted.
///
/// Example: `load_across_a_drop("window", true)` → `[[1, 1], [0, 1]]`.
fn load_across_a_drop(drop_on: &'static str, playing: bool) -> [[usize; 2]; 2] {
    let (address, device) = dropping_device(drop_on, playing);
    let session = Session::start(address, "CC1AD845", || {}).unwrap();
    let chunks = (0..10)
        .map(|i| crate::cast::reader::Chunk {
            start_sec: f64::from(i) * 2.0,
            duration_sec: 2.0,
            text: format!("Chunk {i}"),
        })
        .collect();
    session.set_reader(chunks).unwrap();
    session
        .load("http://127.0.0.1:1/a.wav".into(), "Book".into(), 0.0)
        .unwrap();
    device.join().unwrap()
}

#[test]
fn resends_the_text_window_after_the_link_drops_with_it_in_flight() {
    // The answered LOAD must not go out again: it would restart the audio.
    assert_eq!(load_across_a_drop("window", true), [[1, 1], [0, 1]]);
}

#[test]
fn resends_a_load_the_device_never_answered() {
    // The reply was lost (the TV is playing), or the LOAD itself was (it is idle).
    for playing in [true, false] {
        assert_eq!(load_across_a_drop("LOAD", playing), [[1, 0], [1, 1]]);
    }
}

/// A TV that takes the section it is offered: answers a `LOAD`, downloads what
/// `hold` names, reports it playing at 90 s of a 30-second-in section, then drops the
/// link. On the next link it still plays; after a `SEEK` it reports the section
/// finished at 50 s, and hangs up at the `LOAD` that follows. Returns what it got.
fn holding_device(config: Arc<ServerConfig>, listener: TcpListener) -> Vec<Value> {
    let mut seen = Vec::new();
    let mut held = Value::Null;
    for link in 0..2 {
        let (socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut tls = StreamOwned::new(ServerConnection::new(config.clone()).unwrap(), socket);
        let (mut buffer, mut chunk) = (Vec::new(), [0u8; 4096]);
        'link: loop {
            let read = match tls.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(read) => read,
            };
            buffer.extend_from_slice(&chunk[..read]);
            while let Some(message) = wire::take_frame(&mut buffer).unwrap() {
                let payload: Value = serde_json::from_str(&message.payload).unwrap();
                let kind = payload["type"].as_str().unwrap().to_string();
                seen.push(payload.clone());
                let media = |id: i64, player: &str, idle: Value, at: f64, media: &Value| {
                    Some((
                        "t1",
                        MEDIA,
                        json!({"type": "MEDIA_STATUS", "requestId": payload["requestId"],
                            "status": [{"mediaSessionId": id, "playerState": player,
                                "idleReason": idle, "currentTime": at, "media": media}]}),
                    ))
                };
                let reply = match (message.namespace.as_str(), kind.as_str()) {
                    (RECEIVER, "GET_STATUS") => Some((
                        RECEIVER_ID,
                        RECEIVER,
                        json!({"type": "RECEIVER_STATUS", "status": {"applications": [{
                            "appId": "CC1AD845", "sessionId": "s1", "transportId": "t1",
                            "namespaces": [{"name": MEDIA}, {"name": READER}]}]}}),
                    )),
                    (MEDIA, "LOAD") if link == 1 => return seen,
                    (MEDIA, "LOAD") => media(1, "PLAYING", Value::Null, 0.0, &payload["media"]),
                    (READER, "hold") => {
                        for (key, kind) in [("audio", "audio/ogg"), ("text", "application/json")] {
                            let body = fetch(payload[key].as_str().unwrap());
                            assert!(String::from_utf8_lossy(&body).contains(kind));
                        }
                        held = json!({"duration": 50.0, "customData": {"id": payload["id"],
                            "offset": 30.0, "duration": payload["duration"],
                            "hold": payload["hold"]}});
                        media(2, "PLAYING", Value::Null, 60.0, &held)
                    }
                    (MEDIA, "GET_STATUS") if link == 1 => {
                        media(2, "PLAYING", Value::Null, 60.0, &held)
                    }
                    (MEDIA, "SEEK") if held.is_null() => None,
                    (MEDIA, "SEEK") if link == 0 => break 'link,
                    (MEDIA, "SEEK") => media(2, "IDLE", json!("FINISHED"), 0.0, &held),
                    _ => None,
                };
                if let Some((source, namespace, payload)) = reply {
                    let frame = wire::encode(&CastMessage {
                        source: source.into(),
                        destination: SENDER.into(),
                        namespace: namespace.into(),
                        payload: payload.to_string(),
                    });
                    tls.write_all(&frame.unwrap()).unwrap();
                }
            }
        }
    }
    seen
}

#[test]
fn hands_the_tv_a_section_and_streams_on_where_it_ends() {
    let track = Track {
        wav: std::env::temp_dir().join(format!("papercut-held-{}.wav", std::process::id())),
        ..track()
    };
    // Two seconds of silence stand in for the 200-second book.
    let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    wav.extend(24_000u32.to_le_bytes());
    wav.extend(48_000u32.to_le_bytes());
    wav.extend([2, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend(96_000u32.to_le_bytes());
    wav.resize(44 + 96_000, 0);
    std::fs::write(&track.wav, wav).unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let config = Arc::new(server_config());
    let device = thread::spawn(move || holding_device(config, listener));
    let session = Session::start(address, "CC1AD845", || {}).unwrap();
    let chunks = (0..100)
        .map(|i| crate::cast::reader::Chunk {
            start_sec: f64::from(i) * 2.0,
            duration_sec: 2.0,
            text: format!("Chunk {i}"),
        })
        .collect();
    session.set_reader(chunks).unwrap();
    session.set_track(Some(track.clone()));
    session
        .load(track.url.clone(), track.title.clone(), 0.0)
        .unwrap();
    // Before the TV answered the LOAD: sent after it.
    session.seek(5.0).unwrap();
    let held = wait_for(&session, |s| s.held);
    assert!(!held.sending);
    assert!(
        (90.0..95.0).contains(&held.current_time),
        "in the book, not the section: {held:?}"
    );
    assert_eq!(held.duration, 200.0);
    // This SEEK makes the TV drop the link; the session comes back to it.
    session.seek(40.0).unwrap();
    wait_for(&session, |s| !s.connected);
    wait_for(&session, |s| s.connected && s.is_playing);
    assert!(
        session.attach(&track),
        "the same book is still held: nothing to load"
    );
    session.seek(70.0).unwrap();
    let seen = device.join().unwrap();
    session.stop().unwrap();
    std::fs::remove_file(&track.wav).unwrap();
    let all = |kind: &str| -> Vec<&Value> { seen.iter().filter(|m| m["type"] == kind).collect() };
    let seeks: Vec<_> = all("SEEK")
        .iter()
        .map(|m| m["currentTime"].clone())
        .collect();
    assert_eq!(seeks, [5.0, 10.0, 40.0], "on the loaded audio's clock");
    let loads: Vec<_> = all("LOAD")
        .iter()
        .map(|m| m["currentTime"].clone())
        .collect();
    assert_eq!(loads, [0.0, 80.0], "streams on from the section's end");
    assert_eq!(all("hold").len(), 1);
}

#[test]
fn rejoining_is_connected_once_the_tv_reports_its_media() {
    let playing = json!({"status": [{"mediaSessionId": 1, "playerState": "PLAYING"}]});
    for status in [json!({"status": []}), playing] {
        let mut state = Shared {
            transport: Some("t1".into()),
            rejoining: true,
            ..Shared::default()
        };
        assert!(!snapshot(&state, Instant::now()).connected);
        apply_media_status(&mut state, &status, Instant::now());
        let out = snapshot(&state, Instant::now());
        assert_eq!((out.connected, out.error), (true, None));
    }
}

#[test]
fn rejoining_never_opens_papercut_on_the_tv() {
    let (address, _answered, device) = fake_device();
    let session = Session::rejoin(address, "CC1AD845", || {}).unwrap();
    wait_for(&session, |s| s.error.is_some());
    drop(session);
    let (seen, _) = device.join().unwrap();
    assert!(!seen.iter().any(|m| m.payload.contains("LAUNCH")));
}
