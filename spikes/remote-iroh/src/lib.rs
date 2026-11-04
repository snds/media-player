//! SRV-008 spike, throwaway. One small transfer protocol over iroh, shared by the
//! native binaries and by the Swift and Kotlin hello-worlds through UniFFI.
uniffi::setup_scaffolding!();

use std::sync::OnceLock;

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum SpikeError {
    #[error("{detail}")]
    Failed { detail: String },
}

fn rt() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("runtime")
    })
}

/// Runs one client session and returns the JSON report.
#[uniffi::export]
pub async fn run_client(ticket: String, opts_json: String) -> Result<String, SpikeError> {
    #[cfg(feature = "with-iroh")]
    {
        let joined = rt()
            .spawn(async move {
                let opts: net::ClientOpts = serde_json::from_str(&opts_json)?;
                let report = net::client(&ticket, opts).await?;
                anyhow::Ok(serde_json::to_string(&report)?)
            })
            .await;
        match joined {
            Ok(Ok(s)) => Ok(s),
            Ok(Err(e)) => Err(SpikeError::Failed { detail: format!("{e:#}") }),
            Err(e) => Err(SpikeError::Failed { detail: e.to_string() }),
        }
    }
    #[cfg(not(feature = "with-iroh"))]
    {
        let n = rt().spawn(async move { ticket.len() + opts_json.len() }).await.unwrap_or(0);
        Err(SpikeError::Failed { detail: format!("baseline build, no iroh ({n})") })
    }
}

#[cfg(feature = "with-iroh")]
pub mod net {
    use anyhow::{anyhow, Context, Result};
    use iroh::endpoint::{presets, Connection, PathEvent};
    use iroh::{Endpoint, EndpointAddr, EndpointId, TransportAddr, Watcher};
    use serde::{Deserialize, Serialize};
    use std::net::{IpAddr, SocketAddr};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    pub const ALPN: &[u8] = b"media-player/spike-srv008/1";

    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    #[serde(default)]
    pub struct ClientOpts {
        pub label: String,
        /// No UDP socket at all, so only a relay can carry the connection.
        pub relay_only: bool,
        /// No relay and no lookup service, so only a LAN address can work.
        pub ip_only: bool,
        /// Dial by endpoint ID alone, using n0's public lookup service.
        pub by_id: bool,
        pub wait_direct_secs: u64,
        pub pings: u32,
        pub download_mb: Vec<u64>,
        /// Sends one small request every 200 ms for this long and records the path.
        pub timeline_secs: u64,
        /// When above zero, a direct path counts as dead after this long without traffic.
        pub path_idle_ms: u64,
    }

    /// Faster detection of a dead path than iroh's default of 15 seconds.
    pub fn transport(path_idle_ms: u64) -> iroh::endpoint::QuicTransportConfig {
        let d = Duration::from_millis(path_idle_ms);
        iroh::endpoint::QuicTransportConfig::builder()
            .default_path_max_idle_timeout(d)
            .default_path_keep_alive_interval(d / 3)
            .build()
    }

    #[derive(Debug, Default, Serialize)]
    pub struct Download {
        pub mb: u64,
        pub ms: u64,
        pub mbit_s: f64,
        pub path_after: String,
    }

    #[derive(Debug, Serialize)]
    pub struct Tick {
        pub t_ms: u64,
        pub ms: u64,
        pub path: String,
        pub ok: bool,
    }

    #[derive(Debug, Default, Serialize)]
    pub struct Report {
        pub label: String,
        pub bind_ms: u64,
        pub online_ms: Option<u64>,
        pub connect_ms: u64,
        pub first_path: String,
        pub direct_ms: Option<u64>,
        pub final_path: String,
        pub open_paths: Vec<String>,
        pub ping_ms_min: Option<f64>,
        pub ping_ms_median: Option<f64>,
        pub downloads: Vec<Download>,
        pub timeline: Vec<Tick>,
        pub events: Vec<String>,
        pub net_report: String,
    }

    /// Hides public addresses, so reports can be kept in the repo.
    pub fn describe_ip(a: &SocketAddr) -> String {
        let private = match a.ip() {
            IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local(),
            IpAddr::V6(v) => {
                v.is_loopback() || v.is_unicast_link_local() || v.is_unique_local()
            }
        };
        if private {
            format!("direct-lan {a}")
        } else if a.is_ipv4() {
            "direct-public-v4 (address hidden)".into()
        } else {
            "direct-public-v6 (address hidden)".into()
        }
    }

