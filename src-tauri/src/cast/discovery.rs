//! Finds Cast devices: browses `_googlecast._tcp` with the shared DNS-SD backends.
//!
//! One browse thread per ordinary Wi-Fi/Ethernet adapter (VPNs and virtual
//! adapters are skipped, as in library transfer), all feeding one `Book`. Records
//! are untrusted network input: names and TXT values are length-checked, addresses
//! must be local, and a device's address never leaves Rust, so the webview can
//! only connect to something discovery actually found.
use crate::lan::dns_sd::{self, Event, Status, ADDRESSES, EVENTS, PEERS};
use crate::lan::interfaces::{self, LanInterface};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const SERVICE: dns_sd::Service = dns_sd::Service(c"_googlecast._tcp");
/// Browsing stops on its own after this, in case the picker is never closed.
const LIFETIME: Duration = Duration::from_secs(120);
/// Each browse thread owns one adapter; more than this is not a home network.
const MAX_ADAPTERS: usize = 4;
const MAX_TEXT: usize = 64;

/// A device as the UI sees it. `address` stays in Rust (see the module docs).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// The device's TXT `id`, stable across reboots and adapters.
    pub id: String,
    /// TXT `fn`, the name the user gave the device, e.g. "Living Room TV".
    pub name: String,
    /// TXT `md`, e.g. "Chromecast".
    pub model: String,
    #[serde(skip)]
    pub address: SocketAddr,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub status: Status,
    pub devices: Vec<Device>,
}

/// Devices seen so far, keyed by DNS-SD instance name. Each record keeps the
/// address every resolver (IPv4, IPv6, adapter) reported, so losing one source
/// falls back to another's address, and the record is dropped only when the
/// last source reports it lost.
#[derive(Default)]
struct Book {
    status: Option<Status>,
    running: usize,
    records: BTreeMap<String, (Device, BTreeMap<String, SocketAddr>)>,
}

/// The address to connect to among the sources still seeing a device: IPv4
/// first (as `parse_device` prefers), then the lowest for a stable choice.
fn best(sources: &BTreeMap<String, SocketAddr>) -> Option<SocketAddr> {
    sources.values().copied().min_by_key(|a| (!a.is_ipv4(), *a))
}

impl Book {
    /// Applies one backend event. Returns `Err` only for resource limits; malformed
    /// records are ignored. `adapter` scopes `source` so two adapters never collide.
    fn apply(&mut self, event: Event, adapter: &LanInterface) -> Result<(), Status> {
        match event {
            Event::Peer {
                name,
                source,
                addresses,
                port,
                txt,
            } => {
                let source = format!("{}/{source}", adapter.index);
                let Some(device) = parse_device(&name, &addresses, port, &txt, adapter) else {
                    self.lose(&name, &source);
                    return Ok(());
                };
                if !self.records.contains_key(&name) && self.records.len() == PEERS {
                    return Err(Status::Limited);
                }
                let record = self
                    .records
                    .entry(name)
                    .or_insert_with(|| (device.clone(), BTreeMap::new()));
                record.1.insert(source, device.address);
                record.0 = device;
                record.0.address = best(&record.1).unwrap_or(record.0.address);
            }
            Event::Lost { name, source } => {
                self.lose(&name, &format!("{}/{source}", adapter.index))
            }
            Event::Error { state } => return Err(state),
            Event::Ready { .. } | Event::NetworkChanged => {}
        }
        Ok(())
    }

    /// Forgets that `source` (already adapter-scoped) sees `name`; drops the record
    /// once no source does.
    fn lose(&mut self, name: &str, source: &str) {
        if let Some((device, sources)) = self.records.get_mut(name) {
            sources.remove(source);
            match best(sources) {
                Some(address) => device.address = address,
                None => {
                    self.records.remove(name);
                }
            }
        }
    }

    /// One entry per device `id`: a device on two adapters is listed once.
    fn snapshot(&self) -> Snapshot {
        let mut seen = BTreeSet::new();
        let mut devices: Vec<Device> = self
            .records
            .values()
            .filter(|(device, _)| seen.insert(device.id.clone()))
            .map(|(device, _)| device.clone())
            .collect();
        devices.sort_by_key(|device| device.name.to_lowercase());
        let status = match self.status {
            Some(status) if self.running == 0 => status,
            _ if self.running > 0 => Status::Searching,
            _ => Status::Idle,
        };
        Snapshot { status, devices }
    }
}

