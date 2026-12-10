//! Cast v2 sender: one TLS connection to a Cast device, driven by one worker thread.
//!
//! Flow (see "Data Flow" in `docs/chromecast-casting.md`):
//!
//! 1. TLS to port 8009, `CONNECT` to `receiver-0`, `GET_STATUS`.
//! 2. If the receiver app is not running, `LAUNCH` it; wait for a `RECEIVER_STATUS`
//!    that lists it, then `CONNECT` to its `transportId`.
//! 3. Send any queued `LOAD`; from then on media commands go to the app.
//! 4. Every message updates `Shared`, which `snapshot` maps to the frontend's
//!    `NativeAudioState` shape so the player polls it like native mobile audio.
//! 5. The worker sends the TV its text itself (`reader::Book`): the first window
//!    once our `LOAD` is answered, one per `need`, and the current one again when
//!    the look changes. No JavaScript is involved, so a paused WebView (Android
//!    with the screen off) cannot starve the TV of text.
//!
//! 6. Meanwhile `hold` hands the TV a section of the book to keep in memory. From
//!    then on it needs neither this app nor its media server.
//!
//! A dropped connection is retried a few times (for as long as it takes while the
//! TV holds a section); the app keeps running on the
//! device, so a reconnect finds it again in step 2 and resumes without reloading.
//! Commands are queued on a channel and executed by the worker in order.
mod hold;

use self::hold::Holder;
use super::reader::{Book, Chunk, Look};
use super::wire::{self, CastMessage};
use crate::lan::tls::SignatureOnlyVerifier;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, StreamOwned};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
const HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
const MEDIA: &str = "urn:x-cast:com.google.cast.media";
/// The Papercut reader namespace; the receiver advertises it once its page loads.
pub const READER: &str = "urn:x-cast:io.papercut.reader";
const SENDER: &str = "sender-papercut";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Short so the worker also services its command queue while waiting for input.
const POLL: Duration = Duration::from_millis(100);
const PING_EVERY: Duration = Duration::from_secs(5);
/// Devices answer pings within a second; three missed pings mean the link is gone.
const SILENCE_LIMIT: Duration = Duration::from_secs(15);
const RECONNECTS: u32 = 3;
/// Wait before reconnect attempt `n` is `n × BACKOFF`.
const BACKOFF: Duration = if cfg!(test) {
    Duration::from_millis(20)
} else {
    Duration::from_secs(1)
};

/// Commands the worker runs in order. Media commands are dropped by the device if
/// they arrive before a `LOAD` finished; callers check `snapshot` first.
#[derive(Debug)]
enum Command {
    Load {
        url: String,
        title: String,
        start: f64,
        /// Starts paused if not.
        play: bool,
        rate: f64,
        /// `media.customData` (see `Media`), when the book's text is known.
        info: Option<Value>,
    },
    Play,
    Pause,
    Seek(f64),
    Rate(f64),
    /// Stops the receiver app on the TV, then closes the connection.
    Stop,
}

/// Everything learned from the device, plus the error that ended the session.
#[derive(Debug, Default)]
struct Shared {
    transport: Option<String>,
    app_session: Option<String>,
    reader: bool,
    media_session: Option<i64>,
    /// A `LOAD` waiting for the app to come up, or sent and not yet answered.
    loading: bool,
    /// Our `LOAD` while it waits for the device's reply: `Some(0)` queued, then
    /// `Some(requestId)` once sent. The reply echoes that id and names our media
    /// session; until it arrives, session ids are not judged (see
    /// `apply_media_status`). Separate from `loading`, which other statuses clear.
    own_load: Option<u64>,
    player: Option<Player>,
    /// Which part of which book the TV has loaded; see `Media`.
    media: Option<Media>,
    /// The audiobook being cast, for `hold` and for seeks outside a held section.
    track: Option<Track>,
    /// Bumped by every `load`, so `hold` starts over.
    loads: u64,
    /// The token of the last section `hold` offered the TV.
    offered: String,
    /// The stream is taking over from a held section; the book goes on unseen.
    resuming: bool,
    /// Joining a TV that may be playing already (`Session::rejoin`, or after the link
    /// dropped), and it has not reported its media yet. Not `connected` until then:
    /// Play must know whether to take over (`Session::attach`).
    rejoining: bool,
    /// The book the TV shows for the current playback (`set_reader`).
    book: Option<Book>,
    look: Look,
    /// The TV needs the window at the current position: after our `LOAD` (which
    /// wipes the receiver's text) and after a look change. Sent once the device
    /// has answered the `LOAD` and the receiver accepts reader messages.
    window_due: bool,
    /// Where to seek, in the book, once our `LOAD` is answered: until then the TV's
    /// media session is the one being replaced.
    seek_due: Option<f64>,
    /// The held section the TV has actually played, by its token: it may still fail
    /// while loading.
    confirmed: Option<String>,
    /// How many `MEDIA_STATUS` messages the device sent. The owner QA uses it to
    /// tell a device-confirmed position from the clock `seek` moves at once.
    media_statuses: u64,
    error: Option<String>,
    closed: bool,
}

/// The last `MEDIA_STATUS`, stamped with when it arrived so time can be extrapolated.
#[derive(Debug, Clone)]
struct Player {
    state: String,
    idle_reason: Option<String>,
    current: f64,
    duration: f64,
    rate: f64,
    at: Instant,
}

