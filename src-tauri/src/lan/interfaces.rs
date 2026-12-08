//! Local network interfaces and the private-address policy shared by LAN features.
use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr, SocketAddrV6};

use serde::Serialize;

/// One network adapter with every private address it currently holds.
///
/// `id` is stable for the adapter's lifetime (`"<index>:<name>"`, or the adapter
/// GUID on Windows) so the UI can remember a choice. `automatic` marks ordinary
/// Wi-Fi/Ethernet adapters that may be picked without asking; tunnels, VPNs and
/// virtual adapters are only ever used when chosen explicitly. The skipped fields
/// are routing details that never leave the backend.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanInterface {
    pub id: String,
    pub name: String,
    pub index: u32,
    pub addresses: Vec<IpAddr>,
    pub automatic: bool,
    #[serde(skip)]
    pub(crate) ipv6_index: u32,
    #[serde(skip)]
    pub(crate) broadcasts: Vec<IpAddr>,
    #[serde(skip)]
    pub(crate) prefixes: Vec<(IpAddr, u8)>,
}

/// Lists the adapters that are up and hold at least one private, link-local or
/// loopback address. Public addresses are dropped here so no LAN feature can
/// accidentally listen on, or advertise, an internet-facing address.
pub fn interfaces() -> Result<Vec<LanInterface>, String> {
    let rows = if_addrs::get_if_addrs()
        .map_err(|e| format!("Could not list local network interfaces: {e}"))?;
    Ok(group_interfaces(rows))
}

/// Folds the OS's one-row-per-address list into one entry per adapter.
///
/// Flow: skip down or non-private rows and scope-less IPv6 link-local rows, group
/// by adapter id, record the IPv4 and IPv6 interface indexes separately (Windows
/// numbers them differently for the same adapter), then sort and dedupe so two
/// enumerations of an unchanged network compare equal in `still_available`.
pub(crate) fn group_interfaces(rows: Vec<if_addrs::Interface>) -> Vec<LanInterface> {
    let mut result: BTreeMap<String, LanInterface> = BTreeMap::new();
    for row in rows {
        if !row.is_oper_up() || !local_ip(row.ip()) {
            continue;
        }
        let index = row.index.unwrap_or_default();
        if matches!(row.ip(), IpAddr::V6(ip) if ip.is_unicast_link_local()) && index == 0 {
            continue;
        }
        let name = row.name.to_lowercase();
        // Unknown, tunnel and virtual interfaces remain explicit choices.
        let automatic = !row.is_p2p()
            && !row.is_loopback()
            && ["eth", "en", "wlan", "wlp", "wi-fi", "wifi", "ethernet"]
                .iter()
                .any(|prefix| name.starts_with(prefix));
        // Windows assigns separate IPv4/IPv6 indices to one adapter.
        #[cfg(windows)]
        let id = row.adapter_name.clone();
        #[cfg(not(windows))]
        let id = format!("{index}:{}", row.name);
        let entry = result.entry(id.clone()).or_insert_with(|| LanInterface {
            id,
            name: row.name.clone(),
            index,
            ipv6_index: index,
            addresses: Vec::new(),
            automatic,
            broadcasts: Vec::new(),
            prefixes: Vec::new(),
        });
        if row.ip().is_ipv4() {
            entry.index = index;
        } else {
            entry.ipv6_index = index;
        }
        entry.addresses.push(row.ip());
        entry.prefixes.push((
            row.ip(),
            match &row.addr {
                if_addrs::IfAddr::V4(addr) => addr.prefixlen,
                if_addrs::IfAddr::V6(addr) => addr.prefixlen,
            },
        ));
        if let if_addrs::IfAddr::V4(addr) = row.addr {
            if let Some(broadcast) = addr.broadcast {
                entry.broadcasts.push(IpAddr::V4(broadcast));
            }
        }
    }
    result
        .into_values()
        .map(|mut i| {
            i.addresses.sort();
            i.addresses.dedup();
            i.prefixes.sort();
            i.prefixes.dedup();
            i
        })
        .collect()
}

/// The one address policy for LAN features: private (RFC 1918 / unique local),
/// link-local or loopback. Examples: `192.168.1.4` and `fe80::1` pass; `8.8.8.8`,
/// `0.0.0.0`, multicast and IPv4-mapped loopback (`::ffff:127.0.0.1`) do not.
pub fn local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_link_local() || ip.is_loopback(),
        IpAddr::V6(ip) => ip.is_unique_local() || ip.is_unicast_link_local() || ip.is_loopback(),
    }
}

/// Builds a socket address, attaching the local interface scope only to IPv6
/// link-local addresses, which are ambiguous without it (`fe80::2%3`). A scope that
/// arrived from a remote peer is never trusted; callers pass the local index.
pub fn socket_address(ip: IpAddr, port: u16, index: u32) -> SocketAddr {
    match ip {
        IpAddr::V6(ip) if ip.is_unicast_link_local() => {
            SocketAddr::V6(SocketAddrV6::new(ip, port, 0, index))
        }
        _ => SocketAddr::new(ip, port),
    }
}

/// True while the adapter still exists with exactly the same indexes, addresses
/// and prefixes. Long-running LAN work polls this and stops on any change (Wi-Fi
/// switch, DHCP renewal to a new subnet) instead of continuing on a stale network.
pub fn still_available(network: &LanInterface) -> bool {
    interfaces().is_ok_and(|all| {
        all.iter().any(|i| {
            i.id == network.id
                && i.index == network.index
                && i.ipv6_index == network.ipv6_index
                && i.addresses == network.addresses
                && i.prefixes == network.prefixes
        })
    })
}
