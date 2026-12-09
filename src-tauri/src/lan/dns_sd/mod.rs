//! Optional, bounded system DNS-SD (Avahi, Bonjour, Windows DNS-SD). Discovery is a hint:
//! callers validate every record against their own schema and trust boundary.
//!
//! Flow for a caller: build a [`Config`] for one service type on one interface,
//! open [`System`], call `browse()` (and/or `publish(true)`), then call `poll()`
//! on a worker thread every ~50 ms and fold the returned [`Event`]s into its own
//! state. Every backend bounds peers, addresses, events and TXT size, and fails
//! closed with a [`Status`] instead of growing without limit.
//!
//! Example: library transfer browses and advertises `_papercut-xfer._tcp`;
//! casting only browses `_googlecast._tcp`.
// Android discovery still goes through the library-transfer plugin (casting moves it here
// in its Android stage), so the desktop backend surface is unused on that target.
#![cfg_attr(target_os = "android", allow(dead_code))]
use std::ffi::CStr;

use serde::{Deserialize, Serialize};

#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "macos", target_os = "ios", all(test, unix)))]
mod apple;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(windows, test))]
mod windows;
#[cfg(target_os = "android")]
pub use android::Nsd;

/// The desktop system backend for this platform. Android uses `Nsd` (plugin bridge).
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use apple::Bonjour as System;
#[cfg(target_os = "linux")]
pub use linux::Avahi as System;
#[cfg(windows)]
pub use windows::Windows as System;

pub const PEERS: usize = 64;
pub const ADDRESSES: usize = 8;
pub const EVENTS: usize = 128;
/// Per-record TXT bounds for every backend; callers apply their own field schema.
pub const TXT_ENTRIES: usize = 16;
pub const TXT_BYTES: usize = 1024;

/// Backend lifecycle and failure state. Serialized to the UI by callers, so the
/// variant names are part of the frontend contract (`"denied"`, `"limited"`, ...).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Starting,
    Searching,
    Finished,
    Advertising,
    Idle,
    Unavailable,
    Denied,
    Unsupported,
    Limited,
}

/// One change reported by a backend. `source` distinguishes the resolver that saw
/// a record (IPv4/IPv6 or backend name) so a peer is only dropped once every source
/// has lost it. Deserializable because the Android plugin reports the same shape.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Event {
    Peer {
        name: String,
        source: String,
        addresses: Vec<String>,
        port: u16,
        txt: Vec<Vec<u8>>,
    },
    Lost {
        name: String,
        source: String,
    },
    Ready {
        name: String,
    },
    Error {
        state: Status,
    },
    NetworkChanged,
}

/// A DNS-SD service type such as `_googlecast._tcp`. `'static` keeps every pointer handed
/// to the system APIs valid for as long as any request or callback can use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Service(pub &'static CStr);
impl Service {
    /// The service type as text, e.g. `"_googlecast._tcp"`, for APIs that take Rust or
    /// UTF-16 strings. Service types are ASCII, so the conversion cannot fail in practice.
    pub fn kind(self) -> &'static str {
        self.0.to_str().unwrap_or_default()
    }
}

/// What one backend instance browses and, optionally, advertises.
///
/// `interface_index` must be a real adapter index: every backend refuses `0`
/// ("all interfaces") so discovery never leaks onto VPNs or other networks.
#[derive(Clone)]
pub struct Config {
    pub service: Service,
    pub interface_index: u32,
    /// Local addresses to advertise; only Windows registration needs them explicitly.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    pub addresses: Vec<String>,
    /// Instance name and port to advertise; unused when only browsing.
    pub name: String,
    pub port: u16,
    /// TXT key/value pairs to advertise; unused when only browsing.
    pub txt: Vec<(String, String)>,
}
impl Config {
    /// TXT pairs as DNS-SD `key=value` byte strings, e.g. `("m", "push")` → `b"m=push"`.
    fn txt_records(&self) -> Vec<Vec<u8>> {
        self.txt
            .iter()
            .map(|(key, value)| format!("{key}={value}").into_bytes())
            .collect()
    }
}

/// The common surface of every backend. `browse` and `publish` only submit
/// requests; all results arrive later through `poll`, which never blocks.
pub trait Adapter {
    fn browse(&mut self) -> Result<(), Status>;
    fn publish(&mut self, enabled: bool) -> Result<(), Status>;
    fn poll(&mut self) -> Result<Vec<Event>, Status>;
}

/// Accepts a DNS-SD instance label: 1–63 bytes with no control characters.
/// Example: `"Chromecast-30247f81…"` passes; `""` and `"a\nb"` do not.
pub fn label(name: &str) -> bool {
    !name.is_empty() && name.len() <= 63 && !name.chars().any(char::is_control)
}

/// Bounded TXT: at most `TXT_ENTRIES` fields and `TXT_BYTES` including length prefixes.
fn txt_within_limits(txt: &[Vec<u8>]) -> bool {
    txt.len() <= TXT_ENTRIES && txt.iter().map(|v| v.len() + 1).sum::<usize>() <= TXT_BYTES
}

/// Fixture matching the transfer service the backend tests were written against.
#[cfg(test)]
pub(crate) fn test_config() -> Config {
    Config {
        service: Service(c"_papercut-xfer._tcp"),
        interface_index: 42,
        addresses: vec!["192.168.1.2".into()],
        name: "Papercut-test".into(),
        port: 53318,
        txt: [("v", "1"), ("p", "PCLAN004"), ("m", "push")]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_kind_and_txt_bounds() {
        assert_eq!(Service(c"_googlecast._tcp").kind(), "_googlecast._tcp");
        assert_eq!(
            test_config().txt_records(),
            vec![b"v=1".to_vec(), b"p=PCLAN004".to_vec(), b"m=push".to_vec()]
        );
        assert!(txt_within_limits(&vec![b"k=v".to_vec(); TXT_ENTRIES]));
        assert!(!txt_within_limits(&vec![b"k=v".to_vec(); TXT_ENTRIES + 1]));
        assert!(!txt_within_limits(&[vec![b'x'; TXT_BYTES]]));
    }
}