/// Which part of which book the TV has loaded, from the `media.customData` this app
/// put there. It comes back in every status, so it also tells a returning app what
/// the TV is playing. Example: `{"id":"0987…","offset":6900,"duration":21600,"hold":"9f2c…"}`.
#[derive(Debug, Clone, PartialEq)]
struct Media {
    id: String,
    /// Where the loaded audio starts in the book; 0 unless it is a held section.
    offset: f64,
    /// Where the loaded audio ends in the book, once the TV reports its length.
    end: f64,
    /// The book's length.
    duration: f64,
    /// The TV holds this section in memory: the token it was offered with.
    hold: Option<String>,
}

impl Media {
    /// The section ends before the book does.
    fn more(&self) -> bool {
        self.hold.is_some() && self.end + 1.0 < self.duration
    }
}

/// The audiobook being cast.
#[derive(Debug, Clone)]
pub struct Track {
    /// Names the book on the TV; the same for every cast of it.
    pub id: String,
    pub wav: PathBuf,
    /// Where `wav` is being served, as the `LOAD` needs it.
    pub url: String,
    pub title: String,
    /// The local address the TV can reach.
    pub bind: IpAddr,
}

impl Player {
    /// The position at `now`: the device reports it only on changes.
    fn position(&self, now: Instant) -> f64 {
        let elapsed = now.saturating_duration_since(self.at).as_secs_f64();
        let moved = if self.state == "PLAYING" {
            elapsed * self.rate
        } else {
            0.0
        };
        self.current + moved
    }
}

/// A receiver's request for a text window: either the window starting at chunk
/// `from` (its window is running low), or the window around playback position
/// `at_sec` (a seek left the window; only the sender's full timing table can map
/// a time to a chunk). Exactly one of the two is set.
#[derive(Debug, Clone, PartialEq)]
pub struct Need {
    pub session: String,
    pub from: Option<u32>,
    pub at_sec: Option<f64>,
}

/// What `cast_get_state` returns. The first six fields match the frontend's
/// `NativeAudioState` exactly; the rest are cast-only.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub status: &'static str,
    pub current_time: f64,
    pub duration: f64,
    pub is_playing: bool,
    pub buffering: bool,
    pub rate: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The device runs the app and the media channel is open.
    pub connected: bool,
    /// The session ended without an error: someone pressed Stop (in the app or
    /// in the Android notification). The UI ends casting quietly.
    pub ended: bool,
    /// The TV plays from its own memory, so this app may sleep or leave.
    pub held: bool,
    /// The book is being sent to the TV's memory: this app must stay awake.
    pub sending: bool,
}

/// A live session. Dropping it closes the command channel; the worker notices within
/// `POLL` (or after an in-flight connect attempt) and hangs up without stopping the
/// TV app, so call `stop` first to end playback on the device. The worker is not
/// joined: a connect can block for `CONNECT_TIMEOUT`, too long for a UI command.
pub struct Session {
    commands: Sender<Command>,
    shared: Arc<Mutex<Shared>>,
}

impl Session {
    /// Starts the worker and returns at once; progress and failures show up in
    /// `snapshot`. `app_id` is the receiver to launch, e.g. `"CC1AD845"`.
    /// `on_closed` runs on the worker thread once the session is over for any
    /// reason (stop, drop, error, takeover); Android ends its keep-alive there.
    pub fn start(
        address: SocketAddr,
        app_id: &'static str,
        on_closed: impl FnOnce() + Send + 'static,
    ) -> io::Result<Self> {
        Self::open(address, app_id, true, on_closed)
    }

    /// Like `start`, but only joins an app already on the TV; the session fails if
    /// there is none. For a returning app, which must not wake or take over a TV.
    pub fn rejoin(
        address: SocketAddr,
        app_id: &'static str,
        on_closed: impl FnOnce() + Send + 'static,
    ) -> io::Result<Self> {
        Self::open(address, app_id, false, on_closed)
    }

