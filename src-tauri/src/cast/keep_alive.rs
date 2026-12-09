//! Android keeps casting alive with the screen off through the cast plugin's
//! foreground service (`tauri-plugin-cast`). This follows the session: wanted
//! from `cast_connect`, released when that session's worker ends, whatever ended
//! it. A newer session's hold wins over an older session's late release.
//!
//! Plugin calls block on the Android main thread, so they run on a short-lived
//! thread (`apply`), never in a command; `wanted` is only held for a moment.
use std::sync::{Mutex, MutexGuard};
pub use tauri_plugin_cast::Notice;

// Desktop and iOS only hold and release; `apply` runs on Android (and in tests).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Default)]
pub struct KeepAlive {
    /// The latest hold's generation and its notice (`None` once released).
    wanted: Mutex<(u64, Option<Notice>)>,
    /// What the plugin was last told, with its generation, so a new session always
    /// (re)starts the service, even with the same text: the old one may have been
    /// stopped by its notification's Stop or by Android meanwhile. Also serializes
    /// `apply` calls.
    shown: Mutex<(u64, Option<Notice>)>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl KeepAlive {
    /// Wants the service with `notice`; returns the generation to release later.
    /// Example: `let id = keep.hold(notice); … keep.release(id);`
    pub fn hold(&self, notice: Notice) -> u64 {
        let mut wanted = lock(&self.wanted);
        wanted.0 += 1;
        wanted.1 = Some(notice);
        wanted.0
    }

    /// Stops wanting the service, unless a newer hold replaced `generation`.
    pub fn release(&self, generation: u64) {
        let mut wanted = lock(&self.wanted);
        if wanted.0 == generation {
            wanted.1 = None;
        }
    }

    /// Brings the plugin in line with what is wanted: `show(Some(notice))` starts
    /// or refreshes the service, `show(None)` stops it. A failed call is retried
    /// by the next `apply`.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn apply(&self, show: impl FnOnce(Option<&Notice>) -> Result<(), String>) {
        let mut shown = lock(&self.shown);
        let wanted = lock(&self.wanted).clone();
        // A released generation and "nothing shown" are the same state.
        if *shown == wanted || (shown.1.is_none() && wanted.1.is_none()) {
            return;
        }
        match show(wanted.1.as_ref()) {
            Ok(()) => *shown = wanted,
            Err(err) => log::warn!("Cast keep-alive unavailable: {err}"),
        }
    }

    /// `apply` with the Android plugin, on its own thread. Nothing to do elsewhere.
    pub fn sync<R: tauri::Runtime>(self: &std::sync::Arc<Self>, app: &tauri::AppHandle<R>) {
        #[cfg(target_os = "android")]
        {
            let (keep, app) = (self.clone(), app.clone());
            std::thread::spawn(move || {
                keep.apply(|notice| match notice {
                    Some(notice) => tauri_plugin_cast::start(&app, notice),
                    None => tauri_plugin_cast::stop(&app),
                })
            });
        }
        #[cfg(not(target_os = "android"))]
        let _ = app;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(device: &str) -> Notice {
        Notice {
            title: format!("Casting to {device}"),
            stop: "Stop".into(),
            channel: "Casting".into(),
        }
    }
    /// Runs `apply` and returns what it asked the plugin to show, if anything.
    fn applied(keep: &KeepAlive) -> Option<Option<String>> {
        let mut call = None;
        keep.apply(|n| {
            call = Some(n.map(|n| n.title.clone()));
            Ok(())
        });
        call
    }

    #[test]
    fn follows_the_newest_session_and_ignores_a_late_release() {
        let keep = KeepAlive::default();
        let first = keep.hold(notice("Den"));
        assert_eq!(applied(&keep), Some(Some("Casting to Den".into())));
        assert_eq!(applied(&keep), None, "nothing changed");
        let second = keep.hold(notice("Kitchen"));
        keep.release(first);
        assert_eq!(applied(&keep), Some(Some("Casting to Kitchen".into())));
        keep.release(second);
        assert_eq!(applied(&keep), Some(None));
    }

    #[test]
    fn a_new_session_restarts_the_service_even_with_the_same_text() {
        let keep = KeepAlive::default();
        let first = keep.hold(notice("Den"));
        applied(&keep);
        // Stop in the notification: the service ended itself; reconnect before the
        // release is applied.
        keep.release(first);
        keep.hold(notice("Den"));
        assert_eq!(applied(&keep), Some(Some("Casting to Den".into())));
    }

    #[test]
    fn retries_after_a_refused_start() {
        let keep = KeepAlive::default();
        keep.hold(notice("Den"));
        keep.apply(|_| Err("background start not allowed".into()));
        assert_eq!(applied(&keep), Some(Some("Casting to Den".into())));
    }
}
