//! Traffic of virtual machines, which `nettop` cannot see.
//!
//! A virtual machine on macOS's shared network has no socket on the host: the
//! kernel forwards its packets, so no process is credited with them. They do
//! cross an interface of the machine's own, `vmenet<n>`, whose counters are as
//! good as any other's. What is missing is whose machine it is, since the
//! system creates that interface, not the app.
//!
//! The network card's MAC address ties the two together. QEMU, which is what
//! UTM runs, is given it on its command line, and the bridge the interface is
//! on remembers which interface each address was last heard from. Neither needs
//! privileges to read. Virtual machines not run by QEMU don't say their
//! address, and stay uncredited rather than guessed at. OrbStack's need none of
//! this: it relays their traffic through sockets of its own.

use crate::apps::{Moved, Names, pid_path};
use crate::ifstat::IfCounters;
use std::collections::HashMap;
use std::process::{Command, Stdio};

type Mac = [u8; 6];

struct Owner {
    pid: i32,
    app: String,
    bundle: Option<String>,
}

#[derive(Default)]
pub struct Vms {
    names: Names,
    meter: Meter,
    owners: HashMap<String, Owner>,
    /// What each unowned interface had received when its owner was last looked
    /// for. The bridge only learns an address from what the machine sends, so
    /// there is no point looking again until it has sent more.
    tried: HashMap<String, u64>,
}

impl Vms {
    /// Each virtual machine's bytes since the last call, as its app's, and the
    /// physical link that carried them.
    pub fn sample(
        &mut self,
        counters: &[IfCounters],
        is_physical: impl Fn(&str) -> bool,
    ) -> Option<(String, Vec<Moved>)> {
        self.find_owners(counters);
        let owners = &self.owners;
        let (link, moved) = self
            .meter
            .sample(counters, is_physical, |n| owners.contains_key(n))?;
        let moved = moved
            .into_iter()
            .filter_map(|(iface, rx, tx)| {
                let o = owners.get(&iface)?;
                Some(Moved {
                    app: o.app.clone(),
                    bundle: o.bundle.clone(),
                    rx,
                    tx,
                })
            })
            .collect();
        Some((link, moved))
    }

    fn find_owners(&mut self, counters: &[IfCounters]) {
        // Interface names are reused, so an owner lasts only as long as both
        // the interface and the process do.
        let present = |n: &String| counters.iter().any(|c| c.name == *n);
        self.owners
            .retain(|n, o| present(n) && pid_path(o.pid).is_some());
        self.tried.retain(|n, _| present(n));

        let mut unknown = Vec::new();
        for c in counters.iter().filter(|c| is_vm(&c.name)) {
            if !self.owners.contains_key(&c.name)
                && self.tried.insert(c.name.clone(), c.rx).unwrap_or(0) != c.rx
            {
                unknown.push(&c.name);
            }
        }
        if unknown.is_empty() {
            return;
        }
        let machines = qemu_macs();
        if machines.is_empty() {
            return;
        }
        for (mac, iface) in bridge_macs(counters) {
            if unknown.contains(&&iface)
                && let Some((_, pid, comm)) = machines.iter().find(|m| m.0 == mac)
            {
                let (app, bundle) = self.names.get(comm, *pid);
                let pid = *pid;
                self.owners.insert(iface, Owner { pid, app, bundle });
            }
        }
    }
}

fn is_vm(iface: &str) -> bool {
    iface.starts_with("vmenet")
}

/// An interface's name, and what its machine downloaded and uploaded.
type Bytes = (String, u64, u64);

/// Turns counters into what each virtual machine moved over the network.
#[derive(Default)]
struct Meter {
    last: HashMap<String, (u64, u64)>,
}