    fn open(
        address: SocketAddr,
        app_id: &'static str,
        launch: bool,
        on_closed: impl FnOnce() + Send + 'static,
    ) -> io::Result<Self> {
        let (commands, inbox) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared {
            rejoining: !launch,
            ..Shared::default()
        }));
        let worker = shared.clone();
        thread::Builder::new()
            .name("cast-session".into())
            .spawn(move || {
                run(address, app_id, launch, &inbox, &worker);
                on_closed();
            })?;
        Ok(Self { commands, shared })
    }

    /// Queues a media `LOAD` of `url` that starts playing at `start` seconds.
    /// Marks the load as ours, so the media session it creates is not mistaken
    /// for another sender taking over (see `apply_media_status`).
    pub fn load(&self, url: String, title: String, start: f64) -> Result<(), String> {
        let mut state = lock(&self.shared);
        state.loads += 1;
        // Pressing Play, so a pause in what was loaded before does not carry over.
        if let Some(player) = state.player.as_mut().filter(|p| p.state == "PAUSED") {
            player.state = "BUFFERING".into();
        }
        let load = state.prepare_load(url, title, start);
        drop(state);
        self.send(load)
    }
    /// Names the audiobook the next `load` plays, so the TV can hold it. Without
    /// one (`None`) it only streams.
    pub fn set_track(&self, track: Option<Track>) {
        lock(&self.shared).track = track;
    }
    /// Takes charge of what the TV is already playing instead of loading `track`:
    /// true if it holds a section of that book. Call after `set_reader`.
    ///
    /// Example: reopened app, TV at 1:10:05 of the same book → true, nothing reloads.
    pub fn attach(&self, track: &Track) -> bool {
        let mut state = lock(&self.shared);
        let same = state
            .media
            .as_ref()
            .is_some_and(|media| media.id == track.id && media.hold.is_some());
        let alive = state
            .player
            .as_ref()
            .is_some_and(|player| player.state != "IDLE");
        if same && alive && state.error.is_none() {
            state.track = Some(track.clone());
            state.loads += 1;
            // Tells the TV that Papercut is back.
            state.window_due = true;
            return true;
        }
        false
    }
    pub fn play(&self) -> Result<(), String> {
        self.send_media(Command::Play)
    }
    pub fn pause(&self) -> Result<(), String> {
        self.send_media(Command::Pause)
    }
    /// Seeks, and moves the extrapolated clock at once so the desktop highlight
    /// does not jump back while the device takes ~2 s to confirm. Outside a held
    /// section the track is loaded again, at `seconds`. While a `LOAD` waits for its
    /// answer the seek waits too (`Shared::seek_due`).
    pub fn seek(&self, seconds: f64) -> Result<(), String> {
        let mut seconds = finite(seconds)?.max(0.0);
        let mut state = lock(&self.shared);
        let held = state.media.clone().filter(|media| media.hold.is_some());
        if let Some(player) = &mut state.player {
            player.current = seconds;
            player.at = Instant::now();
        }
        if state.own_load.is_some() {
            state.seek_due = Some(seconds);
            return Ok(());
        }
        // Newer than one still waiting to be sent.
        state.seek_due = None;
        if let Some(media) = held {
            if !(media.offset..media.end).contains(&seconds) {
                let track = state.track.clone().ok_or("Cast the audiobook again")?;
                state.loads += 1;
                let load = state.prepare_load(track.url, track.title, seconds);
                drop(state);
                return self.send(load);
            }
            seconds -= media.offset;
        }
        drop(state);
        self.send_media(Command::Seek(seconds))
    }
    /// Playback rate; Cast devices accept 0.5–2.0.
    pub fn set_rate(&self, rate: f64) -> Result<(), String> {
        self.send_media(Command::Rate(finite(rate)?.clamp(0.5, 2.0)))
    }
    /// Hands the worker the book for the next `LOAD`, under a fresh session token
    /// (the receiver adopts it from the first window and ignores older ones).
    /// The first window goes out once that `LOAD` is answered.
    ///
    /// Example: `set_reader(chunks)` then `load(url, title, 12.0)` → the TV shows
    /// the window around 12 s as soon as it starts playing.
    pub fn set_reader(&self, chunks: Vec<Chunk>) -> Result<(), String> {
        let session = super::media_server::random_token().map_err(|e| e.to_string())?;
        lock(&self.shared).book = Some(Book::new(session, chunks)?);
        Ok(())
    }
    /// Changes the TV's theme and background; the current window is resent with
    /// it if media is already loaded.
    pub fn set_look(&self, look: Look) {
        let mut state = lock(&self.shared);
        if state.look != look {
            state.look = look;
            state.window_due |= state.book.is_some() && state.player.is_some();
        }
    }
    /// Stops the app on the TV and ends the session.
    pub fn stop(&self) -> Result<(), String> {
        self.send(Command::Stop)
    }
    pub fn snapshot(&self) -> Snapshot {
        snapshot(&lock(&self.shared), Instant::now())
    }
    /// Test-only: the number of `MEDIA_STATUS` messages received so far.
    ///
    /// Example: read it before `seek(120.0)`; a larger value with the position
    /// near 120 means the device itself reported the seek.
    #[cfg(test)]
    pub fn media_statuses(&self) -> u64 {
        lock(&self.shared).media_statuses
    }
    /// Waits up to `limit` for the worker to hang up, which it does right after
    /// writing the `STOP` that `stop` queued. For app exit, where the process
    /// would otherwise end before the TV hears it. Returns whether it hung up.
    ///
    /// Example: `session.stop()?; session.wait_closed(Duration::from_secs(1));`
    pub fn wait_closed(&self, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        while !lock(&self.shared).closed {
            if Instant::now() >= until {
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
        true
    }
    fn send_media(&self, command: Command) -> Result<(), String> {
        if lock(&self.shared).media_session.is_none() {
            return Err("Nothing is playing on the Cast device".into());
        }
        self.send(command)
    }
    fn send(&self, command: Command) -> Result<(), String> {
        self.commands
            .send(command)
            .map_err(|_| "The Cast session has ended".into())
    }
}

impl Shared {
    /// Marks a `LOAD` of ours as queued and returns it: at `start` seconds, playing
    /// unless the TV is paused, at its current speed.
    fn prepare_load(&mut self, url: String, title: String, start: f64) -> Command {
        self.loading = true;
        self.own_load = Some(0);
        self.window_due = true;
        self.seek_due = None;
        let held = self.media.as_ref().is_some_and(|m| m.hold.is_some());
        // What the TV has now says nothing about the new load.
        self.media = None;
        let (mut play, mut rate) = (true, 1.0);
        if let Some(player) = self.player.as_mut().filter(|_| held) {
            (play, rate) = (player.state != "PAUSED", player.rate);
            // The same book goes on: no jump to 0 while the TV loads it again.
            self.resuming = true;
            player.current = start;
            player.state = "BUFFERING".into();
        }
        Command::Load {
            url,
            title,
            start,
            play,
            rate,
            info: self.track.as_ref().zip(self.book.as_ref()).map(
                |(track, book)| json!({"id": track.id, "offset": 0.0, "duration": book.seconds()}),
            ),
        }
    }
}

fn lock(shared: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn finite(value: f64) -> Result<f64, String> {
    value
        .is_finite()
        .then_some(value)
        .ok_or_else(|| "Invalid Cast value".into())
}

/// Maps device state to the frontend's `NativeAudioState` statuses.
///
/// - `PLAYING` → `playing`, with `current` advanced by wall time × rate (capped at
///   the duration) because the device only reports on changes.
/// - `BUFFERING` → `playing` with `buffering`, as native audio does while it stalls.
/// - `PAUSED` → `idle`. `IDLE` + `FINISHED` → `ended`; `IDLE` + `ERROR` → `error`.
/// - Before the first status: `loading` while a `LOAD` is pending, else `idle`.
fn snapshot(shared: &Shared, now: Instant) -> Snapshot {
    let mut out = Snapshot {
        status: if shared.loading { "loading" } else { "idle" },
        current_time: 0.0,
        duration: 0.0,
        is_playing: false,
        buffering: false,
        rate: 1.0,
        error: shared.error.clone(),
        connected: shared.transport.is_some() && !shared.rejoining && !shared.closed,
        ended: shared.closed && shared.error.is_none(),
        held: shared
            .media
            .as_ref()
            .is_some_and(|m| m.hold.is_some() && m.hold == shared.confirmed),
        sending: false,
    };
    out.sending = !out.held && !shared.closed && !shared.offered.is_empty();
    if let Some(player) = &shared.player {
        out.duration = player.duration;
        out.rate = player.rate;
        out.current_time = player.position(now);
        match (player.state.as_str(), player.idle_reason.as_deref()) {
            ("PLAYING", _) => {
                out.status = "playing";
                out.is_playing = true;
            }
            ("BUFFERING", _) => {
                out.status = "playing";
                out.buffering = true;
            }
            // The held section ended or failed to play; `hold` streams on from here.
            ("IDLE", Some("FINISHED"))
                if shared.track.is_some() && shared.media.as_ref().is_some_and(Media::more) =>
            {
                out.status = "playing";
                out.buffering = true;
            }
            ("IDLE", Some("ERROR"))
                if shared.track.is_some()
                    && shared.media.as_ref().is_some_and(|m| m.hold.is_some()) =>
            {
                out.status = "playing";
                out.buffering = true;
            }
            ("IDLE", Some("FINISHED")) => {
                out.status = "ended";
                out.current_time = player.duration;
            }
            ("IDLE", Some("ERROR")) => {
                out.status = "error";
                out.error
                    .get_or_insert_with(|| "The Cast device could not play the audio".into());
            }
            ("PAUSED", _) => out.status = "idle",
            _ => {}
        }
        if out.duration > 0.0 {
            out.current_time = out.current_time.min(out.duration);
        }
    }
    if out.error.is_some() {
        out.status = "error";
    }
    out
}

/// Why `drive` returned.
enum Exit {
    /// The caller stopped or dropped the session: do not reconnect.
    Done,
    /// The link broke; `heard` says whether the device answered at all first.
    Lost { heard: bool, reason: String },
}

/// Worker body: connect, drive, and reconnect up to `RECONNECTS` times in a row.
/// A connection that delivered at least one message resets the count, so a long
/// session survives occasional Wi-Fi drops while a dead device fails in ~30 s.
/// While the TV holds a section it needs no app, so this keeps trying: the phone may
/// be asleep or away from home for hours.
fn run(
    address: SocketAddr,
    app_id: &str,
    launch: bool,
    commands: &Receiver<Command>,
    shared: &Mutex<Shared>,
) {
    let mut holder = Holder::default();
    let mut failures = 0;
    let mut pending: Option<Command> = None;
    loop {
        let reason = match connect(address) {
            Ok(stream) => match drive(
                stream,
                app_id,
                launch,
                commands,
                shared,
                &mut pending,
                &mut holder,
            ) {
                Exit::Done => break,
                Exit::Lost { heard, reason } => {
                    if heard {
                        failures = 0;
                    }
                    reason
                }
            },
            Err(err) => err.to_string(),
        };
        failures += 1;
        log::warn!("Cast connection lost (attempt {failures}): {reason}");
        {
            let mut state = lock(shared);
            state.transport = None;
            state.reader = false;
            // The link may have dropped with a window in flight, and the receiver
            // only asks for text once it holds one: resend after reconnecting.
            state.window_due = state.book.is_some();
            // Not extrapolated while nothing is heard: the TV may have been paused.
            let frozen = snapshot(&state, Instant::now()).current_time;
            let held = state.media.as_ref().is_some_and(|m| m.hold.is_some());
            state.rejoining = true;
            if let Some(player) = &mut state.player {
                player.current = frozen;
                if player.state == "PLAYING" {
                    player.state = "BUFFERING".into();
                }
            }
            if failures > RECONNECTS && !held {
                state.error = Some("Lost connection to the Cast device".into());
                break;
            }
        }
        // Back off, but keep listening so a dropped session ends promptly.
        match commands.recv_timeout(BACKOFF * failures.min(10)) {
            Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(load @ Command::Load { .. }) => pending = Some(load),
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
        }
    }
    lock(shared).closed = true;
}

type Stream = StreamOwned<ClientConnection, TcpStream>;

/// Opens TLS to the device. Cast certificates chain to Google's private device CA,
/// which senders cannot check without the official SDK, so only handshake
/// signatures are verified (threat model: "A fake Chromecast on the network").
fn connect(address: SocketAddr) -> io::Result<Stream> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(SignatureOnlyVerifier::new(&provider));
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let mut socket = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)?;
    socket.set_read_timeout(Some(CONNECT_TIMEOUT))?;
    socket.set_write_timeout(Some(CONNECT_TIMEOUT))?;
    socket.set_nodelay(true)?;
    let name = ServerName::IpAddress(address.ip().into());
    let mut tls = ClientConnection::new(Arc::new(config), name).map_err(io::Error::other)?;
    // Finish the handshake under the long timeout; afterwards reads poll every `POLL`
    // so the worker can interleave commands and heartbeats.
    while tls.is_handshaking() {
        tls.complete_io(&mut socket)?;
    }
    socket.set_read_timeout(Some(POLL))?;
    Ok(StreamOwned::new(tls, socket))
}

