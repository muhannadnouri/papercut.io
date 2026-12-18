//! Cancellation owns the socket; restore admission is atomic with cancellation.
use std::io;
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::lan::interfaces::{still_available, LanInterface};
use tauri::{AppHandle, Runtime};

#[derive(Default)]
pub(super) struct TransferControl {
    pub cancelled: AtomicBool,
    inner: Mutex<ControlState>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum CancellationOutcome {
    Cancelled,
    RestoreInProgress,
    TerminalOutcome,
    StateUnavailable,
}

#[derive(Default)]
struct ControlState {
    socket: Option<TcpStream>,
    protocol: Option<Arc<super::v4::Session>>,
    importing: bool,
    reason: Option<&'static str>,
}

impl TransferControl {
    pub fn cancel(&self, reason: &'static str) -> CancellationOutcome {
        let Ok(mut inner) = self.inner.lock() else {
            return CancellationOutcome::StateUnavailable;
        };
        let has_terminal_outcome = inner.protocol.as_ref().is_some_and(|protocol| {
            let _ = protocol.cancel();
            protocol.phase().is_ok_and(|phase| {
                matches!(
                    phase,
                    super::v4::Phase::Complete
                        | super::v4::Phase::Failed
                        | super::v4::Phase::Expired
                        | super::v4::Phase::OutcomeUnknown
                )
            })
        });
        if let Some(socket) = inner.socket.take() {
            let _ = socket.shutdown(Shutdown::Both);
        }
        if inner.importing {
            return CancellationOutcome::RestoreInProgress;
        }
        if has_terminal_outcome {
            return CancellationOutcome::TerminalOutcome;
        }
        if !self.cancelled.swap(true, Ordering::AcqRel) {
            inner.reason = Some(reason);
        }
        CancellationOutcome::Cancelled
    }

    pub fn reason(&self) -> &'static str {
        self.inner
            .lock()
            .ok()
            .and_then(|s| s.reason)
            .unwrap_or("cancelled")
    }

    pub fn check(&self) -> io::Result<()> {
        if self.cancelled.load(Ordering::Acquire) {
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Library transfer cancelled",
            ))
        } else {
            Ok(())
        }
    }

    pub fn track(&self, socket: &TcpStream) -> io::Result<()> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| io::Error::other("Transfer state unavailable"))?;
        self.check()?;
        inner.socket = Some(socket.try_clone()?);
        Ok(())
    }

    pub fn clear_socket(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.socket = None;
        }
    }

    pub fn install(&self, protocol: Arc<super::v4::Session>) -> io::Result<()> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| io::Error::other("Transfer state unavailable"))?;
        self.check()?;
        inner.protocol = Some(protocol);
        Ok(())
    }

    pub fn protocol(&self) -> Option<Arc<super::v4::Session>> {
        self.inner.lock().ok()?.protocol.clone()
    }

    pub fn release(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            if let Some(socket) = inner.socket.take() {
                let _ = socket.shutdown(Shutdown::Both);
            }
            if let Some(protocol) = inner.protocol.take() {
                let _ = protocol.cancel();
            }
        }
    }

    pub fn begin_import(&self) -> io::Result<()> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| io::Error::other("Transfer state unavailable"))?;
        self.check()?;
        if let Some(protocol) = &inner.protocol {
            protocol
                .admit_import()
                .map_err(|_| io::Error::other("Restore admission denied"))?;
        }
        inner.importing = true;
        Ok(())
    }
}

pub(super) struct NetworkWatch {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl NetworkWatch {
    /// Pin a connection generation before the worker opens sockets. Interface
    /// addresses can be reused after a switch, including during manual pairing.
    pub fn start<R: Runtime>(
        app: &AppHandle<R>,
        control: Arc<TransferControl>,
        network: LanInterface,
    ) -> Self {
        let active_connection = watch_connection_identity(app, &network.name);
        Self::observe(control, move || {
            still_available(&network) && active_connection.as_ref().is_none_or(|active| active())
        })
    }