impl Meter {
    /// The busiest physical link since the last call, and each owned virtual
    /// interface's bytes.
    ///
    /// A virtual interface also carries what the machine and this Mac say to
    /// each other, which costs no data. The counters don't tell the two apart,
    /// but anything that did leave the Mac crossed a physical link as well, so
    /// the machines together are never credited with more than those moved.
    fn sample(
        &mut self,
        counters: &[IfCounters],
        is_physical: impl Fn(&str) -> bool,
        is_owned: impl Fn(&str) -> bool,
    ) -> Option<(String, Vec<Bytes>)> {
        // The first snapshot has nothing before it: its counters are the
        // interfaces' whole lives, not one interval.
        let ready = !self.last.is_empty();
        let mut room = (0, 0);
        let mut busiest: Option<(u64, &str)> = None;
        let mut machines = Vec::new();
        let mut next = HashMap::new();
        for c in counters {
            let prev = self.last.get(&c.name).copied();
            let (rx, tx) = prev.unwrap_or((0, 0));
            // Lower than before is an interface gone and back, counting afresh.
            let drx = if c.rx >= rx { c.rx - rx } else { c.rx };
            let dtx = if c.tx >= tx { c.tx - tx } else { c.tx };
            next.insert(c.name.clone(), (c.rx, c.tx));
            if is_vm(&c.name) {
                if is_owned(&c.name) {
                    // From the host's side, so what it sent the machine
                    // downloaded.
                    machines.push((c.name.clone(), dtx, drx));
                } else if ready {
                    // Not yet known to be anyone's. Leave the bytes to be
                    // credited if it turns out to be.
                    next.insert(c.name.clone(), if c.rx >= rx { (rx, tx) } else { (0, 0) });
                }
            } else if is_physical(&c.name) {
                room.0 += drx;
                room.1 += dtx;
                if busiest.is_none_or(|(most, _)| drx + dtx > most) {
                    busiest = Some((drx + dtx, &c.name));
                }
            }
        }
        self.last = next;
        if !ready {
            return None;
        }
        machines.retain_mut(|(_, rx, tx)| {
            *rx = (*rx).min(room.0);
            *tx = (*tx).min(room.1);
            room.0 -= *rx;
            room.1 -= *tx;
            *rx > 0 || *tx > 0
        });
        Some((busiest?.1.to_string(), machines))
    }
}

/// Every running QEMU's network cards on a macOS-provided network that reaches
/// beyond this Mac: address, pid and process name.
fn qemu_macs() -> Vec<(Mac, i32, String)> {
    let mut found = Vec::new();
    for pid in all_pids() {
        let Some(path) = pid_path(pid) else { continue };
        let comm = path.rsplit('/').next().unwrap_or(&path);
        if !comm.to_ascii_lowercase().starts_with("qemu") {
            continue;
        }
        for mac in vmnet_macs(&process_args(pid).unwrap_or_default()) {
            found.push((mac, pid, comm.to_string()));
        }
    }
    found
}

/// The addresses of the cards a QEMU command line attaches to macOS's shared
/// or bridged network.
///
/// Not `vmnet-host`, which goes no further than this Mac, and not `user`
/// networking, which QEMU does itself through sockets `nettop` sees.
fn vmnet_macs(args: &[String]) -> Vec<Mac> {
    fn field<'a>(arg: &'a str, key: &str) -> Option<&'a str> {
        arg.split(',')
            .find_map(|f| f.strip_prefix(key)?.strip_prefix('='))
    }
    let on_vmnet = |a: &&String| a.starts_with("vmnet-shared") || a.starts_with("vmnet-bridged");
    let nets: Vec<&str> = args
        .iter()
        .filter(on_vmnet)
        .filter_map(|a| field(a, "id"))
        .collect();
    args.iter()
        // `-nic` describes both ends in one argument; otherwise the card names
        // the network it is on.
        .filter(|a| on_vmnet(a) || field(a, "netdev").is_some_and(|n| nets.contains(&n)))
        .filter_map(|a| parse_mac(field(a, "mac")?))
        .collect()
}

/// Which virtual interface each address was last heard from, according to the
/// bridges they are on.
fn bridge_macs(counters: &[IfCounters]) -> Vec<(Mac, String)> {
    counters
        .iter()
        .filter(|c| c.name.starts_with("bridge"))
        // One at a time: `ifconfig` leaves the addresses out of a listing of
        // every interface, and shows them only for a bridge asked for by name.
        .filter_map(|c| {
            Command::new("/sbin/ifconfig")
                .args(["-v", &c.name])
                .stderr(Stdio::null())
                .output()
                .ok()
        })
        .flat_map(|o| parse_bridge_macs(&String::from_utf8_lossy(&o.stdout)))
        .collect()
}