/// One connection's event loop: alternate between the command queue, the
/// heartbeat and reading frames until the session ends or the link breaks.
///
/// `pending` holds a `LOAD` until the device answers it, so one whose link drops
/// first (the `LOAD` or its reply was lost) is sent again after reconnecting.
///
/// Example: `LOAD` sent, link drops, reconnect → `LOAD` again; had the device
/// answered before the drop, only the text window is resent.
fn drive(
    mut stream: Stream,
    app_id: &str,
    launch: bool,
    commands: &Receiver<Command>,
    shared: &Mutex<Shared>,
    pending: &mut Option<Command>,
    holder: &mut Holder,
) -> Exit {
    let mut link = Link {
        stream: &mut stream,
        request: 0,
        launch,
    };
    let lost = |reason: String, heard| Exit::Lost { heard, reason };
    if let Err(err) = link
        .send(RECEIVER_ID, CONNECTION, json!({"type": "CONNECT"}))
        .and_then(|_| link.request(RECEIVER_ID, RECEIVER, json!({"type": "GET_STATUS"})))
    {
        return lost(err.to_string(), false);
    }
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    let mut heard = false;
    let mut launched = false;
    // Request id of `pending` once it was sent on this link.
    let mut sent: Option<u64> = None;
    let mut last_ping = Instant::now();
    let mut last_heard = Instant::now();
    loop {
        loop {
            let command = match commands.try_recv() {
                Ok(command) => command,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Exit::Done,
            };
            if let Command::Load { .. } = command {
                *pending = Some(command);
                sent = None;
                continue;
            }
            match link.command(command, shared) {
                Ok(true) => {}
                Ok(false) => return Exit::Done,
                Err(err) => return lost(err.to_string(), heard),
            }
        }
        if let Err(err) = link.send_due_seek(shared) {
            return lost(err.to_string(), heard);
        }
        let transport = lock(shared).transport.clone();
        match holder.step(&mut link, shared) {
            Ok(None) => {}
            Ok(load) => {
                *pending = load;
                sent = None;
            }
            Err(err) => return lost(err.to_string(), heard),
        }
        if let (Some(transport), Some(load)) =
            (&transport, pending.as_ref().filter(|_| sent.is_none()))
        {
            if let Err(err) = link.request(transport, MEDIA, load_message(load)) {
                return lost(err.to_string(), heard);
            }
            sent = Some(link.request);
            lock(shared).own_load = sent;
        }
        if let Err(err) = link.send_due_window(shared) {
            return lost(err.to_string(), heard);
        }
        if last_ping.elapsed() >= PING_EVERY {
            if let Err(err) = link.send(RECEIVER_ID, HEARTBEAT, json!({"type": "PING"})) {
                return lost(err.to_string(), heard);
            }
            last_ping = Instant::now();
        }
        if last_heard.elapsed() >= SILENCE_LIMIT {
            return lost("no heartbeat from the Cast device".into(), heard);
        }
        match link.stream.read(&mut chunk) {
            Ok(0) => return lost("the Cast device closed the connection".into(), heard),
            Ok(read) => buffer.extend_from_slice(&chunk[..read]),
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                continue
            }
            Err(err) => return lost(err.to_string(), heard),
        }
        loop {
            let message = match wire::take_frame(&mut buffer) {
                Ok(Some(message)) => message,
                Ok(None) => break,
                Err(err) => return lost(err.to_string(), heard),
            };
            heard = true;
            last_heard = Instant::now();
            if let Err(err) = link.handle(&message, app_id, &mut launched, shared) {
                return lost(err.to_string(), heard);
            }
            let state = lock(shared);
            if state.error.is_some() {
                return Exit::Done;
            }
            // Answered, or replaced by a newer `load`: nothing left to resend.
            if sent.is_some() && state.own_load != sent {
                *pending = None;
                sent = None;
            }
        }
    }
}

