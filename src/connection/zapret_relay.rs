//! Unix Zapret exposes a single SOCKS5 address. tpws understands CONNECT
//! only, so the bundled sing-box owns UDP ASSOCIATE when UDP is enabled.
use serde_json::{Value, json};

pub(super) fn config(listen: u16, tcp: Option<u16>) -> Value {
    let mut outbounds = vec![json!({"type":"direct","tag":"udp"})];
    let tcp_action = if let Some(port) = tcp {
        outbounds.push(json!({"type":"socks","tag":"tpws","version":"5",
          "server":"127.0.0.1","server_port":port,"network":"tcp"}));
        json!({"network":"tcp","action":"route","outbound":"tpws"})
    } else {
        json!({"network":"tcp","action":"reject"})
    };
    json!({
        "log":{"level":"warn"},
        "inbounds":[{"type":"socks","listen":"127.0.0.1","listen_port":listen}],
        "outbounds":outbounds,
        "dns":{"servers":[{"type":"local","tag":"system"}]},
        "route":{"default_domain_resolver":"system","rules":[tcp_action],"final":"udp"}
    })
}
#[test]
fn separate_tcp_from_direct_datagrams() {
    for tcp in [None, Some(31337)] {
        let config = config(32188, tcp);
        assert_eq!(config["inbounds"][0]["listen"], "127.0.0.1");
        assert_eq!(config["route"]["final"], "udp");
        let rule = &config["route"]["rules"][0];
        assert_eq!(rule["network"], "tcp");
        if let Some(port) = tcp {
            assert_eq!(rule["outbound"], "tpws");
            assert_eq!(config["outbounds"][1]["server_port"], port);
        } else {
            assert_eq!(rule["action"], "reject");
        }
    }
}
