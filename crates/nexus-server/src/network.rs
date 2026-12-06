use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs, UdpSocket};

fn is_usable_lan_ipv4(ip: Ipv4Addr) -> bool {
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast() {
        return false;
    }
    let octets = ip.octets();
    // Skip APIPA link-local (169.254.x.x)
    if octets[0] == 169 && octets[1] == 254 {
        return false;
    }
    true
}

/// Összegyűjti a gép aktív helyi hálózati (LAN) IPv4 címeit külső internetkapcsolat nélkül.
pub fn detect_lan_ipv4_addresses() -> Vec<Ipv4Addr> {
    let mut found = BTreeSet::new();

    // 1. OS routing-tábla alapú gyors interfész-detektálás (nem küld csomagot, nem igényel internetet)
    for probe_target in ["192.168.1.1:80", "192.168.0.1:80", "10.0.0.1:80", "172.16.0.1:80"] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(probe_target).is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    if let IpAddr::V4(v4) = addr.ip() {
                        if is_usable_lan_ipv4(v4) {
                            found.insert(v4);
                        }
                    }
                }
            }
        }
    }

    // 2. Hostnév alapú lokális hálózati névfeloldás (szintén offline Windows/POSIX környezetben)
    if let Ok(hostname) = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")) {
        let host = hostname.trim();
        if !host.is_empty() {
            if let Ok(addrs) = (host, 0).to_socket_addrs() {
                for a in addrs {
                    if let IpAddr::V4(v4) = a.ip() {
                        if is_usable_lan_ipv4(v4) {
                            found.insert(v4);
                        }
                    }
                }
            }
        }
    }

    found.into_iter().collect()
}

pub fn lan_http_urls(port: u16) -> Vec<String> {
    let mut urls: Vec<String> = detect_lan_ipv4_addresses()
        .into_iter()
        .map(|ip| format!("http://{ip}:{port}"))
        .collect();
    if urls.is_empty() {
        urls.push(format!("http://127.0.0.1:{port}"));
    }
    urls
}