/// Rows of a bridge's address cache, e.g.
/// `a:c7:ee:bf:18:50 Vlan1 vmenet0 1187 flags=0<>`.
fn parse_bridge_macs(out: &str) -> Vec<(Mac, String)> {
    out.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let mac = parse_mac(words.next()?)?;
            let iface = words.nth(1).filter(|i| is_vm(i))?;
            Some((mac, iface.to_string()))
        })
        .collect()
}

/// `ifconfig` drops leading zeros and QEMU keeps them, so compare the bytes.
fn parse_mac(s: &str) -> Option<Mac> {
    let bytes: Vec<u8> = s
        .split(':')
        .map(|p| u8::from_str_radix(p, 16).ok())
        .collect::<Option<_>>()?;
    bytes.try_into().ok()
}

fn all_pids() -> Vec<i32> {
    let n = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    if n <= 0 {
        return Vec::new();
    }
    // Room for a few that start in between.
    let mut pids = vec![0i32; n as usize + 64];
    let size = std::mem::size_of_val(pids.as_slice()) as libc::c_int;
    let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), size) };
    pids.truncate(n.max(0) as usize);
    pids
}

/// A process's command line. The kernel only gives it out for the user's own.
fn process_args(pid: i32) -> Option<Vec<String>> {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut sysctl = |buf: *mut libc::c_void, len: &mut usize| unsafe {
        libc::sysctl(mib.as_mut_ptr(), 3, buf, len, std::ptr::null_mut(), 0) == 0
    };
    let mut len = 0;
    if !sysctl(std::ptr::null_mut(), &mut len) {
        return None;
    }
    let mut buf = vec![0u8; len];
    if !sysctl(buf.as_mut_ptr().cast(), &mut len) {
        return None;
    }
    buf.truncate(len);
    parse_args(&buf)
}

