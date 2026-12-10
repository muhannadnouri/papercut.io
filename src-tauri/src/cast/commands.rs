//! Tauri commands for casting. The webview drives everything through these; it never
//! talks to the Cast device or the media server itself (the app CSP is unchanged).
//!
//! Typical flow from `src/cast/`:
//! `cast_discover_start` → poll `cast_discover_status` → `cast_connect(id)` →
//! `cast_set_reader(chunks)` → `cast_load(track)` → poll `cast_get_state` while
//! `cast_play/pause/seek/set_rate` and `cast_set_look` follow the user →
//! `cast_disconnect`. The session worker answers the TV's text requests itself.
use super::client::{self, Session, Track};
use super::discovery::{self, Discovery};
use super::keep_alive::Notice;
use super::media_server::MediaServer;
use super::reader::{Chunk, Look};
use super::CastState;
use crate::lan::interfaces;
use serde::Deserialize;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::State;

/// The Papercut Custom Web Receiver (Google Cast SDK Developer Console), served from
/// `https://trypapercut.app/cast/receiver/`. Until it is published it only launches on
/// registered test devices; others answer `LAUNCH_ERROR`.
const APP_ID: &str = "5F1799E5";

/// Starts browsing (or keeps the running browse) and returns what it has so far.
#[tauri::command]
pub fn cast_discover_start(
    app: tauri::AppHandle,
    state: State<'_, CastState>,
) -> Result<discovery::Snapshot, String> {
    let mut discovery = state.discovery()?;
    if discovery.is_none() {
        *discovery = Some(Discovery::start(&app)?);
    }
    Ok(discovery
        .as_ref()
        .map(Discovery::snapshot)
        .expect("set above"))
}

#[tauri::command]
pub fn cast_discover_status(
    state: State<'_, CastState>,
) -> Result<Option<discovery::Snapshot>, String> {
    Ok(state.discovery()?.as_ref().map(Discovery::snapshot))
}

#[tauri::command]
pub fn cast_discover_stop(state: State<'_, CastState>) -> Result<(), String> {
    state.discovery()?.take();
    Ok(())
}

/// Connects to a device the running browse found. Ends any current session first
/// (stopping its app on the TV) so only one device ever receives the book.
/// `notice` is the Android notification text, translated by the frontend.
/// With `rejoin` it only joins Papercut already running there (a returning app).
///
/// Example: `invoke('cast_connect', {deviceId, notice: {title: 'Casting to Den',
/// stop: 'Stop', channel: 'Casting'}})`.
#[tauri::command]
pub fn cast_connect<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, CastState>,
    device_id: String,
    notice: Notice,
    rejoin: bool,
) -> Result<(), String> {
    let address = state
        .discovery()?
        .as_ref()
        .and_then(|discovery| discovery.address(&device_id))
        .ok_or("That Cast device is no longer available. Search again.")?;
    state.stop(Duration::ZERO);
    // Android: a foreground service keeps the session running with the screen
    // off, from now until this session's worker ends, however it ends.
    let keep = state.keep_alive.clone();
    let generation = keep.hold(notice);
    keep.sync(&app);
    let on_closed = {
        let (keep, app) = (keep.clone(), app.clone());
        move || {
            keep.release(generation);
            keep.sync(&app);
        }
    };
    let session = if rejoin {
        Session::rejoin(address, APP_ID, on_closed)
    } else {
        Session::start(address, APP_ID, on_closed)
    }
    .map_err(|_| {
        keep.release(generation);
        keep.sync(&app);
        "Could not start casting"
    })?;
    *state.active()? = Some(super::Active {
        address,
        session,
        server: None,
    });
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LoadRequest {
    /// The `audioUrl` from `tts_prepare_native_audiobook_playback` (a `file://` URL).
    audio_url: String,
    title: String,
    start_sec: f64,
    /// Keep the TV playing as it is, if it already holds this audiobook.
    resume: bool,
}

/// Serves the prepared audiobook track to the connected device and loads it.
///
/// The track path comes from the webview, so it is confined to a `playback.wav`
/// inside the audiobooks folder: the media server must never expose another file.
/// The server binds to the local address that routes to the device.
#[tauri::command]
pub fn cast_load(
    app: tauri::AppHandle,
    state: State<'_, CastState>,
    request: LoadRequest,
) -> Result<(), String> {
    let root = crate::native_tts::audiobooks_dir(&app)?;
    let track = confine_track(&root, &request.audio_url)?;
    if !request.start_sec.is_finite() || request.start_sec < 0.0 {
        return Err("Invalid start position".into());
    }
    let title: String = request
        .title
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    let mut active = state.active()?;
    let active = active.as_mut().ok_or("Not casting")?;
    let bind = route_to(active.address).map_err(|_| "No network route to the Cast device")?;
    let server = MediaServer::start(bind, track.clone())
        .map_err(|_| "Could not share the audiobook on the network")?;
    // The audiobook's folder is named by a hash of its identity.
    let id = track
        .parent()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().chars().take(64).collect())
        .ok_or("That audiobook file cannot be cast")?;
    let track = Track {
        id,
        wav: track,
        url: server.url(),
        title,
        bind,
    };
    if request.resume && active.session.attach(&track) {
        // The TV may have been paused.
        active.session.play()?;
    } else {
        let (url, title) = (track.url.clone(), track.title.clone());
        active.session.set_track(Some(track));
        active.session.load(url, title, request.start_sec)?;
    }
    active.server = Some(server);
    Ok(())
}

