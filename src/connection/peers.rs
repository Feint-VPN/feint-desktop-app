//! Group native and Xray routes behind a single sing-box selector.
//! One password-protected loopback listener per Xray route, one Xray process.
use super::{Result, Route, Value, free_port, json};

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

// Resolve independent host names concurrently before the tunnel takes over.
// The connection worker must remain stoppable even if OS DNS is stalled.
fn bootstrap<'a>(hosts: impl Iterator<Item = &'a str>) -> HashMap<&'a str, IpAddr> {
    let mut addresses = HashMap::new();
    let mut pending = Vec::new();
    for host in hosts {
        if let Ok(ip) = host.parse::<IpAddr>() {
            addresses.insert(host, ip);
        } else if !pending.contains(&host) {
            pending.push(host);
        }
    }
    if pending.is_empty() {
        return addresses;
    }
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(4)
        .build()
    else {
        return addresses;
    };
    runtime.block_on(async {
        use futures_util::{StreamExt, stream::FuturesUnordered};
        let mut jobs = pending
            .into_iter()
            .map(|name| async move {
                let addr = tokio::net::lookup_host((name, 0))
                    .await
                    .ok()
                    .and_then(|mut it| it.next());
                (name, addr)
            })
            .collect::<FuturesUnordered<_>>();
        let _ = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some((host, addr)) = jobs.next().await {
                if let Some(a) = addr {
                    addresses.insert(host, a.ip());
                }
            }
        })
        .await;
    });
    runtime.shutdown_background();
    addresses
}

pub(super) fn resolve(route: &Route) -> Option<SocketAddr> {
    let ip = *bootstrap(std::iter::once(route.host.as_str())).get(route.host.as_str())?;
    Some(SocketAddr::new(ip, route.port))
}

pub(super) fn pin_candidates(routes: &mut Vec<Route>) -> Result<()> {
    let names = routes.iter().map(|r| r.host.clone()).collect::<Vec<_>>();
    let addresses = bootstrap(names.iter().map(String::as_str));
    routes.retain_mut(|r| {
        let Some(ip) = addresses.get(r.host.as_str()) else {
            return false;
        };
        if r.xray() {
            r.outbound["settings"]["address"] = json!(ip.to_string());
        } else {
            r.outbound["server"] = json!(ip.to_string());
        }
        true
    });
    if routes.is_empty() {
        return Err("server.resolve_failed");
    }
    Ok(())
}

pub(super) fn outbounds(routes: &[Route], probe: bool) -> Result<(Vec<Value>, Option<Value>)> {
    if routes.is_empty() {
        return Err("profiles.add_first");
    }
    let mut native = Vec::new();
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    let mut rules = Vec::new();
    let mut group = Vec::new();
    let automatic = routes.len() > 1;
    for (i, r) in routes.iter().enumerate() {
        let tag = if automatic {
            format!("peer-{i}")
        } else {
            "vpn".to_owned()
        };
        group.push(tag.clone());
        let mut out = r.outbound.clone();
        out["tag"] = json!(tag);
        if r.xray() {
            let bridge = free_port()?;
            let key = uuid::Uuid::new_v4().simple().to_string();
            let input = format!("in-{i}");
            inputs.push(json!({"tag":input,"listen":"127.0.0.1","port":bridge,
                "protocol":"socks","settings":{"auth":"password","accounts":[{"user":"feint","pass":key}],"udp":true,"ip":"127.0.0.1"}}));
            outputs.push(out);
            rules.push(json!({"type":"field","inboundTag":[input],"outboundTag":tag}));
            out = json!({"type":"socks","tag":tag,"server":"127.0.0.1","server_port":bridge,
                "username":"feint","password":key,"version":"5"});
        }
        native.push(out);
    }
    if automatic {
        native.insert(
            0,
            json!({"type":"urltest","tag":"vpn","outbounds":group,
            "url":"https://www.gstatic.com/generate_204","interval":"1m",
            "tolerance":60,"interrupt_exist_connections":false}),
        );
    }
    native.push(json!({"type":"direct","tag":"direct"}));
    let xray = (!outputs.is_empty()).then(|| {
        json!({
        "log":{"loglevel":if probe{"none"}else{"info"}},"inbounds":inputs,
        "outbounds":outputs,"routing":{"rules":rules}})
    });
    Ok((native, xray))
}
