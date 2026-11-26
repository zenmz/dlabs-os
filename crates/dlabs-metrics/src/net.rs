//! Network throughput over physical interfaces (bridges, tunnels and VLANs excluded to avoid double counting).

use crate::types::{round2, IfaceUsage, NetUsage};
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};
use sysinfo::Networks;

/// Cumulative byte counters of one interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NetCounter {
    pub rx: u64,
    pub tx: u64,
}

/// Interface attributes that decide whether its traffic counts toward the total.
#[derive(Debug, Clone, Copy)]
pub struct IfaceStat<'a> {
    pub name: &'a str,
    pub up: bool,
    pub loopback: bool,
    pub has_mac: bool,
}

/// Bridge/tunnel interfaces whose traffic already passes through a physical NIC; counting them would double the total.
const VIRTUAL_PREFIXES: &[&str] = &[
    "veth", "docker", "br", "bond", "team", "virbr", "vmnet", "vboxnet", "utun", "awdl", "llw",
    "anpi", "ap", "gif", "stf", "tap", "tun", "wg", "zt", "vEthernet", "Loopback",
];

const INTERFACE_REFRESH: Duration = Duration::from_secs(30);

/// Up, not loopback, has a MAC, not a VLAN sub-interface and not a known virtual kind.
pub fn physical(i: &IfaceStat<'_>) -> bool {
    if !i.up || i.loopback || !i.has_mac {
        return false;
    }
    // VLAN sub-interfaces (eth0.100) carry traffic already counted on their parent
    if i.name.contains('.') {
        return false;
    }
    !VIRTUAL_PREFIXES.iter().any(|p| i.name.starts_with(p))
}

/// Per-second throughput between two counter snapshots; a counter that went backwards yields 0 for that interval
/// and interfaces that never carried traffic are omitted.
pub fn rates(
    prev: &BTreeMap<String, NetCounter>,
    cur: &BTreeMap<String, NetCounter>,
    secs: f64,
) -> NetUsage {
    let mut u = NetUsage::default();
    for (name, c) in cur {
        if c.rx == 0 && c.tx == 0 {
            continue;
        }
        let mut iu = IfaceUsage {
            name: name.clone(),
            rx_total: c.rx,
            tx_total: c.tx,
            ..Default::default()
        };
        if let Some(p) = prev.get(name).filter(|_| secs > 0.0) {
            if c.rx >= p.rx {
                iu.rx_bps = round2((c.rx - p.rx) as f64 / secs);
            }
            if c.tx >= p.tx {
                iu.tx_bps = round2((c.tx - p.tx) as f64 / secs);
            }
        }
        u.rx_bps += iu.rx_bps;
        u.tx_bps += iu.tx_bps;
        u.rx_total += c.rx;
        u.tx_total += c.tx;
        u.ifaces.push(iu);
    }
    u.rx_bps = round2(u.rx_bps);
    u.tx_bps = round2(u.tx_bps);
    u
}

/// Stateful sampler turning cumulative interface counters into rates.
#[derive(Debug)]
pub struct NetSampler {
    networks: Networks,
    prev: BTreeMap<String, NetCounter>,
    prev_at: Option<Instant>,
    include: Vec<String>,
    include_at: Option<Instant>,
}

impl Default for NetSampler {
    fn default() -> Self {
        Self::new()
    }
}

impl NetSampler {
    pub fn new() -> Self {
        Self {
            networks: Networks::new(),
            prev: BTreeMap::new(),
            prev_at: None,
            include: Vec::new(),
            include_at: None,
        }
    }

    /// Re-reads interface attributes at most every 30s so hot-plugged NICs appear without a per-tick syscall.
    /// Returns the new sorted physical interface list when it was refreshed.
    fn refresh_interfaces(&mut self, now: Instant) -> Option<&[String]> {
        if self
            .include_at
            .is_some_and(|at| now.duration_since(at) < INTERFACE_REFRESH)
        {
            return None;
        }
        let flags = interface_flags();
        let mut include: Vec<String> = self
            .networks
            .list()
            .iter()
            .filter(|(name, data)| {
                let (up, loopback) = flags.get(name.as_str()).copied().unwrap_or(DEFAULT_FLAGS);
                physical(&IfaceStat {
                    name,
                    up,
                    loopback,
                    has_mac: !data.mac_address().is_unspecified(),
                })
            })
            .map(|(name, _)| name.clone())
            .collect();
        include.sort_unstable();
        self.include = include;
        self.include_at = Some(now);
        Some(&self.include)
    }

