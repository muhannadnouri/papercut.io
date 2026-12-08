//! Explicit local interfaces and stable, interface-scoped transfer endpoints.
use std::io;
use std::net::{IpAddr, SocketAddr, TcpListener};

use socket2::{Domain, Protocol, Socket, Type};

use crate::lan::interfaces::{local_ip, socket_address, LanInterface};

pub(super) const DEFAULT_PORT: u16 = 53318;

#[cfg(test)]
pub(super) fn discovery_test_interface() -> LanInterface {
    LanInterface {
        id: "42:test".into(),
        name: "test".into(),
        index: 42,
        ipv6_index: 42,
        addresses: vec!["192.168.1.2".parse().unwrap(), "fe80::2".parse().unwrap()],
        automatic: false,
        broadcasts: vec!["192.168.1.255".parse().unwrap()],
        prefixes: vec![("192.168.1.2".parse().unwrap(), 24)],
    }
}

/// Picks the transfer network: the user's explicit choice by id, otherwise the single
/// automatic (Wi-Fi/Ethernet) adapter. With two or more candidates it refuses to guess.
pub(super) fn select_interface(
    all: &[LanInterface],
    id: Option<&str>,
) -> Result<LanInterface, String> {
    if let Some(id) = id {
        return all.iter().find(|i| i.id == id).cloned().ok_or_else(|| {
            "Selected network is no longer available. Choose a network again.".into()
        });
    }
    let mut eligible = all.iter().filter(|i| i.automatic);
    match (eligible.next(), eligible.next()) {
        (Some(i), None) => Ok(i.clone()),
        _ => Err("Choose a local network interface before starting the transfer.".into()),
    }
}

/// Parses a user- or discovery-supplied peer (`"192.168.1.5"` or `"[fe80::5]:41803"`)
/// and enforces the transfer destination policy: private unicast on the selected
/// network, never broadcast, port 0, an absent address family, or a remote scope id.
pub(super) fn parse_endpoint(value: &str, network: &LanInterface) -> Result<SocketAddr, String> {
    let value = value.trim();
    let address = if let Ok(ip) = value.parse::<IpAddr>() {
        socket_address(ip, DEFAULT_PORT, network.ipv6_index)
    } else {
        value
            .parse::<SocketAddr>()
            .map_err(|_| "Enter a local IP address, optionally followed by its port.".to_string())?
    };
    if address.port() == 0 || !local_ip(address.ip()) || network.broadcasts.contains(&address.ip())
    {
        return Err("The source address must be a local unicast address with a valid port.".into());
    }
    if !network
        .addresses
        .iter()
        .any(|ip| ip.is_ipv4() == address.is_ipv4())
    {
        return Err("Selected network does not support this address family.".into());
    }
    if address.ip().is_loopback() && !network.addresses.iter().any(|ip| ip.is_loopback()) {
        return Err("Select the loopback interface for same-device testing.".into());
    }
    if matches!(address.ip(), IpAddr::V6(ip) if ip.is_unicast_link_local())
        && network.ipv6_index == 0
    {
        return Err("Selected network has no IPv6 link-local scope.".into());
    }
    // A remote scope number has no meaning on this device.
    Ok(socket_address(
        address.ip(),
        address.port(),
        network.ipv6_index,
    ))
}

/// Binds the receive port on every address of the selected network, all or nothing:
/// one conflict drops every earlier bind so the port is never left half-claimed.
pub(super) fn bind_listeners(network: &LanInterface, port: u16) -> io::Result<Vec<TcpListener>> {
    if port < 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose a port from 1024 to 65535.",
        ));
    }
    let mut listeners = Vec::new();
    for ip in &network.addresses {
        let socket = Socket::new(
            Domain::for_address(socket_address(*ip, port, network.ipv6_index)),
            Type::STREAM,
            Some(Protocol::TCP),
        )?;
        if ip.is_ipv6() {
            socket.set_only_v6(true)?;
        }
        // Unix needs this for a prompt authenticated retry after TIME_WAIT;
        // Windows SO_REUSEADDR could allow another listener to steal the port.
        #[cfg(unix)]
        socket.set_reuse_address(true)?;
        socket.bind(&socket_address(*ip, port, network.ipv6_index).into())?;
        socket.listen(8)?;
        socket.set_nonblocking(true)?;
        listeners.push(socket.into());
    }
    if listeners.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::AddrNotAvailable,
            "Selected network has no usable local address.",
        ));
    }
    Ok(listeners)
}

