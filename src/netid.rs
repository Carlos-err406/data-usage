//! Identifying *which network* an interface is attached to.
//!
//! Pinning a classification to an interface name is too coarse on a laptop:
//! home Wi-Fi and a phone hotspot are both `en0`, so a pin meant for one
//! silently relabels the other.
//!
//! The obvious per-network identifier is the SSID, but reading it triggers a
//! Location Services prompt on macOS 14+. The default gateway's MAC address is
//! just as stable per network, distinguishes a hotspot from home Wi-Fi, and
//! needs no permission at all.
//!
//! Until macOS 27. There the ARP and NDP tables read as empty to a non-Apple
//! process: `arp -n <gateway>` answers "no entry" when this binary runs it,
//! though the same command typed into a shell shows the MAC. So from 27 on the
//! key is built from the DHCP lease instead — router, subnet and DHCP server,
//! which `ipconfig getpacket` still reports. Weaker, since two networks set up
//! identically would share it, but a home router and a phone hotspot don't.
//!
//! The lookups shell out. They run at most once every `TTL` seconds rather
//! than per tick, and the routing/ARP tables have no stable public C API worth
//! the size of the binding.

use std::collections::HashMap;
use std::process::Command;
use std::time::{Duration, Instant};

const TTL: Duration = Duration::from_secs(30);
/// A gateway that hasn't answered ARP yet is a transient state, not an answer.
/// Re-ask soon instead of committing to "unknown" for a full TTL.
const RETRY: Duration = Duration::from_secs(5);

/// Default gateway reachable over `iface`, ignoring any VPN default route.
fn gateway_ip(iface: &str) -> Option<String> {
    let out = Command::new("/sbin/route")
        .args(["-n", "get", "-ifscope", iface, "default"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .find_map(|l| l.trim().strip_prefix("gateway:"))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Hardware address the gateway answers on, from the ARP cache.
fn gateway_mac(ip: &str) -> Option<String> {
    let out = Command::new("/usr/sbin/arp")
        .args(["-n", ip])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let raw = text.split(" at ").nth(1)?.split_whitespace().next()?;
    if raw.contains("incomplete") || !raw.contains(':') {
        return None;
    }
    // `arp` prints octets unpadded ("f0:9:d:..."); normalise so the same
    // network always produces the same key.
    let mut parts = Vec::new();
    for octet in raw.split(':') {
        let v = u8::from_str_radix(octet, 16).ok()?;
        parts.push(format!("{v:02x}"));
    }
    (parts.len() == 6).then(|| parts.join(":"))
}

/// The DHCP options that tell one network from another, from
/// `ipconfig getpacket` output.
fn lease_fields(packet: &str) -> Option<(String, String)> {
    let field = |name: &str| {
        packet
            .lines()
            .find_map(|l| l.trim().strip_prefix(name))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    Some((
        field("subnet_mask (ip):")?,
        field("server_identifier (ip):")?,
    ))
}

/// Key from the DHCP lease on `iface`, for when the gateway's MAC is hidden.
fn lease_key(iface: &str, gateway: &str) -> Option<String> {
    let out = Command::new("/usr/sbin/ipconfig")
        .args(["getpacket", iface])
        .output()
        .ok()?;
    let (mask, server) = lease_fields(&String::from_utf8_lossy(&out.stdout))?;
    // No spaces: the key is passed to `set-class` as an unquoted menu parameter.
    Some(format!("dhcp:{gateway},{mask},{server}"))
}

/// Whether this macOS hides the neighbour tables, so `arp` can't see the
/// gateway's MAC.
///
/// Decided by version rather than by `arp` coming back empty: on older macOS
/// an empty answer is the normal first few seconds of a connection, and
/// switching key once the MAC turned up would orphan a pin made in between.
fn neighbours_hidden() -> bool {
    let mut buf = [0u8; 32];
    let mut len = buf.len();
    let rc = unsafe {
        libc::sysctlbyname(
            c"kern.osproductversion".as_ptr(),
            buf.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    rc == 0 && major_version(&buf[..len]).is_some_and(|v| v >= 27)
}

fn major_version(raw: &[u8]) -> Option<u32> {
    let text = std::str::from_utf8(raw).ok()?.trim_end_matches('\0');
    text.split('.').next()?.parse().ok()
}

/// Stable key for the network on `iface`, or None until one can be determined.
///
/// Deliberately returns nothing rather than falling back to the gateway *IP*.
/// The ARP entry can take a few seconds to appear on a fresh connection, and a
/// key that starts as the IP and later becomes the MAC describes one network
/// two ways — so a pin made in the first seconds would be orphaned.
pub fn fingerprint(iface: &str) -> Option<String> {
    let ip = gateway_ip(iface)?;
    if neighbours_hidden() {
        return lease_key(iface, &ip);
    }
    gateway_mac(&ip).map(|mac| format!("gw:{mac}"))
}

/// Short form for the menu, e.g. "42:6d:b8", or the router for a lease key.
pub fn short(key: &str) -> String {
    if let Some(mac) = key.strip_prefix("gw:") {
        return mac.split(':').skip(3).collect::<Vec<_>>().join(":");
    }
    if let Some(lease) = key.strip_prefix("dhcp:") {
        return lease.split(',').next().unwrap_or(lease).to_string();
    }
    key.to_string()
}

/// Caches fingerprints so the lookups stay off the per-second path.
#[derive(Default)]
pub struct Cache {
    entries: HashMap<String, (Option<String>, Instant)>,
}

impl Cache {
    pub fn get(&mut self, iface: &str) -> Option<String> {
        if let Some((value, at)) = self.entries.get(iface) {
            let ttl = if value.is_some() { TTL } else { RETRY };
            if at.elapsed() < ttl {
                return value.clone();
            }
        }
        let value = fingerprint(iface);
        self.entries
            .insert(iface.to_string(), (value.clone(), Instant::now()));
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_form_keeps_the_distinguishing_octets() {
        assert_eq!(short("gw:f0:09:0d:42:6d:b8"), "42:6d:b8");
    }

    #[test]
    fn short_form_of_a_lease_key_is_the_router() {
        assert_eq!(
            short("dhcp:192.168.11.1,255.255.248.0,192.168.10.254"),
            "192.168.11.1"
        );
    }

    #[test]
    fn lease_fields_come_from_the_options() {
        let packet = "op = BOOTREPLY\n\
                      siaddr = 192.168.10.254\n\
                      options:\n\
                      server_identifier (ip): 192.168.10.254\n\
                      subnet_mask (ip): 255.255.248.0\n\
                      router (ip_mult): {192.168.11.1}\n";
        assert_eq!(
            lease_fields(packet),
            Some(("255.255.248.0".into(), "192.168.10.254".into()))
        );
    }

    #[test]
    fn no_lease_means_no_key() {
        assert_eq!(lease_fields(""), None);
    }

    #[test]
    fn major_version_ignores_the_trailing_nul() {
        assert_eq!(major_version(b"27.0.1\0"), Some(27));
        assert_eq!(major_version(b"15.6"), Some(15));
    }

    #[test]
    fn short_form_passes_through_unknown_shapes() {
        assert_eq!(short("en0"), "en0");
    }
}