    fn read(&mut self, now: Instant) -> (BTreeMap<String, NetCounter>, Option<Vec<String>>) {
        self.networks.refresh(true);
        let refreshed = self.refresh_interfaces(now).map(<[String]>::to_vec);
        let list = self.networks.list();
        let counters = self
            .include
            .iter()
            .filter_map(|name| {
                list.get(name).map(|d| {
                    let c = NetCounter {
                        rx: d.total_received(),
                        tx: d.total_transmitted(),
                    };
                    (name.clone(), c)
                })
            })
            .collect();
        (counters, refreshed)
    }

    /// Resets the delta baseline so the next sample covers exactly one interval.
    pub fn prime(&mut self, now: Instant) -> Option<Vec<String>> {
        let (cur, refreshed) = self.read(now);
        self.prev = cur;
        self.prev_at = Some(now);
        refreshed
    }

    /// Rates since the previous call, plus the physical interface list when it was refreshed.
    pub fn sample(&mut self, now: Instant) -> (NetUsage, Option<Vec<String>>) {
        let (cur, refreshed) = self.read(now);
        let secs = self
            .prev_at
            .map_or(0.0, |at| now.duration_since(at).as_secs_f64());
        let usage = rates(&self.prev, &cur, secs);
        self.prev = cur;
        self.prev_at = Some(now);
        (usage, refreshed)
    }
}

/// Windows lists only connected hardware interfaces in sysinfo, so missing flags mean "up".
const DEFAULT_FLAGS: (bool, bool) = (cfg!(windows), false);

/// `(up, loopback)` per interface name from `getifaddrs`.
#[cfg(unix)]
#[allow(unsafe_code)]
fn interface_flags() -> HashMap<String, (bool, bool)> {
    let mut out = HashMap::new();
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills `head` with a list we only read and release with freeifaddrs below.
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return out;
    }
    let mut cur = head;
    while !cur.is_null() {
        // SAFETY: `cur` is a non-null node of the list owned by `head`.
        let ifa = unsafe { &*cur };
        if !ifa.ifa_name.is_null() {
            // SAFETY: ifa_name is a NUL-terminated C string valid until freeifaddrs.
            let name = unsafe { std::ffi::CStr::from_ptr(ifa.ifa_name) };
            let flags = ifa.ifa_flags as libc::c_int;
            out.entry(name.to_string_lossy().into_owned()).or_insert((
                flags & libc::IFF_UP != 0,
                flags & libc::IFF_LOOPBACK != 0,
            ));
        }
        cur = ifa.ifa_next;
    }
    // SAFETY: `head` came from a successful getifaddrs call and is freed exactly once.
    unsafe { libc::freeifaddrs(head) };
    out
}

#[cfg(not(unix))]
fn interface_flags() -> HashMap<String, (bool, bool)> {
    HashMap::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counters(items: &[(&str, u64, u64)]) -> BTreeMap<String, NetCounter> {
        items
            .iter()
            .map(|(n, rx, tx)| (n.to_string(), NetCounter { rx: *rx, tx: *tx }))
            .collect()
    }

    #[test]
    fn rates_compute_per_second_and_skip_counter_reset() {
        let prev = counters(&[("en0", 1000, 500), ("en1", 9000, 9000)]);
        let cur = counters(&[("en0", 3000, 1500), ("en1", 10, 20), ("en2", 0, 0)]);

        let u = rates(&prev, &cur, 2.0);

        assert_eq!((u.rx_bps, u.tx_bps), (1000.0, 500.0));
        assert_eq!(u.ifaces.len(), 2, "silent en2 must be dropped");
        assert_eq!(u.ifaces[1].name, "en1");
        assert_eq!(u.ifaces[1].rx_bps, 0.0, "counter reset yields 0");
        assert_eq!((u.rx_total, u.tx_total), (3010, 1520));
    }

    #[test]
    fn physical_skips_bridges_bonds_and_vlans() {
        let cases = [
            ("eth0", true),
            ("en0", true),
            ("Wi-Fi", true),
            ("br0", false),
            ("bond0", false),
            ("eth0.100", false),
            ("docker0", false),
            ("utun3", false),
        ];
        for (name, want) in cases {
            let stat = IfaceStat {
                name,
                up: true,
                loopback: false,
                has_mac: true,
            };
            assert_eq!(physical(&stat), want, "{name}");
        }
        let down = IfaceStat {
            name: "en0",
            up: false,
            loopback: false,
            has_mac: true,
        };
        assert!(!physical(&down));
    }

    #[test]
    fn sampler_reads_host_counters() {
        let mut n = NetSampler::new();
        let start = Instant::now();
        let listed = n.prime(start);
        assert!(listed.is_some(), "first read must publish the interface list");
        let (usage, refreshed) = n.sample(start + Duration::from_secs(1));
        assert!(refreshed.is_none(), "list refresh is throttled");
        assert!(usage.rx_bps >= 0.0 && usage.tx_bps >= 0.0);
    }
}