#[tauri::command]
pub fn cast_play(state: State<'_, CastState>) -> Result<(), String> {
    state.with_session(Session::play)
}

#[tauri::command]
pub fn cast_pause(state: State<'_, CastState>) -> Result<(), String> {
    state.with_session(Session::pause)
}

#[tauri::command]
pub fn cast_seek(state: State<'_, CastState>, seconds: f64) -> Result<(), String> {
    state.with_session(|session| session.seek(seconds))
}

#[tauri::command]
pub fn cast_set_rate(state: State<'_, CastState>, rate: f64) -> Result<(), String> {
    state.with_session(|session| session.set_rate(rate))
}

/// Hands the session the book text for the next `cast_load`, once per load. The
/// worker keeps it and answers the TV's text requests, so a paused WebView
/// (Android, screen off) cannot leave the TV without text. Bounded in `Book::new`.
///
/// Example: `invoke('cast_set_reader', {chunks: [{startSec: 0, durationSec: 2.1, text: 'Hello'}]})`.
#[tauri::command]
pub fn cast_set_reader(state: State<'_, CastState>, chunks: Vec<Chunk>) -> Result<(), String> {
    state.with_session(|session| session.set_reader(chunks))
}

/// Changes the TV's theme and background wave; the current window is resent with it.
#[tauri::command]
pub fn cast_set_look(state: State<'_, CastState>, look: Look) -> Result<(), String> {
    state.with_session(|session| {
        session.set_look(look);
        Ok(())
    })
}

/// The session's state in the `NativeAudioState` shape, or `None` when not casting.
/// A failed session releases its media server here so nothing stays listening.
#[tauri::command]
pub fn cast_get_state(state: State<'_, CastState>) -> Result<Option<client::Snapshot>, String> {
    let mut active = state.active()?;
    let Some(current) = active.as_mut() else {
        return Ok(None);
    };
    let snapshot = current.session.snapshot();
    if snapshot.error.is_some() {
        current.server = None;
    }
    Ok(Some(snapshot))
}

/// Stops playback on the TV and releases the session and media server.
#[tauri::command]
pub fn cast_disconnect(state: State<'_, CastState>) -> Result<(), String> {
    state.stop(Duration::ZERO);
    Ok(())
}