const RECEIVER_ID: &str = "receiver-0";

/// The write side of one connection plus its request-id counter.
struct Link<'a> {
    stream: &'a mut Stream,
    request: u64,
    /// Open Papercut on the TV if it is not (else only join it).
    launch: bool,
}

impl Link<'_> {
    fn send(&mut self, destination: &str, namespace: &str, payload: Value) -> io::Result<()> {
        self.send_raw(destination, namespace, payload.to_string())
    }

    /// Sends an already serialized payload (reader windows are built as text).
    fn send_raw(&mut self, destination: &str, namespace: &str, payload: String) -> io::Result<()> {
        let frame = wire::encode(&CastMessage {
            source: SENDER.into(),
            destination: destination.into(),
            namespace: namespace.into(),
            payload,
        })?;
        self.stream.write_all(&frame)?;
        self.stream.flush()
    }

    /// Sends the window at the current position when one is due (see
    /// `Shared::window_due`): only after our `LOAD` was answered, so the
    /// receiver's reset on `LOAD` cannot wipe it, and only once the receiver
    /// declared the reader namespace (the device drops unknown namespaces).
    fn send_due_window(&mut self, shared: &Mutex<Shared>) -> io::Result<()> {
        let window = {
            let mut state = lock(shared);
            let ready = state.window_due
                && state.reader
                && !state.loading
                && state.own_load.is_none()
                && state.player.is_some();
            let (Some(transport), Some(book)) = (state.transport.clone(), state.book.as_ref())
            else {
                return Ok(());
            };
            if !ready {
                return Ok(());
            }
            let at = snapshot(&state, Instant::now()).current_time;
            let window = if state.media.as_ref().is_some_and(|m| m.hold.is_some()) {
                Book::look(state.look)
            } else {
                book.window(book.index_at(at), state.look)
            };
            state.window_due = false;
            (transport, window)
        };
        self.send_raw(&window.0, READER, window.1)
    }

    /// Sends the seek that waited for our `LOAD` (see `Shared::seek_due`).
    ///
    /// Example: seek to 20 reloads the stream; seek to 500 before the TV answers →
    /// one `SEEK` to 500 of the new stream.
    fn send_due_seek(&mut self, shared: &Mutex<Shared>) -> io::Result<()> {
        let at = {
            let mut state = lock(shared);
            let ready = state.transport.is_some() && state.media_session.is_some();
            if state.own_load.is_some() || !ready {
                return Ok(());
            }
            let Some(at) = state.seek_due.take() else {
                return Ok(());
            };
            // The answer put the clock at the LOAD's start.
            if let Some(player) = &mut state.player {
                player.current = at;
                player.at = Instant::now();
            }
            at
        };
        let sent = self.command(Command::Seek(at), shared);
        if sent.is_err() {
            // For after the reconnect.
            lock(shared).seek_due.get_or_insert(at);
        }
        sent.map(|_| ())
    }

    /// Sends a message that carries a fresh `requestId`, as receiver and media
    /// requests require (replies echo it; this client matches by type instead).
    fn request(
        &mut self,
        destination: &str,
        namespace: &str,
        mut payload: Value,
    ) -> io::Result<()> {
        self.request += 1;
        payload["requestId"] = self.request.into();
        self.send(destination, namespace, payload)
    }

    /// Runs one queued command. Returns `Ok(false)` once the session should end.
    fn command(&mut self, command: Command, shared: &Mutex<Shared>) -> io::Result<bool> {
        let (transport, media, app_session) = {
            let state = lock(shared);
            (
                state.transport.clone(),
                state.media_session,
                state.app_session.clone(),
            )
        };
        if let Command::Stop = command {
            if let Some(session) = app_session {
                self.request(
                    RECEIVER_ID,
                    RECEIVER,
                    json!({"type": "STOP", "sessionId": session}),
                )?;
            }
            return Ok(false);
        }
        let Some(transport) = transport else {
            // Not connected to the app (yet, or mid-reconnect): a stale media command
            // is worse than a dropped one, the UI re-sends from fresh state.
            return Ok(true);
        };
        let media = |payload: Value| {
            let mut payload = payload;
            payload["mediaSessionId"] = media.into();
            payload
        };
        match command {
            Command::Play => self.request(&transport, MEDIA, media(json!({"type": "PLAY"})))?,
            Command::Pause => self.request(&transport, MEDIA, media(json!({"type": "PAUSE"})))?,
            Command::Seek(at) => self.request(
                &transport,
                MEDIA,
                media(json!({"type": "SEEK", "currentTime": at})),
            )?,
            Command::Rate(rate) => self.request(
                &transport,
                MEDIA,
                media(json!({"type": "SET_PLAYBACK_RATE", "playbackRate": rate})),
            )?,
            Command::Load { .. } | Command::Stop => {}
        }
        Ok(true)
    }

    /// Applies one incoming message to `shared` and answers what needs answering.
    /// Payloads are untrusted: anything unparseable or unexpected is ignored.
    fn handle(
        &mut self,
        message: &CastMessage,
        app_id: &str,
        launched: &mut bool,
        shared: &Mutex<Shared>,
    ) -> io::Result<()> {
        let Ok(payload) = serde_json::from_str::<Value>(&message.payload) else {
            return Ok(());
        };
        let kind = payload["type"].as_str().unwrap_or_default();
        match (message.namespace.as_str(), kind) {
            (HEARTBEAT, "PING") => {
                self.send(&message.source, HEARTBEAT, json!({"type": "PONG"}))?
            }
            (CONNECTION, "CLOSE") if lock(shared).transport.as_deref() == Some(&message.source) => {
                lock(shared).error = Some("The Cast device ended the session".into());
            }
            (RECEIVER, "RECEIVER_STATUS") => {
                let app = parse_app(&payload, app_id);
                let mut state = lock(shared);
                match app {
                    Some(app) => {
                        state.app_session = Some(app.session);
                        state.reader = app.reader;
                        if state.transport.as_deref() != Some(&app.transport) {
                            state.transport = Some(app.transport.clone());
                            drop(state);
                            self.send(&app.transport, CONNECTION, json!({"type": "CONNECT"}))?;
                            self.request(&app.transport, MEDIA, json!({"type": "GET_STATUS"}))?;
                        }
                    }
                    None if !self.launch && state.app_session.is_none() => {
                        state.error = Some("The Cast device is not running Papercut".into());
                    }
                    // Another sender replaced or stopped our app.
                    None if state.app_session.is_some() => {
                        state.error = Some("Another app took over the Cast device".into());
                    }
                    None if !*launched => {
                        drop(state);
                        *launched = true;
                        self.request(
                            RECEIVER_ID,
                            RECEIVER,
                            json!({"type": "LAUNCH", "appId": app_id}),
                        )?;
                    }
                    None => {}
                }
            }
            (RECEIVER, "LAUNCH_ERROR") => {
                // The reason (e.g. NOT_FOUND for an unregistered device, NOT_ALLOWED)
                // is a short device-defined code; keep it for support and debugging.
                let reason: String = payload["reason"]
                    .as_str()
                    .unwrap_or("unknown")
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .take(32)
                    .collect();
                log::warn!("Cast launch failed: {reason}");
                lock(shared).error = Some(format!(
                    "The Cast device could not open Papercut ({reason})"
                ));
            }
            (MEDIA, "MEDIA_STATUS") => {
                apply_media_status(&mut lock(shared), &payload, Instant::now())
            }
            (MEDIA, "LOAD_FAILED" | "LOAD_CANCELLED" | "INVALID_REQUEST") => {
                let mut state = lock(shared);
                state.loading = false;
                state.own_load = None;
                state.seek_due = None;
                if kind != "INVALID_REQUEST" {
                    state.error = Some("The Cast device could not load the audiobook".into());
                }
            }
            (READER, "need") => {
                if let Some(need) = parse_need(&payload) {
                    let window = {
                        let state = lock(shared);
                        state
                            .book
                            .as_ref()
                            .filter(|book| book.session == need.session)
                            .map(|book| {
                                let from = need.from.map_or_else(
                                    || book.index_at(need.at_sec.unwrap_or(0.0)),
                                    |from| from as usize,
                                );
                                book.window(from, state.look)
                            })
                    };
                    if let Some(window) = window {
                        self.send_raw(&message.source, READER, window)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// The parts of our app's entry in a `RECEIVER_STATUS`.
#[derive(Debug, PartialEq)]
struct App {
    transport: String,
    session: String,
    reader: bool,
}

/// Finds `app_id` in `status.applications`. Example entry:
/// `{"appId":"CC1AD845","sessionId":"…","transportId":"…","namespaces":[{"name":"…"}]}`.
fn parse_app(payload: &Value, app_id: &str) -> Option<App> {
    let app = payload["status"]["applications"]
        .as_array()?
        .iter()
        .find(|app| app["appId"] == app_id)?;
    let text = |key: &str| {
        app[key]
            .as_str()
            .filter(|value| !value.is_empty() && value.len() <= 128)
            .map(str::to_string)
    };
    let reader = app["namespaces"]
        .as_array()
        .is_some_and(|names| names.iter().any(|name| name["name"] == READER));
    Some(App {
        transport: text("transportId")?,
        session: text("sessionId")?,
        reader,
    })
}

/// Folds the first entry of a `MEDIA_STATUS` into the player state. Devices send
/// partial updates (duration only with the first `media` object), so missing
/// fields keep their previous value. An empty `status` list means nothing loaded.
///
/// Media session ids only grow on a device. The status that answers our `LOAD`
/// (same `requestId`) names our session. After that, a higher id means another
/// sender (say a second Papercut app) loaded over our audio: that ends our
/// session like a takeover, so this app stops showing and steering someone
/// else's playback. A lower id is a late status for a session already replaced
/// (the device reports the old one as interrupted after a new `LOAD`): ignored.
/// While our `LOAD` waits for its answer, ids are followed but not judged.
/// Example: ours is 7, no `LOAD` of ours pending: 8 → error; 6 → ignored.
fn apply_media_status(state: &mut Shared, payload: &Value, now: Instant) {
    let Some(status) = payload["status"].as_array().and_then(|list| list.first()) else {
        // Back after a dropped link, to a TV that ended the book meanwhile.
        if state.rejoining && state.media_session.is_some() && state.own_load.is_none() {
            state.error = Some("The Cast device stopped playing".into());
        }
        state.rejoining = false;
        return;
    };
    state.rejoining = false;
    let number = |value: &Value| value.as_f64().filter(|n| n.is_finite() && *n >= 0.0);
    state.media_statuses += 1;
    let id = status["mediaSessionId"].as_i64();
    let answers_our_load = state
        .own_load
        .is_some_and(|ours| payload["requestId"].as_u64() == Some(ours));
    if let (Some(id), Some(ours)) = (id, state.media_session) {
        if id < ours {
            return;
        }
    }
    let media = [&status["media"], &status["extendedStatus"]["media"]];
    if let Some(media) = media.into_iter().find(|media| media.is_object()) {
        state.media = parse_media(media);
    }
    if let (Some(id), Some(ours)) = (id, state.media_session) {
        // Swapping to a section it holds, the TV loads by itself. It names the section
        // in the status that ends the stream, before the one with the new id.
        let swapped = state
            .media
            .as_ref()
            .is_some_and(|media| media.hold.as_ref() == Some(&state.offered));
        if id > ours && state.own_load.is_none() && !swapped {
            state.error = Some("Another app took over the Cast device".into());
        }
    }
    let swapping = state.resuming || state.media.as_ref().is_some_and(|m| m.hold.is_some());
    if answers_our_load {
        state.resuming = false;
        state.own_load = None;
    }
    if let Some(id) = id {
        state.media_session = Some(id);
    }
    let previous = state.player.take();
    let mut player_state = status["playerState"].as_str().unwrap_or("IDLE").to_string();
    let offset = state.media.as_ref().map_or(0.0, |media| media.offset);
    // Swapping to or from a held section, the TV reports the old audio interrupted,
    // then buffers at 0 before its real position. The book goes on meanwhile.
    if swapping && player_state == "IDLE" && status["idleReason"] == "INTERRUPTED" {
        player_state = "BUFFERING".into();
    }
    let reported = number(&status["currentTime"])
        .filter(|at| !swapping || *at > 0.0 || player_state != "BUFFERING")
        .filter(|_| !swapping || player_state != "IDLE")
        .map(|at| at + offset);
    // `extendedStatus` describes media still loading.
    if matches!(player_state.as_str(), "PLAYING" | "PAUSED") && status["extendedStatus"].is_null() {
        state.confirmed = state.media.as_ref().and_then(|media| media.hold.clone());
    }
    if player_state != "IDLE" || status["idleReason"].is_string() {
        state.loading = false;
    }
    state.player = Some(Player {
        idle_reason: status["idleReason"].as_str().map(str::to_string),
        current: reported
            .or(previous.as_ref().map(|p| p.position(now)))
            .unwrap_or(0.0),
        duration: state
            .media
            .as_ref()
            .map(|media| media.duration)
            .or(number(&status["media"]["duration"]))
            .or(previous.as_ref().map(|p| p.duration))
            .unwrap_or(0.0),
        rate: number(&status["playbackRate"])
            .filter(|rate| *rate > 0.0)
            .or(previous.as_ref().map(|p| p.rate))
            .unwrap_or(1.0),
        state: player_state,
        at: now,
    });
}

/// The `customData` of a status's `media`, if this app's and sane.
fn parse_media(media: &Value) -> Option<Media> {
    let data = &media["customData"];
    let number = |value: &Value| value.as_f64().filter(|n| n.is_finite() && *n >= 0.0);
    let text = |value: &Value| {
        value
            .as_str()
            .filter(|text| !text.is_empty() && text.len() <= 64)
            .map(str::to_string)
    };
    let offset = number(&data["offset"])?;
    let duration = number(&data["duration"])?;
    Some(Media {
        id: text(&data["id"])?,
        offset,
        end: number(&media["duration"]).map_or(duration, |length| offset + length),
        duration,
        hold: text(&data["hold"]),
    })
}

/// Accepts `{"v":1,"type":"need","session":"…","from":140}` or
/// `{…,"atSec":801.4}` with bounded fields; the frontend checks the session token,
/// Rust only keeps the shape sane.
fn parse_need(payload: &Value) -> Option<Need> {
    if payload["v"] != 1 {
        return None;
    }
    let session = payload["session"].as_str().filter(|s| s.len() <= 64)?;
    let from = payload["from"].as_u64().and_then(|n| u32::try_from(n).ok());
    let at_sec = payload["atSec"]
        .as_f64()
        .filter(|t| t.is_finite() && *t >= 0.0);
    (from.is_some() != at_sec.is_some()).then(|| Need {
        session: session.into(),
        from,
        at_sec,
    })
}

/// Media `LOAD` for the single stitched WAV. `BUFFERED` because the file has a
/// known length; `metadataType` 3 is "music track", which shows title and artist.
fn load_message(load: &Command) -> Value {
    let Command::Load {
        url,
        title,
        start,
        play,
        rate,
        info,
    } = load
    else {
        return Value::Null;
    };
    json!({
        "type": "LOAD",
        "autoplay": play,
        "currentTime": start,
        "playbackRate": rate,
        "media": {
            "contentId": url,
            "contentUrl": url,
            "contentType": "audio/wav",
            "streamType": "BUFFERED",
            "metadata": {"metadataType": 3, "title": title, "artist": "Papercut"},
            "customData": info,
        },
    })
}

#[cfg(test)]
mod tests;