/// `KERN_PROCARGS2` is the argument count, the executable's path, padding, and
/// then the arguments, each ended by a NUL. The environment follows.
fn parse_args(buf: &[u8]) -> Option<Vec<String>> {
    let (argc, rest) = buf.split_first_chunk::<4>()?;
    let argc = usize::try_from(i32::from_ne_bytes(*argc)).ok()?;
    let path_end = rest.iter().position(|&b| b == 0)?;
    let start = path_end + rest[path_end..].iter().position(|&b| b != 0)?;
    Some(
        rest[start..]
            .split(|&b| b == 0)
            .take(argc)
            .map(|a| String::from_utf8_lossy(a).into_owned())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAC: Mac = [0x0a, 0xc7, 0xee, 0xbf, 0x18, 0x50];

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn counters(list: &[(&str, u64, u64)]) -> Vec<IfCounters> {
        list.iter()
            .map(|&(name, rx, tx)| IfCounters {
                name: name.into(),
                rx,
                tx,
            })
            .collect()
    }

    fn sample(
        m: &mut Meter,
        owned: bool,
        list: &[(&str, u64, u64)],
    ) -> Option<(String, Vec<Bytes>)> {
        m.sample(&counters(list), |n| n.starts_with("en"), |_| owned)
    }

    #[test]
    fn a_machine_downloads_what_its_interface_sends() {
        let mut m = Meter::default();
        // Whole lives, not an interval.
        assert_eq!(
            sample(&mut m, true, &[("en0", 9000, 900), ("vmenet0", 70, 7000)]),
            None
        );
        assert_eq!(
            sample(&mut m, true, &[("en0", 9600, 960), ("vmenet0", 90, 7500)]),
            Some(("en0".into(), vec![("vmenet0".into(), 500, 20)]))
        );
    }

    #[test]
    fn talking_to_this_mac_is_not_network_use() {
        let mut m = Meter::default();
        sample(&mut m, true, &[("en0", 0, 0), ("vmenet0", 0, 0)]);
        // A gigabyte copied over from the Mac while the link carried 300 bytes.
        assert_eq!(
            sample(&mut m, true, &[("en0", 300, 40), ("vmenet0", 10, 1 << 30)]),
            Some(("en0".into(), vec![("vmenet0".into(), 300, 10)]))
        );
    }

    #[test]
    fn machines_share_what_the_link_carried() {
        let mut m = Meter::default();
        let idle = [("vmenet0", 0, 0), ("vmenet1", 0, 0), ("en0", 0, 0)];
        sample(&mut m, true, &idle);
        let busy = [("vmenet0", 0, 700), ("vmenet1", 0, 700), ("en0", 1000, 0)];
        let (_, moved) = sample(&mut m, true, &busy).unwrap();
        assert_eq!(
            moved,
            [("vmenet0".into(), 700, 0), ("vmenet1".into(), 300, 0)]
        );
    }

    #[test]
    fn the_link_is_the_one_that_did_the_carrying() {
        let mut m = Meter::default();
        sample(&mut m, true, &[("en0", 0, 0), ("en7", 0, 0)]);
        let (link, moved) = sample(&mut m, true, &[("en0", 5, 5), ("en7", 900, 9)]).unwrap();
        assert_eq!(link, "en7");
        assert!(moved.is_empty());
    }

    #[test]
    fn bytes_from_before_the_owner_was_known_are_kept() {
        let mut m = Meter::default();
        sample(&mut m, false, &[("en0", 0, 0)]);
        // The machine has just started and nobody knows whose it is yet.
        let (_, moved) = sample(&mut m, false, &[("en0", 50, 5), ("vmenet0", 2, 40)]).unwrap();
        assert!(moved.is_empty());
        let (_, moved) = sample(&mut m, true, &[("en0", 150, 15), ("vmenet0", 4, 100)]).unwrap();
        assert_eq!(moved, [("vmenet0".into(), 100, 4)]);
    }

    #[test]
    fn cards_on_a_network_that_reaches_out_are_found() {
        // As UTM passes them.
        let card = "virtio-net-pci,mac=0A:C7:EE:BF:18:50,netdev=net0";
        let utm = |net| args(&["qemu", "-device", card, "-netdev", net]);
        assert_eq!(vmnet_macs(&utm("vmnet-shared,id=net0")), [MAC]);
        assert_eq!(vmnet_macs(&utm("vmnet-bridged,id=net0,ifname=en0")), [MAC]);
        assert!(vmnet_macs(&utm("vmnet-host,id=net0")).is_empty());
        assert!(vmnet_macs(&utm("user,id=net0")).is_empty());
        assert!(vmnet_macs(&utm("vmnet-shared,id=net1")).is_empty());
        // The short form.
        let nic = args(&["qemu", "-nic", "vmnet-shared,mac=0a:c7:ee:bf:18:50"]);
        assert_eq!(vmnet_macs(&nic), [MAC]);
    }

    #[test]
    fn address_caches_parse() {
        let out = "bridge100: flags=8a63<UP> mtu 1500\n\
                   \tether 86:2f:57:d4:19:64\n\
                   \tmember: vmenet0 flags=3<LEARNING,DISCOVER>\n\
                   \tAddress cache:\n\
                   \t\ta:c7:ee:bf:18:50 Vlan1 vmenet0 1187 flags=0<>\n\
                   \t\t36:f1:d8:b3:3c:80 Vlan1 en1 1187 flags=0<>\n";
        assert_eq!(parse_bridge_macs(out), [(MAC, "vmenet0".to_string())]);
    }

    #[test]
    fn arguments_end_where_the_environment_begins() {
        let mut buf = 2i32.to_ne_bytes().to_vec();
        buf.extend_from_slice(b"/bin/qemu\0\0\0\0qemu\0-nic\0HOME=/\0");
        assert_eq!(parse_args(&buf), Some(args(&["qemu", "-nic"])));
        assert_eq!(parse_args(&[]), None);
    }

    #[test]
    fn a_running_process_gives_its_arguments() {
        let me = std::process::id() as i32;
        assert!(all_pids().contains(&me));
        let mine: Vec<String> = std::env::args().collect();
        assert_eq!(process_args(me), Some(mine));
    }
}