    fn observe(
        control: Arc<TransferControl>,
        mut available: impl FnMut() -> bool + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let thread = thread::spawn(move || {
            while !done.load(Ordering::Acquire) && control.check().is_ok() {
                if !available() {
                    control.cancel("network-changed");
                    break;
                }
                thread::sleep(Duration::from_millis(250));
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

type ConnectionIdentityCheck = Box<dyn Fn() -> bool + Send>;

#[cfg(target_os = "android")]
fn watch_connection_identity<R: Runtime>(
    app: &AppHandle<R>,
    interface: &str,
) -> Option<ConnectionIdentityCheck> {
    #[derive(serde::Deserialize)]
    struct NetworkIdentity {
        identity: Option<String>,
    }
    let app = app.clone();
    let interface = interface.to_owned();
    let read = move || {
        tauri_plugin_library_transfer::discovery_call::<R, NetworkIdentity>(
            &app,
            "networkIdentity",
            serde_json::json!({ "interfaceName": interface }),
        )
        .ok()
        .and_then(|response| response.identity)
    };
    let initial = read()?;
    Some(Box::new(move || read().as_ref() == Some(&initial)))
}

/// NetworkManager gives each activation its own object. Pin the daemon's bus
/// owner as well so a restart cannot make a reused object path look unchanged.
/// The root path `/` is NetworkManager's sentinel for no active connection.
#[cfg(target_os = "linux")]
fn watch_connection_identity<R: Runtime>(
    _app: &AppHandle<R>,
    interface: &str,
) -> Option<ConnectionIdentityCheck> {
    use dbus::blocking::{stdintf::org_freedesktop_dbus::Properties, Connection};
    const MANAGER: &str = "org.freedesktop.NetworkManager";
    const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
    let timeout = Duration::from_millis(150);
    let bus = Connection::new_system().ok()?;
    let (owner,): (String,) = bus
        .with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", timeout)
        .method_call("org.freedesktop.DBus", "GetNameOwner", (MANAGER,))
        .ok()?;
    let (device,): (dbus::Path<'static>,) = bus
        .with_proxy(owner.as_str(), "/org/freedesktop/NetworkManager", timeout)
        .method_call(MANAGER, "GetDeviceByIpIface", (interface,))
        .ok()?;
    let read = move || {
        bus.with_proxy(owner.as_str(), device.clone(), timeout)
            .get::<dbus::Path<'static>>(DEVICE, "ActiveConnection")
            .ok()
    };
    let initial = read().filter(|path| *path != "/")?;
    Some(Box::new(move || read().as_ref() == Some(&initial)))
}

// shortcut: address checks cover platforms without a selected-network identity source.
#[cfg(not(any(target_os = "android", target_os = "linux")))]
fn watch_connection_identity<R: Runtime>(
    _app: &AppHandle<R>,
    _interface: &str,
) -> Option<ConnectionIdentityCheck> {
    None
}

impl Drop for NetworkWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;
    use std::sync::Barrier;
    use std::time::Instant;

    #[test]
    fn cancellation_interrupts_blocked_io_and_cannot_cross_restore_admission() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (_server, _) = listener.accept().unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let control = Arc::new(TransferControl::default());
        control.track(&client).unwrap();
        let barrier = Arc::new(Barrier::new(2));
        let started = barrier.clone();
        let reader = thread::spawn(move || {
            started.wait();
            client.read(&mut [0])
        });
        barrier.wait();
        let now = Instant::now();
        assert_eq!(control.cancel("cancelled"), CancellationOutcome::Cancelled);
        assert!(matches!(reader.join().unwrap(), Ok(0) | Err(_)));
        assert!(now.elapsed() < Duration::from_secs(2));
        assert!(control.begin_import().is_err());
        let restoring = TransferControl::default();
        restoring.begin_import().unwrap();
        assert_eq!(
            restoring.cancel("backgrounded"),
            CancellationOutcome::RestoreInProgress
        );
        assert!(restoring.check().is_ok());
    }

    #[test]
    fn losing_the_selected_network_cancels_only_its_owned_session() {
        let old = Arc::new(TransferControl::default());
        let next = TransferControl::default();
        let watcher = NetworkWatch::observe(old.clone(), || false);
        let deadline = Instant::now() + Duration::from_secs(2);
        while old.check().is_ok() && Instant::now() < deadline {
            thread::yield_now();
        }
        drop(watcher);
        assert!(old.check().is_err());
        assert_eq!(old.reason(), "network-changed");
        assert!(next.check().is_ok());
    }
}
