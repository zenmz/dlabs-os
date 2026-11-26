//! Print what iroh's own DNS resolver (the one p2pd uses) answers for the relay and pkarr hosts.
//! Usage: cargo run --example dns_probe -- [host ...]

use std::time::Duration;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut hosts: Vec<String> = std::env::args().skip(1).collect();
    if hosts.is_empty() {
        hosts = vec!["usw1-1.relay.n0.iroh.link.".into(), "dns.iroh.link".into()];
    }
    let resolver = iroh::dns::DnsResolver::new();
    for host in hosts {
        let v4: Vec<_> = resolver
            .lookup_ipv4(&host, Duration::from_secs(5))
            .await
            .map(|i| i.collect())
            .unwrap_or_default();
        let v6: Vec<_> = resolver
            .lookup_ipv6(&host, Duration::from_secs(5))
            .await
            .map(|i| i.collect())
            .unwrap_or_default();
        println!("{host}\n  A    {v4:?}\n  AAAA {v6:?}");
    }
    Ok(())
}