/// Chooses the local address to connect from: the only matching address, or the one
/// whose subnet contains the peer (most specific prefix wins). Ambiguity is an error.
pub(super) fn source_address(
    network: &LanInterface,
    peer: SocketAddr,
) -> Result<SocketAddr, String> {
    let candidates: Vec<_> = network
        .addresses
        .iter()
        .copied()
        .filter(|ip| {
            ip.is_ipv4() == peer.is_ipv4()
                && (ip.is_loopback() == peer.ip().is_loopback())
                && match (ip, peer.ip()) {
                    (IpAddr::V6(local), IpAddr::V6(remote)) => {
                        local.is_unicast_link_local() == remote.is_unicast_link_local()
                    }
                    _ => true,
                }
        })
        .collect();
    let source = match candidates.as_slice() {
        [] => return Err("Selected network has no matching source address.".into()),
        [ip] => *ip,
        _ => network
            .prefixes
            .iter()
            .filter(|(ip, _)| candidates.contains(ip))
            .filter(|(ip, prefix)| {
                let shared_bits = match (*ip, peer.ip()) {
                    (IpAddr::V4(local), IpAddr::V4(remote)) => {
                        (u32::from(local) ^ u32::from(remote)).leading_zeros()
                    }
                    (IpAddr::V6(local), IpAddr::V6(remote)) => {
                        (u128::from(local) ^ u128::from(remote)).leading_zeros()
                    }
                    _ => return false,
                };
                shared_bits >= u32::from(*prefix)
            })
            .max_by_key(|(_, prefix)| *prefix)
            .map(|(ip, _)| *ip)
            .ok_or("Selected network has multiple possible source addresses. Enter an address on that network or choose another network.")?,
    };
    Ok(socket_address(source, 0, network.ipv6_index))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lan::interfaces::group_interfaces;
    use if_addrs::{IfAddr, IfOperStatus, Ifv4Addr, Interface};
    use std::net::SocketAddrV6;
    use std::net::{Ipv4Addr, Ipv6Addr};

    fn row(name: &str, index: u32, ip: [u8; 4]) -> Interface {
        Interface {
            name: name.into(),
            index: Some(index),
            oper_status: IfOperStatus::Up,
            is_p2p: false,
            addr: IfAddr::V4(Ifv4Addr {
                ip: ip.into(),
                netmask: Ipv4Addr::new(255, 255, 255, 0),
                prefixlen: 24,
                broadcast: Some(Ipv4Addr::new(ip[0], ip[1], ip[2], 255)),
            }),
            #[cfg(windows)]
            adapter_name: name.into(),
        }
    }

    #[test]
    fn selection_works_without_a_default_route_and_never_guesses_between_networks() {
        let rows = vec![
            row("wlan0", 2, [192, 168, 1, 4]),
            row("tun0", 3, [10, 8, 0, 2]),
            row("lo", 1, [127, 0, 0, 1]),
        ];
        let all = group_interfaces(rows);
        assert_eq!(select_interface(&all, None).unwrap().name, "wlan0");
        let mut rows = vec![
            row("wlan0", 2, [192, 168, 1, 4]),
            row("eth0", 4, [10, 0, 0, 4]),
        ];
        rows.push(row("tun0", 3, [10, 8, 0, 2]));
        let all = group_interfaces(rows);
        assert!(select_interface(&all, None).is_err());
        let tunnel = all.iter().find(|i| i.name == "tun0").unwrap();
        assert_eq!(
            select_interface(&all, Some(&tunnel.id)).unwrap().name,
            "tun0"
        );
        assert!(select_interface(&all, Some("2:gone")).is_err());
    }

    #[test]
    fn receive_source_uses_the_most_specific_local_subnet_in_either_enumeration_order() {
        let mut broad = row("wlan0", 2, [10, 0, 0, 20]);
        if let IfAddr::V4(addr) = &mut broad.addr {
            addr.netmask = Ipv4Addr::new(255, 0, 0, 0);
            addr.prefixlen = 8;
            addr.broadcast = Some(Ipv4Addr::new(10, 255, 255, 255));
        }
        let mut rows = vec![
            broad,
            row("wlan0", 2, [10, 42, 1, 20]),
            row("wlan0", 2, [192, 168, 1, 20]),
        ];
        for _ in 0..2 {
            let network = group_interfaces(rows.clone()).remove(0);
            for (peer, expected) in [
                ("192.168.1.21:53318", "192.168.1.20:0"),
                ("10.42.1.21:53318", "10.42.1.20:0"),
                ("10.1.2.21:53318", "10.0.0.20:0"),
            ] {
                assert_eq!(
                    source_address(&network, peer.parse().unwrap()).unwrap(),
                    expected.parse::<SocketAddr>().unwrap()
                );
            }
            rows.reverse();
        }
    }

    #[test]
    fn receive_source_preserves_ipv6_subnets_and_local_link_scope() {
        let mut rows = vec![row("wlan0", 2, [192, 168, 1, 20])];
        for ip in ["fd00:1::20", "fd00:2::20", "fe80::20"] {
            let mut ipv6 = rows[0].clone();
            ipv6.addr = IfAddr::V6(if_addrs::Ifv6Addr {
                ip: ip.parse().unwrap(),
                netmask: "ffff:ffff:ffff:ffff::".parse().unwrap(),
                prefixlen: 64,
                broadcast: None,
            });
            rows.push(ipv6);
        }
        for _ in 0..2 {
            let network = group_interfaces(rows.clone()).remove(0);
            for (peer, expected) in [
                ("[fd00:2::21]:53318", "[fd00:2::20]:0"),
                ("[fd00:1::21]:53318", "[fd00:1::20]:0"),
                ("[fe80::21%999]:53318", "[fe80::20%2]:0"),
            ] {
                assert_eq!(
                    source_address(&network, parse_endpoint(peer, &network).unwrap()).unwrap(),
                    expected.parse::<SocketAddr>().unwrap()
                );
            }
            rows.reverse();
        }
    }

    #[test]
    fn receive_source_allows_one_routed_address_but_rejects_ambiguous_sources() {
        let rows = vec![row("wlan0", 2, [192, 168, 1, 20])];
        let network = group_interfaces(rows.clone()).remove(0);
        let peer = "192.168.2.21:53318".parse().unwrap();
        assert_eq!(
            source_address(&network, peer).unwrap(),
            "192.168.1.20:0".parse::<SocketAddr>().unwrap()
        );
        let network =
            group_interfaces([rows, vec![row("wlan0", 2, [10, 0, 0, 20])]].concat()).remove(0);
        assert!(source_address(&network, peer).is_err());
        assert!(source_address(&network, "[fd00::21]:53318".parse().unwrap()).is_err());
        assert!(source_address(&network, "127.0.0.1:53318".parse().unwrap()).is_err());
    }

    #[test]
    fn endpoint_policy_preserves_legacy_ports_and_rejects_unsafe_destinations() {
        let network = group_interfaces(vec![row("wlan0", 2, [192, 168, 1, 4])]).remove(0);
        assert_eq!(
            parse_endpoint("192.168.1.5", &network).unwrap().port(),
            DEFAULT_PORT
        );
        assert_eq!(
            parse_endpoint("192.168.1.5:41803", &network)
                .unwrap()
                .port(),
            41803
        );
        for value in [
            "0.0.0.0:1",
            "8.8.8.8:2",
            "224.0.0.1:3",
            "192.168.1.255:4",
            "127.0.0.1:5",
            "192.168.1.5:0",
            "example.com:12",
            "[::ffff:127.0.0.1]:12",
        ] {
            assert!(parse_endpoint(value, &network).is_err(), "{value}");
        }
        let mut network = network;
        network.addresses = vec!["fe80::123".parse().unwrap()];
        network.index = 88; // IPv4 index must never become the IPv6 link-local zone.
        let address = parse_endpoint("[fe80::456%999]:53318", &network).unwrap();
        assert_eq!(
            address,
            SocketAddr::V6(SocketAddrV6::new(
                "fe80::456".parse().unwrap(),
                DEFAULT_PORT,
                0,
                2
            ))
        );
        assert!(parse_endpoint("[2001:db8::1]:53318", &network).is_err());
        assert!(!local_ip(IpAddr::V6(Ipv6Addr::UNSPECIFIED)));
        network.ipv6_index = 0;
        assert!(parse_endpoint("[fe80::456]:53318", &network).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn windows_groups_both_family_indices_under_one_adapter() {
        let v4 = row("Wi-Fi", 2, [192, 168, 1, 4]);
        let mut v6 = v4.clone();
        v6.index = Some(17);
        v6.addr = IfAddr::V6(if_addrs::Ifv6Addr {
            ip: "fe80::123".parse().unwrap(),
            netmask: "ffff:ffff:ffff:ffff::".parse().unwrap(),
            prefixlen: 64,
            broadcast: None,
        });
        let all = group_interfaces(vec![v4, v6]);
        assert_eq!(all.len(), 1);
        let network = select_interface(&all, None).unwrap();
        assert_eq!(network.index, 2);
        assert_eq!(network.ipv6_index, 17);
        assert_eq!(network.addresses.len(), 2);
        assert_eq!(
            parse_endpoint("[fe80::456%99]:53318", &network).unwrap(),
            SocketAddr::V6(SocketAddrV6::new(
                "fe80::456".parse().unwrap(),
                DEFAULT_PORT,
                0,
                17
            ))
        );
    }

    #[test]
    fn a_conflict_rolls_back_every_earlier_bind_and_never_uses_a_random_port() {
        let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = occupied.local_addr().unwrap().port();
        let mut network = group_interfaces(vec![row("lo", 1, [127, 0, 0, 1])]).remove(0);
        network.addresses = vec!["::1".parse().unwrap(), Ipv4Addr::LOCALHOST.into()];
        assert_eq!(
            bind_listeners(&network, port).unwrap_err().kind(),
            io::ErrorKind::AddrInUse
        );
        assert!(TcpListener::bind((Ipv6Addr::LOCALHOST, port)).is_ok());
        drop(occupied);
        let listeners = bind_listeners(&network, port).unwrap();
        assert!(listeners
            .iter()
            .all(|l| l.local_addr().unwrap().port() == port));
        drop(listeners);
        assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok());
        assert!(bind_listeners(&network, 0).is_err());
    }
}
