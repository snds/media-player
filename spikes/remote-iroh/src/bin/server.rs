// usage: iroh-server <ticket-file> <seconds> [--relay-only] [--path-idle-ms N]
use iroh::endpoint::presets;
use iroh::Endpoint;
use remote_iroh::net;
use std::time::{Duration, Instant};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let secs: u64 = a[2].parse()?;
    let relay_only = a.iter().any(|x| x == "--relay-only");
    let mut b = Endpoint::builder(presets::N0).alpns(vec![net::ALPN.to_vec()]);
    if relay_only {
        b = b.clear_ip_transports();
    }
    if let Some(i) = a.iter().position(|x| x == "--path-idle-ms") {
        b = b.transport_config(net::transport(a[i + 1].parse()?));
    }
    let t0 = Instant::now();
    let ep = b.bind().await.map_err(|e| anyhow::anyhow!("{e:?}"))?;
    tokio::time::timeout(Duration::from_secs(10), ep.online()).await.ok();
    println!("online in {} ms", t0.elapsed().as_millis());
    tokio::time::sleep(Duration::from_secs(2)).await;
    let addr = ep.addr();
    std::fs::write(&a[1], serde_json::to_string(&addr)?)?;
    for ta in addr.addrs.iter() {
        println!("advertises {}", net::describe(ta));
    }
    println!("net report: {}", net::safe_net_report(&ep));
    println!("SERVER-READY");
    tokio::spawn(net::serve(ep.clone()));
    tokio::time::sleep(Duration::from_secs(secs)).await;
    Ok(())
}
