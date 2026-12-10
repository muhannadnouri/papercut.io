//! Gives the TV a section of the book to hold in memory, so playback survives this
//! app sleeping, closing or leaving the network (`section.rs`).
//!
//! Flow, one `step` per turn of the worker's loop:
//! 1. The stream plays (`Idle`): encode a section around it in the background.
//! 2. Encoded (`Ready`): serve it and send the TV `hold`. The stream plays on while
//!    the TV downloads, then the TV swaps to its copy by itself (`Offered`).
//! 3. The TV reports the section as its media: done, `Idle` again.
//! 4. An hour into it, if the book goes on past its end, steps 1–3 repeat. A TV has
//!    room for one section, so the stream takes over again before step 2.
//!
//! If the TV cannot hold or play a section, the stream plays on as if there were
//! none, until the next `load`.
use super::super::media_server::{self, MediaServer, SECTION_AUDIO, SECTION_TEXT};
use super::super::section;
use super::{lock, snapshot, Command, Link, Media, Shared, READER};
use serde_json::json;
use std::io;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// How far into a section to send the next one.
const TOP_UP_AFTER: f64 = 3600.0;
/// How long the TV gets to download a section and swap to it.
const OFFER_LIMIT: Duration = Duration::from_secs(180);

/// An encoded section, ready to serve.
struct Encoded {
    start: f64,
    end: f64,
    audio: Vec<u8>,
    text: String,
}

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Encoding(Arc<Job>),
    Ready(Encoded),
    Offered {
        token: String,
        at: Instant,
        _server: MediaServer,
    },
    /// This playback only streams.
    Failed,
}

/// A background encode and its result. The worker tells it to stop by `stop`.
#[derive(Default)]
struct Job {
    stop: AtomicBool,
    result: Mutex<Option<io::Result<Encoded>>>,
}

/// The state of holding, kept across reconnects.
#[derive(Default)]
pub struct Holder {
    phase: Phase,
    /// The `Shared::loads` it belongs to.
    load: u64,
}

impl Drop for Holder {
    fn drop(&mut self) {
        self.reset();
    }
}

impl Holder {
    fn reset(&mut self) {
        if let Phase::Encoding(job) = &self.phase {
            job.stop.store(true, Ordering::Relaxed);
        }
        self.phase = Phase::Idle;
    }

    /// Moves holding along (see the module docs). Returns a `LOAD` the caller must
    /// send: the stream taking over from a held section.
    pub fn step(
        &mut self,
        link: &mut Link<'_>,
        shared: &Mutex<Shared>,
    ) -> io::Result<Option<Command>> {
        let mut state = lock(shared);
        if state.loads != self.load {
            self.reset();
            self.load = state.loads;
            state.offered.clear();
        }
        let (Some(transport), Some(track)) = (state.transport.clone(), state.track.clone()) else {
            return Ok(None);
        };
        let (Some(player), Some(media)) = (state.player.clone(), state.media.clone()) else {
            return Ok(None);
        };
        if state.own_load.is_some() || state.loading || !state.reader || media.id != track.id {
            return Ok(None);
        }
        let held = media.hold.is_some();
        let at = snapshot(&state, Instant::now()).current_time;
        // The section failed to play, or ended before the book: stream from there.
        let ended = player.state == "IDLE" && held;
        if ended {
            let failed = player.idle_reason.as_deref() == Some("ERROR");
            if !failed && !media.more() {
                return Ok(None);
            }
            self.reset();
            if failed {
                self.phase = Phase::Failed;
                state.offered.clear();
            }
            let at = if failed { at } else { media.end };
            return Ok(Some(stream(&mut state, at)));
        }
        if player.state == "IDLE" {
            return Ok(None);
        }
        match &mut self.phase {
            Phase::Failed => {}
            Phase::Idle => {
                let wanted = !held || (media.more() && at > media.offset + TOP_UP_AFTER);
                let Some(book) = state.book.as_ref().filter(|_| wanted) else {
                    return Ok(None);
                };
                let part = book.section(at, section::SECONDS);
                // Not a book it can hold: say, one endless chunk.
                if part.seconds < 1.0 {
                    self.phase = Phase::Failed;
                    return Ok(None);
                }
                state.offered = "encoding".into();
                let job = Arc::new(Job::default());
                self.phase = Phase::Encoding(job.clone());
                thread::Builder::new()
                    .name("cast-section".into())
                    .spawn(move || {
                        let audio =
                            section::encode(&track.wav, part.start, part.seconds, &job.stop);
                        let result = audio.map(|audio| Encoded {
                            start: part.start,
                            end: part.start + part.seconds,
                            audio,
                            text: part.text,
                        });
                        *job.result.lock().unwrap_or_else(|p| p.into_inner()) = Some(result);
                    })?;
            }
            Phase::Encoding(job) => {
                let result = job.result.lock().unwrap_or_else(|p| p.into_inner()).take();
                match result {
                    Some(Ok(encoded)) => self.phase = Phase::Ready(encoded),
                    Some(Err(err)) => self.fail(&mut state, &err.to_string()),
                    None => {}
                }
            }
            Phase::Ready(encoded) => {
                if !(encoded.start..encoded.end).contains(&at) {
                    self.phase = Phase::Idle;
                    return Ok(None);
                }
                if held {
                    // Reloading would start a paused book.
                    return Ok((player.state == "PLAYING").then(|| stream(&mut state, at)));
                }
                let Phase::Ready(encoded) = std::mem::take(&mut self.phase) else {
                    return Ok(None);
                };
                let served = MediaServer::start_section(track.bind, encoded.audio, encoded.text)
                    .and_then(|server| Ok((server, media_server::random_token()?)));
                let (server, token) = match served {
                    Ok(served) => served,
                    Err(err) => {
                        self.fail(&mut state, &err.to_string());
                        return Ok(None);
                    }
                };
                state.offered = token.clone();
                drop(state);
                let message = offer(&token, &media, encoded.start..encoded.end, &server);
                self.phase = Phase::Offered {
                    token,
                    at: Instant::now(),
                    _server: server,
                };
                link.send(&transport, READER, message)?;
            }
            Phase::Offered { token, at, .. } => {
                if media.hold.as_ref() == Some(token) {
                    self.phase = Phase::Idle;
                } else if at.elapsed() > OFFER_LIMIT {
                    self.fail(&mut state, "the TV did not take it");
                }
            }
        }
        Ok(None)
    }

    /// Gives up for this playback.
    fn fail(&mut self, state: &mut Shared, reason: &str) {
        log::warn!("Cast section unavailable: {reason}");
        state.offered.clear();
        self.phase = Phase::Failed;
    }
}

/// A `LOAD` that streams the track again from `at`, replacing a held section.
fn stream(state: &mut Shared, at: f64) -> Command {
    let (url, title) = state
        .track
        .as_ref()
        .map(|track| (track.url.clone(), track.title.clone()))
        .unwrap_or_default();
    state.prepare_load(url, title, at)
}

/// The `hold` message for the receiver page: `part` is where the section is in the book.
fn offer(token: &str, media: &Media, part: Range<f64>, server: &MediaServer) -> serde_json::Value {
    json!({
        "v": 1,
        "type": "hold",
        "hold": token,
        "id": media.id,
        "offset": part.start,
        "length": part.end - part.start,
        "duration": media.duration,
        "audio": server.url_of(SECTION_AUDIO),
        "text": server.url_of(SECTION_TEXT),
    })
}