/// Resolves `audio_url` to a real file and accepts it only if it is a file named
/// `playback.wav` under `root` after symlinks are resolved.
///
/// Example: `file:///…/audiobooks/<id>/playback.wav` passes;
/// `file:///…/audiobooks/../secrets.wav` and `…/<id>/chunk-1.wav` do not.
fn confine_track(root: &Path, audio_url: &str) -> Result<PathBuf, String> {
    let refuse = || "That audiobook file cannot be cast".to_string();
    let path = tauri::Url::parse(audio_url)
        .ok()
        .filter(|url| url.scheme() == "file")
        .and_then(|url| url.to_file_path().ok())
        .ok_or_else(refuse)?;
    let root = root.canonicalize().map_err(|_| refuse())?;
    let path = path.canonicalize().map_err(|_| refuse())?;
    let named = path.file_name().is_some_and(|name| name == "playback.wav");
    (named && path.starts_with(&root) && path.is_file())
        .then_some(path)
        .ok_or_else(refuse)
}

/// The local address the OS would use to reach `device`: a connected UDP socket
/// sends nothing but makes the kernel pick the route. Must be a LAN address, so the
/// media server never listens on a VPN or public interface.
fn route_to(device: SocketAddr) -> std::io::Result<IpAddr> {
    let any: IpAddr = match device {
        SocketAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
        SocketAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
    };
    let socket = UdpSocket::bind((any, 0))?;
    socket.connect(device)?;
    let local = socket.local_addr()?.ip();
    if interfaces::local_ip(local) && !local.is_loopback() {
        Ok(local)
    } else {
        Err(std::io::Error::other("route is not on the local network"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::thread::sleep;
    use std::time::Instant;

    #[test]
    fn only_playback_tracks_inside_the_audiobooks_folder_can_be_served() {
        let base = std::env::temp_dir().join(format!("papercut-cast-{}", std::process::id()));
        let root = base.join("audiobooks");
        fs::create_dir_all(root.join("book")).unwrap();
        fs::write(root.join("book/playback.wav"), b"RIFF").unwrap();
        fs::write(root.join("book/chunk-1.wav"), b"RIFF").unwrap();
        fs::write(base.join("playback.wav"), b"RIFF").unwrap();
        let url = |path: &Path| tauri::Url::from_file_path(path).unwrap().to_string();

        let ok = confine_track(&root, &url(&root.join("book/playback.wav"))).unwrap();
        assert!(ok.ends_with("book/playback.wav"));
        for refused in [
            url(&root.join("book/chunk-1.wav")),
            url(&base.join("playback.wav")),
            format!("{}/../../playback.wav", url(&root.join("book"))),
            url(&root.join("missing/playback.wav")),
            "http://192.168.1.2/playback.wav".into(),
            "not a url".into(),
        ] {
            assert!(confine_track(&root, &refused).is_err(), "{refused}");
        }
        #[cfg(unix)]
        {
            fs::create_dir_all(root.join("escape")).unwrap();
            std::os::unix::fs::symlink(base.join("playback.wav"), root.join("escape/playback.wav"))
                .unwrap();
            assert!(confine_track(&root, &url(&root.join("escape/playback.wav"))).is_err());
        }
        fs::remove_dir_all(&base).unwrap();
    }

    /// The first Cast device on the LAN, for the owner tests below; fails after 10 s.
    fn first_device() -> discovery::Device {
        let app = tauri::test::mock_app();
        let discovery = Discovery::start(app.handle()).unwrap();
        let since = Instant::now();
        loop {
            if let Some(device) = discovery.snapshot().devices.first().cloned() {
                println!(
                    "found {} ({}) in {:?}",
                    device.name,
                    device.model,
                    since.elapsed()
                );
                return device;
            }
            assert!(
                since.elapsed() < Duration::from_secs(10),
                "{:?}",
                discovery.snapshot().status
            );
            sleep(Duration::from_millis(100));
        }
    }

    /// Polls `session` every 50 ms until `what` holds and returns that snapshot;
    /// fails after `limit` seconds, naming `label`.
    ///
    /// Example: `wait(&session, "paused", 20, &|s| s.status == "idle")`.
    fn wait(
        session: &Session,
        label: &str,
        limit: u64,
        what: &dyn Fn(&client::Snapshot) -> bool,
    ) -> client::Snapshot {
        let since = Instant::now();
        loop {
            let state = session.snapshot();
            if what(&state) {
                return state;
            }
            assert!(
                since.elapsed() < Duration::from_secs(limit),
                "{label}: {state:?}"
            );
            sleep(Duration::from_millis(50));
        }
    }

    /// Owner smoke of the Papercut receiver: launch, load, and let the session
    /// worker answer the receiver's `need` requests; seek far ahead at 45 s to force
    /// an `atSec` one. Watch the TV: the text must follow the audio throughout.
    /// Chunks use the Stage 1 spike format `{"duration", "chunks": [{i, start, dur, text}]}`.
    ///
    /// `PAPERCUT_CAST_TEST_WAV=… PAPERCUT_CAST_TEST_CHUNKS=… cargo test --lib manual_receiver_smoke -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a registered Cast test device on the LAN"]
    fn manual_receiver_smoke() {
        use serde_json::Value;
        let var =
            |name| PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("set {name}")));
        let wav = var("PAPERCUT_CAST_TEST_WAV");
        let table: Value =
            serde_json::from_slice(&fs::read(var("PAPERCUT_CAST_TEST_CHUNKS")).unwrap()).unwrap();
        let chunks = table["chunks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| Chunk {
                start_sec: c["start"].as_f64().unwrap(),
                duration_sec: c["dur"].as_f64().unwrap(),
                text: c["text"].as_str().unwrap().into(),
            })
            .collect();

        let device = first_device();
        let session = Session::start(device.address, APP_ID, || {}).unwrap();
        let server = MediaServer::start(route_to(device.address).unwrap(), wav).unwrap();
        session.set_reader(chunks).unwrap();
        session
            .load(server.url(), "Papercut receiver smoke".into(), 0.0)
            .unwrap();
        let begin = Instant::now();
        let mut seeked = false;
        while begin.elapsed() < Duration::from_secs(75) {
            let state = session.snapshot();
            if let Some(error) = &state.error {
                panic!("session error: {error}");
            }
            if !seeked && begin.elapsed() > Duration::from_secs(45) {
                println!("{:>5.1}s seeking to 500", begin.elapsed().as_secs_f64());
                session.seek(500.0).unwrap();
                seeked = true;
            }
            sleep(Duration::from_millis(100));
        }
        session.stop().unwrap();
        sleep(Duration::from_secs(1));
        drop(server);
    }

    /// Owner QA of holding: streams a book, waits for the TV to hold it, seeks, hangs up
    /// without stopping it, waits, then rejoins and takes over again. `PAPERCUT_CAST_APP`
    /// joins a receiver page opened some other way (e.g. a local copy of it). Same
    /// inputs as `manual_receiver_smoke`.
    #[test]
    #[ignore = "needs a registered Cast test device on the LAN"]
    fn manual_hold_qa() {
        use serde_json::Value;
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
        let wav = PathBuf::from(var("PAPERCUT_CAST_TEST_WAV"));
        let table: Value =
            serde_json::from_slice(&fs::read(var("PAPERCUT_CAST_TEST_CHUNKS")).unwrap()).unwrap();
        let chunks: Vec<Chunk> = table["chunks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| Chunk {
                start_sec: c["start"].as_f64().unwrap(),
                duration_sec: c["dur"].as_f64().unwrap(),
                text: c["text"].as_str().unwrap().into(),
            })
            .collect();
        let app_id: &'static str =
            std::env::var("PAPERCUT_CAST_APP").map_or(APP_ID, |id| Box::leak(id.into_boxed_str()));
        let device = first_device();
        let since = Instant::now();
        let log = |what: &str, state: &client::Snapshot| {
            println!("{:>6.1}s {what}: {state:?}", since.elapsed().as_secs_f64())
        };
        let bind = route_to(device.address).unwrap();
        let server = MediaServer::start(bind, wav.clone()).unwrap();
        let track = Track {
            id: "qa-book".into(),
            wav,
            url: server.url(),
            title: "Papercut hold QA".into(),
            bind,
        };
        let session = Session::start(device.address, app_id, || {}).unwrap();
        wait(&session, "connected", 30, &|s| s.connected);
        session.set_reader(chunks.clone()).unwrap();
        session.set_track(Some(track.clone()));
        session
            .load(track.url.clone(), track.title.clone(), 600.0)
            .unwrap();
        log(
            "streaming",
            &wait(&session, "playing", 30, &|s| s.is_playing),
        );
        log(
            "held",
            &wait(&session, "held", 180, &|s| s.held && s.is_playing),
        );
        session.seek(900.0).unwrap();
        sleep(Duration::from_secs(5));
        log("seeked to 900", &session.snapshot());
        session.seek(10.0).unwrap();
        sleep(Duration::from_secs(8));
        log("seeked to 10", &session.snapshot());
        log(
            "held again",
            &wait(&session, "held", 180, &|s| s.held && s.is_playing),
        );
        drop(session);
        drop(server);
        sleep(Duration::from_secs(30));
        let session = Session::rejoin(device.address, app_id, || {}).unwrap();
        log(
            "rejoined",
            &wait(&session, "rejoined", 30, &|s| s.held && s.is_playing),
        );
        session.set_reader(chunks).unwrap();
        println!("attached: {}", session.attach(&track));
        session.pause().unwrap();
        log(
            "paused",
            &wait(&session, "paused", 10, &|s| s.status == "idle"),
        );
        drop(session);
    }

    /// Stage 6 QA against a real device, one scenario per run (`PAPERCUT_CAST_QA`):
    /// - `first-audio`: time from connect (after the picker found the device) to
    ///   audio playing, then process memory and CPU over 60 s of casting.
    /// - `controls`: start at 30 s, then seek to 120 s, rate 1.5 and pause, each
    ///   confirmed by the device's media status.
    /// - `end`: start 20 s before the end of the track and wait for `ended`.
    /// - `takeover`: play and report what the session says when another sender
    ///   takes the TV (run the other sender meanwhile).
    /// - `two`: two sessions to one device, like two Papercut apps on a network.
    /// - `quit`: play, then do what the app does on exit (`stop` with a 1 s wait) and end
    ///   the process.
    ///
    /// `PAPERCUT_CAST_QA=end PAPERCUT_CAST_TEST_WAV=… cargo test --lib manual_stage6_qa -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a registered Cast test device on the LAN"]
    fn manual_stage6_qa() {
        let scenario = std::env::var("PAPERCUT_CAST_QA").expect("set PAPERCUT_CAST_QA");
        let wav = PathBuf::from(
            std::env::var("PAPERCUT_CAST_TEST_WAV").expect("set PAPERCUT_CAST_TEST_WAV"),
        );
        let log = |since: Instant, what: String| {
            println!("{:>6.1}s {what}", since.elapsed().as_secs_f64())
        };
        let device = first_device();
        // Like cast_connect + cast_load + cast_play: session, media server, LOAD.
        let start = |at: f64| {
            let tap = Instant::now();
            let session = Session::start(device.address, APP_ID, || {}).unwrap();
            let server =
                MediaServer::start(route_to(device.address).unwrap(), wav.clone()).unwrap();
            wait(&session, "connected", 20, &|s| s.connected);
            log(tap, "connected".into());
            session
                .load(server.url(), "Papercut QA".into(), at)
                .unwrap();
            let state = wait(&session, "playing", 30, &|s| {
                s.status == "playing" && !s.buffering && s.current_time > at
            });
            log(
                tap,
                format!(
                    "audio playing at {:.1}s of {:.1}s",
                    state.current_time, state.duration
                ),
            );
            (session, server)
        };
        let usage = || {
            let status = fs::read_to_string("/proc/self/status").unwrap();
            let rss = status
                .lines()
                .find(|l| l.starts_with("VmRSS"))
                .unwrap()
                .to_string();
            let stat = fs::read_to_string("/proc/self/stat").unwrap();
            let fields: Vec<&str> = stat
                .rsplit(')')
                .next()
                .unwrap()
                .split_whitespace()
                .collect();
            let ticks: u64 =
                fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap();
            (rss, ticks)
        };
        match scenario.as_str() {
            "first-audio" => {
                let (before, _) = usage();
                let (session, _server) = start(0.0);
                let (rss, ticks) = usage();
                let since = Instant::now();
                sleep(Duration::from_secs(60));
                let (rss_after, ticks_after) = usage();
                let cpu =
                    (ticks_after - ticks) as f64 / 100.0 / since.elapsed().as_secs_f64() * 100.0;
                println!("memory before {before}, casting {rss}, after 60 s {rss_after}; CPU {cpu:.2}% of one core");
                println!("final {:?}", session.snapshot());
                session.stop().unwrap();
            }
            "controls" => {
                let (session, _server) = start(30.0);
                let since = Instant::now();
                // `seek` moves the local clock at once; only a status the device
                // sends afterwards proves the device applied it.
                let before = session.media_statuses();
                session.seek(120.0).unwrap();
                wait(&session, "seeked", 20, &|s| {
                    session.media_statuses() > before
                        && s.status == "playing"
                        && !s.buffering
                        && (120.0..130.0).contains(&s.current_time)
                });
                log(since, "seeked to 120 s".into());
                session.set_rate(1.5).unwrap();
                wait(&session, "rate", 20, &|s| s.rate == 1.5);
                log(since, "rate 1.5".into());
                session.pause().unwrap();
                wait(&session, "paused", 20, &|s| s.status == "idle");
                log(since, "paused".into());
                session.stop().unwrap();
            }
            "end" => {
                let (session, _server) = start(0.0);
                let duration = session.snapshot().duration;
                let since = Instant::now();
                session.seek(duration - 20.0).unwrap();
                let state = wait(&session, "ended", 60, &|s| {
                    s.status != "playing" && s.current_time > duration - 25.0
                });
                log(since, format!("after end: {state:?}"));
                sleep(Duration::from_secs(5));
                log(since, format!("5 s later: {:?}", session.snapshot()));
                session.stop().unwrap();
            }
            "takeover" => {
                let (session, _server) = start(0.0);
                let since = Instant::now();
                println!("READY: start the other sender now");
                let state = wait(&session, "takeover noticed", 90, &|s| {
                    s.error.is_some() || !s.connected
                });
                log(since, format!("session after takeover: {state:?}"));
            }
            "two" => {
                let (first, _one) = start(0.0);
                let since = Instant::now();
                let (second, _two) = start(300.0);
                for _ in 0..4 {
                    sleep(Duration::from_secs(3));
                    let (a, b) = (first.snapshot(), second.snapshot());
                    log(
                        since,
                        format!(
                            "first: {} {:.1} conn={} err={:?} | second: {} {:.1} conn={} err={:?}",
                            a.status,
                            a.current_time,
                            a.connected,
                            a.error,
                            b.status,
                            b.current_time,
                            b.connected,
                            b.error
                        ),
                    );
                }
                second.stop().unwrap();
            }
            "quit" => {
                // What the app does on RunEvent::Exit, then the process ends.
                let (session, server) = start(0.0);
                sleep(Duration::from_secs(3));
                let state = CastState::default();
                *state.active.lock().unwrap() = Some(super::super::Active {
                    address: device.address,
                    session,
                    server: Some(server),
                });
                let since = Instant::now();
                state.stop(Duration::from_secs(1));
                log(since, "QUIT: stop returned, exiting".into());
                std::process::exit(0);
            }
            other => panic!("unknown scenario {other}"),
        }
        sleep(Duration::from_secs(1));
    }
}
