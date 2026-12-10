//! Chromecast casting: discovery, the Cast v2 client and the LAN media server.
//! Everything casting owns lives under this folder; see `docs/chromecast-casting.md`
//! ("Code Layout And Removal") for the few seams outside it.
pub mod client;
pub mod commands;
pub mod discovery;
pub mod keep_alive;
pub mod media_server;
pub mod reader;
mod section;
mod wire;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// Casting's Tauri state: at most one browse and one session at a time.
///
/// Lock order: `active` may be taken while holding `discovery` (in `cast_connect`
/// via `stop`), never the reverse.
#[derive(Default)]
pub struct CastState {
    discovery: Mutex<Option<discovery::Discovery>>,
    active: Mutex<Option<Active>>,
    /// Android's foreground service, following the session (`keep_alive.rs`).
    keep_alive: Arc<keep_alive::KeepAlive>,
}

/// The current session and the media server that feeds it. The server is created
/// by `cast_load` and dropped with the session, so it never outlives casting.
struct Active {
    address: SocketAddr,
    session: client::Session,
    server: Option<media_server::MediaServer>,
}

impl CastState {
    fn discovery(&self) -> Result<MutexGuard<'_, Option<discovery::Discovery>>, String> {
        self.discovery
            .lock()
            .map_err(|_| "Cast discovery is unavailable".into())
    }

    fn active(&self) -> Result<MutexGuard<'_, Option<Active>>, String> {
        self.active
            .lock()
            .map_err(|_| "Casting is unavailable".into())
    }

    /// The Android notification's Stop: stops the TV and closes the media server,
    /// but keeps the session so the next poll reports it `ended` (no error) and the
    /// UI ends casting quietly once the WebView runs again.
    pub fn end(&self) {
        if let Ok(mut active) = self.active() {
            if let Some(active) = active.as_mut() {
                let _ = active.session.stop();
                active.server = None;
            }
        }
    }

    fn with_session(
        &self,
        run: impl FnOnce(&client::Session) -> Result<(), String>,
    ) -> Result<(), String> {
        run(&self.active()?.as_ref().ok_or("Not casting")?.session)
    }

    /// Ends casting: stops the app on the TV, hangs up and closes the media server.
    /// Returns at once when not casting.
    ///
    /// `wait` bounds how long to wait for the `STOP` to reach the TV. App exit and
    /// app reset (which restarts the app) pass 1 s: otherwise the process can end
    /// before the `STOP` is written, and the TV plays its buffer, then shows a
    /// playback error once the media server is gone. The user's Stop passes
    /// `Duration::ZERO`: the app keeps running, so the worker sends it anyway.
    pub fn stop(&self, wait: Duration) {
        let active = self.active.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(active) = active {
            if active.session.stop().is_ok() {
                active.session.wait_closed(wait);
            }
        }
    }
}