/// Turns one DNS-SD record into a `Device`, or `None` if anything is off.
///
/// Example TXT: `id=30247f81…`, `fn=Living Room TV`, `md=Chromecast`, plus fields
/// this ignores (`ve`, `ic`, `ca`, `st`, `rs`). Prefers a local IPv4 address, else a
/// local IPv6 one scoped to the adapter it was seen on.
fn parse_device(
    name: &str,
    addresses: &[String],
    port: u16,
    txt: &[Vec<u8>],
    adapter: &LanInterface,
) -> Option<Device> {
    if !dns_sd::label(name) || port == 0 || addresses.len() > ADDRESSES {
        return None;
    }
    let field = |key: &str| {
        txt.iter().find_map(|entry| {
            let text = std::str::from_utf8(entry).ok()?;
            let (k, v) = text.split_once('=')?;
            (k.eq_ignore_ascii_case(key)
                && !v.is_empty()
                && v.len() <= MAX_TEXT
                && !v.chars().any(char::is_control))
            .then(|| v.to_string())
        })
    };
    let id = field("id").filter(|id| id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))?;
    let mut ips: Vec<IpAddr> = addresses
        .iter()
        .filter_map(|ip| ip.split('%').next()?.parse().ok())
        .filter(|ip| interfaces::local_ip(*ip) && !ip.is_loopback())
        .collect();
    ips.sort_by_key(|ip| !ip.is_ipv4());
    let ip = *ips.first()?;
    Some(Device {
        id,
        name: field("fn").unwrap_or_else(|| name.to_string()),
        model: field("md").unwrap_or_default(),
        address: interfaces::socket_address(ip, port, adapter.ipv6_index),
    })
}

/// A running browse. Dropping it stops every browse thread within one poll.
pub struct Discovery {
    stop: Arc<AtomicBool>,
    book: Arc<Mutex<Book>>,
}

impl Discovery {
    /// Starts browsing on every automatic adapter. Fails only if there is none;
    /// backend failures (Avahi missing, permission denied, Android before 14)
    /// show up in `snapshot`. `app` reaches the Android NSD bridge; desktop
    /// backends do not need it.
    pub fn start<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<Self, String> {
        let adapters = choose(interfaces::interfaces()?, cfg!(target_os = "android"));
        if adapters.is_empty() {
            return Err("Connect to Wi-Fi or Ethernet to find Cast devices".into());
        }
        // Built first so a failed spawn below drops it, which stops the threads
        // already started instead of leaving them browsing with no owner.
        let discovery = Self {
            stop: Arc::new(AtomicBool::new(false)),
            book: Arc::new(Mutex::new(Book {
                running: adapters.len(),
                ..Book::default()
            })),
        };
        for adapter in adapters {
            let (stop, book) = (discovery.stop.clone(), discovery.book.clone());
            let app = app.clone();
            thread::Builder::new()
                .name("cast-discovery".into())
                .spawn(move || {
                    let result = backend(&app, &adapter)
                        .and_then(|backend| browse(backend, &adapter, &stop, &book));
                    let mut book = lock(&book);
                    book.running -= 1;
                    let state = result.unwrap_or_else(|state| state);
                    // Keep the most useful outcome when adapters disagree.
                    if !matches!(book.status, Some(Status::Finished)) {
                        book.status = Some(state);
                    }
                })
                .map_err(|_| "Could not start Cast discovery".to_string())?;
        }
        Ok(discovery)
    }

    pub fn snapshot(&self) -> Snapshot {
        lock(&self.book).snapshot()
    }