    pub fn describe(a: &TransportAddr) -> String {
        match a {
            TransportAddr::Relay(u) => format!("relay {u}"),
            TransportAddr::Ip(s) => describe_ip(s),
            _ => "other".into(),
        }
    }

    pub fn selected(conn: &Connection) -> String {
        conn.paths()
            .iter()
            .find(|p| p.is_selected())
            .map(|p| describe(p.remote_addr()))
            .unwrap_or_else(|| "none".into())
    }

    pub fn selected_is_ip(conn: &Connection) -> bool {
        conn.paths().iter().any(|p| p.is_selected() && p.is_ip())
    }

    /// The parts of iroh's network report that are safe to keep.
    pub fn safe_net_report(ep: &Endpoint) -> String {
        let mut w = ep.net_report();
        match w.get() {
            Some(r) => format!(
                "udp_v4={} udp_v6={} mapping_varies_v4={:?} mapping_varies_v6={:?} preferred_relay={:?} has_global_v4={} has_global_v6={} captive={:?}",
                r.udp_v4,
                r.udp_v6,
                r.mapping_varies_by_dest_ipv4,
                r.mapping_varies_by_dest_ipv6,
                r.preferred_relay.as_ref().map(|u| u.to_string()),
                r.global_v4.is_some(),
                r.global_v6.is_some(),
                r.captive_portal
            ),
            None => "none yet".into(),
        }
    }

    pub async fn serve(ep: Endpoint) {
        let t0 = Instant::now();
        while let Some(inc) = ep.accept().await {
            let Ok(accepting) = inc.accept() else { continue };
            tokio::spawn(async move {
                let Ok(conn) = accepting.await else {
                    println!("{:>7} ms  handshake failed", t0.elapsed().as_millis());
                    return;
                };
                let id = conn.stable_id();
                println!("{:>7} ms  conn {id} accepted, path {}", t0.elapsed().as_millis(), selected(&conn));
                let c2 = conn.clone();
                tokio::spawn(async move {
                    use tokio_stream_lite::next;
                    let mut ev = c2.path_events();
                    while let Some(e) = next(&mut ev).await {
                        if let PathEvent::Selected { remote_addr, .. } = e {
                            println!("{:>7} ms  conn {id} selected {}", t0.elapsed().as_millis(), describe(&remote_addr));
                        }
                    }
                });
                while let Ok((mut send, mut recv)) = conn.accept_bi().await {
                    tokio::spawn(async move {
                        let mut h = [0u8; 8];
                        if recv.read_exact(&mut h).await.is_err() {
                            return;
                        }
                        let mut left = u64::from_le_bytes(h);
                        let chunk = vec![0u8; 64 * 1024];
                        if left == 0 {
                            let _ = send.write_all(&[1]).await;
                        }
                        while left > 0 {
                            let n = left.min(chunk.len() as u64) as usize;
                            if send.write_all(&chunk[..n]).await.is_err() {
                                return;
                            }
                            left -= n as u64;
                        }
                        let _ = send.finish();
                        let _ = send.stopped().await;
                    });
                }
                println!("{:>7} ms  conn {id} closed", t0.elapsed().as_millis());
            });
        }
    }

    /// Small local stand-in, so the spike does not depend on a stream helper crate.
    pub mod tokio_stream_lite {
        use std::future::poll_fn;
        use std::pin::Pin;
        pub async fn next<S>(s: &mut S) -> Option<S::Item>
        where
            S: futures_core::Stream + Unpin,
        {
            poll_fn(|cx| Pin::new(&mut *s).poll_next(cx)).await
        }
    }

    async fn fetch(conn: &Connection, bytes: u64) -> Result<u64> {
        let (mut send, mut recv) = conn.open_bi().await?;
        send.write_all(&bytes.to_le_bytes()).await?;
        send.finish()?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut got = 0u64;
        while let Some(n) = recv.read(&mut buf).await? {
            got += n as u64;
        }
        Ok(got)
    }

