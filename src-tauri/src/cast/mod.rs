//! Chromecast casting: discovery, the Cast v2 client and the LAN media server.
//! Everything casting owns lives under this folder; see `docs/chromecast-casting.md`
//! ("Code Layout And Removal") for the few seams outside it.
pub mod client;
pub mod commands;
pub mod discovery;
pub mod media_server;
mod wire;

use std::net::SocketAddr;
use std::sync::{Mutex, MutexGuard};

/// Casting's Tauri state: at most one browse and one session at a time.
///
/// Lock order: `active` may be taken while holding `discovery` (in `cast_connect`
/// via `stop`), never the reverse.
#[derive(Default)]
pub struct CastState {
    discovery: Mutex<Option<discovery::Discovery>>,
    active: Mutex<Option<Active>>,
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

    fn with_session(
        &self,
        run: impl FnOnce(&client::Session) -> Result<(), String>,
    ) -> Result<(), String> {
        run(&self.active()?.as_ref().ok_or("Not casting")?.session)
    }

    /// Ends casting: stops the app on the TV, hangs up and closes the media server.
    /// Also called by app reset so no file stays served while data is erased.
    pub fn stop(&self) {
        let active = self.active.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(active) = active {
            let _ = active.session.stop();
        }
    }

    /// `stop` for app exit: also waits up to a second for the `STOP` to reach
    /// the TV, which otherwise plays its buffer and then shows a playback error
    /// once the media server is gone. Returns at once when not casting.
    pub fn stop_on_exit(&self) {
        let active = self.active.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(active) = active {
            if active.session.stop().is_ok() {
                active
                    .session
                    .wait_closed(std::time::Duration::from_secs(1));
            }
        }
    }
}
