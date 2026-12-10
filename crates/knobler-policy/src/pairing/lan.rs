use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Approved local network: loopback, RFC 1918, link-local, and IPv6 unique-local.
/// Carrier-grade NAT and public addresses are off-LAN.
pub fn is_approved_lan(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_v4_lan(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                is_v4_lan(v4)
            } else {
                v6.is_loopback() || is_unique_local(v6) || is_v6_link_local(v6)
            }
        }
    }
}

fn is_v4_lan(v4: Ipv4Addr) -> bool {
    if v4.is_unspecified() || v4.is_broadcast() || v4.is_multicast() {
        return false;
    }
    let [a, b, _, _] = v4.octets();
    v4.is_loopback()
        || a == 10
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192 && b == 168)
        || (a == 169 && b == 254)
}

fn is_unique_local(v6: Ipv6Addr) -> bool {
    v6.octets()[0] & 0xfe == 0xfc
}

fn is_v6_link_local(v6: Ipv6Addr) -> bool {
    v6.segments()[0] & 0xffc0 == 0xfe80
}