    pub async fn client(ticket: &str, o: ClientOpts) -> Result<Report> {
        let mut r = Report { label: o.label.clone(), ..Default::default() };
        let addr: EndpointAddr = serde_json::from_str(ticket).context("ticket")?;
        let target: EndpointAddr = if o.by_id {
            let id: EndpointId = addr.id;
            EndpointAddr::new(id)
        } else if o.relay_only {
            let relays: Vec<TransportAddr> =
                addr.relay_urls().cloned().map(TransportAddr::Relay).collect();
            EndpointAddr::from_parts(addr.id, relays)
        } else if o.ip_only {
            let ips: Vec<TransportAddr> = addr.ip_addrs().copied().map(TransportAddr::Ip).collect();
            EndpointAddr::from_parts(addr.id, ips)
        } else {
            addr
        };

        let t0 = Instant::now();
        let mut b = if o.ip_only {
            Endpoint::builder(presets::Minimal)
        } else if o.relay_only {
            Endpoint::builder(presets::N0).clear_ip_transports()
        } else {
            Endpoint::builder(presets::N0)
        };
        if o.path_idle_ms > 0 {
            b = b.transport_config(transport(o.path_idle_ms));
        }
        let ep = b.bind().await.context("bind")?;
        r.bind_ms = t0.elapsed().as_millis() as u64;

        let online: Arc<Mutex<Option<u64>>> = Default::default();
        if !o.ip_only {
            let (ep2, on2) = (ep.clone(), online.clone());
            tokio::spawn(async move {
                ep2.online().await;
                *on2.lock().unwrap() = Some(t0.elapsed().as_millis() as u64);
            });
        }

        let t_conn = Instant::now();
        let conn = tokio::time::timeout(Duration::from_secs(45), ep.connect(target, ALPN))
            .await
            .map_err(|_| anyhow!("connect timed out after 45 s"))?
            .context("connect")?;
        r.connect_ms = t_conn.elapsed().as_millis() as u64;
        r.first_path = selected(&conn);

        let events: Arc<Mutex<Vec<String>>> = Default::default();
        {
            let (c2, ev2) = (conn.clone(), events.clone());
            tokio::spawn(async move {
                let mut ev = c2.path_events();
                while let Some(e) = tokio_stream_lite::next(&mut ev).await {
                    let s = match e {
                        PathEvent::Opened { remote_addr, .. } => format!("opened {}", describe(&remote_addr)),
                        PathEvent::Closed { remote_addr, .. } => format!("closed {}", describe(&remote_addr)),
                        PathEvent::Selected { remote_addr, .. } => format!("selected {}", describe(&remote_addr)),
                        _ => "other".into(),
                    };
                    ev2.lock().unwrap().push(format!("{} ms {s}", t_conn.elapsed().as_millis()));
                }
            });
        }

        // How long until a direct path carries the traffic, counted from connect start.
        let mut waited = Instant::now();
        let limit = Duration::from_secs(o.wait_direct_secs);
        while waited.elapsed() < limit {
            if selected_is_ip(&conn) {
                r.direct_ms = Some(t_conn.elapsed().as_millis() as u64);
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        waited = Instant::now();
        let _ = waited;

        if o.pings > 0 {
            let mut v = Vec::new();
            for _ in 0..o.pings {
                let t = Instant::now();
                fetch(&conn, 0).await?;
                v.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            r.ping_ms_min = v.first().copied();
            r.ping_ms_median = v.get(v.len() / 2).copied();
        }

        for &mb in &o.download_mb {
            let t = Instant::now();
            let got = fetch(&conn, mb * 1024 * 1024).await?;
            let s = t.elapsed().as_secs_f64();
            r.downloads.push(Download {
                mb,
                ms: (s * 1000.0) as u64,
                mbit_s: (got as f64 * 8.0 / 1e6 / s * 10.0).round() / 10.0,
                path_after: selected(&conn),
            });
        }

        // About 320 KB/s at most, so a relay never carries much.
        let t_line = Instant::now();
        while t_line.elapsed().as_secs() < o.timeline_secs {
            let t = Instant::now();
            let res = tokio::time::timeout(Duration::from_secs(30), fetch(&conn, 64 * 1024)).await;
            let ok = matches!(res, Ok(Ok(_)));
            r.timeline.push(Tick {
                t_ms: t_line.elapsed().as_millis() as u64,
                ms: t.elapsed().as_millis() as u64,
                path: selected(&conn),
                ok,
            });
            let spent = t.elapsed();
            if spent < Duration::from_millis(200) {
                tokio::time::sleep(Duration::from_millis(200) - spent).await;
            }
        }

        r.final_path = selected(&conn);
        r.open_paths = conn.paths().iter().map(|p| describe(p.remote_addr())).collect();
        r.online_ms = *online.lock().unwrap();
        r.net_report = safe_net_report(&ep);
        r.events = events.lock().unwrap().clone();
        conn.close(1u32.into(), b"done");
        tokio::time::timeout(Duration::from_secs(3), ep.close()).await.ok();
        Ok(r)
    }
}