    /// The address of a device found by this browse, by its `id`.
    pub fn address(&self, id: &str) -> Option<SocketAddr> {
        lock(&self.book)
            .records
            .values()
            .find(|(device, _)| device.id == id)
            .map(|(device, _)| device.address)
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn lock(book: &Mutex<Book>) -> std::sync::MutexGuard<'_, Book> {
    book.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// This platform's DNS-SD backend for one adapter, browsing `_googlecast._tcp`.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "ios", windows))]
fn backend<R: tauri::Runtime>(
    _: &tauri::AppHandle<R>,
    adapter: &LanInterface,
) -> Result<dns_sd::System, Status> {
    dns_sd::System::new(&dns_sd::Config {
        service: SERVICE,
        interface_index: adapter.index,
        addresses: Vec::new(),
        name: String::new(),
        port: 0,
        txt: Vec::new(),
    })
}

/// Android 14+ browses through the shared NSD bridge (`lan::dns_sd::Nsd`), scoped
/// to the adapter's network; older Android reports `Unsupported`.
#[cfg(target_os = "android")]
fn backend<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    adapter: &LanInterface,
) -> Result<dns_sd::Nsd<R>, Status> {
    static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let args = serde_json::json!({
        // Ids only need to rise per service; the plugin keeps a slot per type.
        "id": NEXT_ID.fetch_add(1, Ordering::Relaxed),
        "interfaceName": adapter.name,
        "interfaceIndex": adapter.index,
        "addresses": adapter.addresses.iter().take(ADDRESSES).map(ToString::to_string).collect::<Vec<_>>(),
    });
    dns_sd::Nsd::new(app, SERVICE, args)
}

/// The adapters to browse: automatic ones, at most `MAX_ADAPTERS`. With `single`
/// (Android) only one, Wi-Fi first: the NSD bridge runs one browse per service
/// type, so a second adapter's browse would cut the first one off.
///
/// Example: `[eth0, wlan0]` → both on desktop, `[wlan0]` on Android.
fn choose(mut adapters: Vec<LanInterface>, single: bool) -> Vec<LanInterface> {
    adapters.retain(|adapter| adapter.automatic);
    if single {
        // Stable sort: `wlan*` first, otherwise the system's order.
        adapters.sort_by_key(|adapter| !adapter.name.starts_with("wlan"));
        adapters.truncate(1);
    }
    adapters.truncate(MAX_ADAPTERS);
    adapters
}

/// One adapter's browse loop: poll the backend every 100 ms until stopped, the
/// adapter disappears, or `LIFETIME` runs out (then `Finished`, devices kept).
fn browse(
    mut backend: impl dns_sd::Adapter,
    adapter: &LanInterface,
    stop: &AtomicBool,
    book: &Mutex<Book>,
) -> Result<Status, Status> {
    backend.browse()?;
    let deadline = Instant::now() + LIFETIME;
    while !stop.load(Ordering::Acquire) {
        if Instant::now() >= deadline {
            return Ok(Status::Finished);
        }
        let events = backend.poll()?;
        if events.len() > EVENTS {
            return Err(Status::Limited);
        }
        let mut book = lock(book);
        for event in events {
            if matches!(event, Event::NetworkChanged) && !interfaces::still_available(adapter) {
                return Err(Status::Unavailable);
            }
            book.apply(event, adapter)?;
        }
        drop(book);
        thread::sleep(Duration::from_millis(100));
    }
    Ok(Status::Idle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_browses_one_adapter_wifi_first() {
        let named = |name: &str, automatic| LanInterface {
            name: name.into(),
            automatic,
            ..adapter()
        };
        let names = |list: Vec<LanInterface>| list.into_iter().map(|a| a.name).collect::<Vec<_>>();
        let found = || {
            vec![
                named("eth0", true),
                named("tun0", false),
                named("wlan0", true),
            ]
        };
        assert_eq!(names(choose(found(), false)), ["eth0", "wlan0"]);
        assert_eq!(names(choose(found(), true)), ["wlan0"]);
        assert_eq!(names(choose(vec![named("eth0", true)], true)), ["eth0"]);
    }

    fn adapter() -> LanInterface {
        LanInterface {
            id: "2:wlan0".into(),
            name: "wlan0".into(),
            index: 2,
            addresses: Vec::new(),
            automatic: true,
            ipv6_index: 2,
            broadcasts: Vec::new(),
            prefixes: Vec::new(),
        }
    }

    fn peer(name: &str, source: &str, addresses: &[&str], txt: &[&str]) -> Event {
        Event::Peer {
            name: name.into(),
            source: source.into(),
            addresses: addresses.iter().map(|a| a.to_string()).collect(),
            port: 8009,
            txt: txt.iter().map(|t| t.as_bytes().to_vec()).collect(),
        }
    }

    #[test]
    fn records_become_devices_with_local_addresses_only() {
        let lan = adapter();
        let txt = ["id=abc123", "fn=Living Room TV", "md=Chromecast", "ve=05"];
        let device = parse_device(
            "Chromecast-abc",
            &["fe80::1".into(), "192.168.1.79".into()],
            8009,
            &txt.map(|t| t.as_bytes().to_vec()),
            &lan,
        )
        .unwrap();
        assert_eq!(
            (
                device.id.as_str(),
                device.name.as_str(),
                device.model.as_str()
            ),
            ("abc123", "Living Room TV", "Chromecast")
        );
        assert_eq!(device.address, "192.168.1.79:8009".parse().unwrap());
        let only_v6 =
            parse_device("x", &["fe80::1%9".into()], 8009, &[b"id=a".to_vec()], &lan).unwrap();
        assert_eq!(
            only_v6.address,
            interfaces::socket_address("fe80::1".parse().unwrap(), 8009, lan.ipv6_index)
        );
        assert_eq!(only_v6.name, "x", "falls back to the instance name");

        let bad = |addresses: &[&str], txt: &[&str], port| {
            let addresses: Vec<String> = addresses.iter().map(|a| a.to_string()).collect();
            let txt: Vec<Vec<u8>> = txt.iter().map(|t| t.as_bytes().to_vec()).collect();
            parse_device("tv", &addresses, port, &txt, &lan)
        };
        assert!(
            bad(&["8.8.8.8"], &["id=a"], 8009).is_none(),
            "public address"
        );
        assert!(bad(&["127.0.0.1"], &["id=a"], 8009).is_none(), "loopback");
        assert!(
            bad(&["192.168.1.2"], &["fn=No id"], 8009).is_none(),
            "missing id"
        );
        assert!(
            bad(&["192.168.1.2"], &["id=a/../b"], 8009).is_none(),
            "odd id"
        );
        assert!(bad(&["192.168.1.2"], &["id=a"], 0).is_none(), "port 0");
        let long = format!("fn={}", "n".repeat(MAX_TEXT + 1));
        assert_eq!(
            bad(&["192.168.1.2"], &["id=a", &long], 8009).unwrap().name,
            "tv"
        );
    }

    #[test]
    fn book_tracks_sources_dedupes_by_id_and_bounds_peers() {
        let lan = adapter();
        let mut book = Book {
            running: 1,
            ..Book::default()
        };
        book.apply(
            peer("tv", "ipv4", &["192.168.1.79"], &["id=a", "fn=TV"]),
            &lan,
        )
        .unwrap();
        book.apply(peer("tv", "ipv6", &["fe80::1"], &["id=a", "fn=TV"]), &lan)
            .unwrap();
        assert_eq!(
            book.records["tv"].0.address,
            "192.168.1.79:8009".parse().unwrap(),
            "IPv4 preferred while both see it, whatever order they arrive in"
        );
        book.apply(
            peer("tv-alias", "ipv4", &["192.168.1.80"], &["id=a", "fn=TV"]),
            &lan,
        )
        .unwrap();
        assert_eq!(book.snapshot().devices.len(), 1, "same id listed once");
        assert_eq!(book.snapshot().status, Status::Searching);
        book.apply(
            Event::Lost {
                name: "tv".into(),
                source: "ipv4".into(),
            },
            &lan,
        )
        .unwrap();
        assert!(book.records.contains_key("tv"), "still seen over IPv6");
        assert_eq!(
            book.records["tv"].0.address,
            interfaces::socket_address("fe80::1".parse().unwrap(), 8009, lan.ipv6_index),
            "connects over the source that still sees it"
        );
        book.apply(
            Event::Lost {
                name: "tv".into(),
                source: "ipv6".into(),
            },
            &lan,
        )
        .unwrap();
        assert!(!book.records.contains_key("tv"));
        // A record that turns malformed is dropped like a lost one.
        book.apply(peer("tv-alias", "ipv4", &["8.8.8.8"], &["id=a"]), &lan)
            .unwrap();
        assert!(book.records.is_empty());

        for n in 0..PEERS {
            book.apply(
                peer(
                    &format!("tv{n}"),
                    "ipv4",
                    &["192.168.1.9"],
                    &[&format!("id={n}")],
                ),
                &lan,
            )
            .unwrap();
        }
        let overflow = book.apply(peer("one-more", "ipv4", &["192.168.1.9"], &["id=x"]), &lan);
        assert_eq!(overflow, Err(Status::Limited));
        assert_eq!(
            book.apply(
                Event::Error {
                    state: Status::Denied
                },
                &lan
            ),
            Err(Status::Denied)
        );
    }
}
