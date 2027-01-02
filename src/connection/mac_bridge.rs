//! Only a typed loopback bridge crosses the privilege boundary.
use crate::{profiles::feed::Result, settings::Settings};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
const ERROR: &str = "mac.tunnel";
#[derive(Serialize, Deserialize)]
pub struct Bridge {
    pub peer: Option<std::net::SocketAddr>,
    normal: u16,
    selected: u16,
    password: String,
    apps: Vec<String>,
}
impl Bridge {
    pub fn prepare(
        config: &mut Value,
        settings: &Settings,
        peer: Option<std::net::SocketAddr>,
    ) -> Result<Self> {
        let normal = super::engine::free_port()?;
        let selected = super::engine::free_port()?;
        if normal == selected {
            return Err(ERROR);
        }
        let password = uuid::Uuid::new_v4().simple().to_string();
        let inputs = config["inbounds"].as_array_mut().ok_or(ERROR)?;
        inputs.retain(|v| v["type"] != "tun");
        for (port, tag) in [(normal, "bridge"), (selected, "selected")] {
            inputs.push(
                json!({"type":"socks","tag":tag,"listen":"127.0.0.1","listen_port":port,
                "users":[{"username":"feint","password":password}]}),
            );
        }
        let rules = config["route"]["rules"].as_array_mut().ok_or(ERROR)?;
        rules.retain(|v| v.get("process_path").is_none() && v.get("process_name").is_none());
        let target = if settings.rules.only || settings.kill_switch {
            "vpn"
        } else {
            "direct"
        };
        // DNS must take the same secure path even for split-routed apps.
        let position = rules
            .iter()
            .position(|v| v["action"] == "hijack-dns")
            .ok_or(ERROR)?;
        rules.insert(
            position + 1,
            json!({"inbound":["selected"],"action":"route","outbound":target}),
        );
        Ok(Self {
            peer,
            normal,
            selected,
            password,
            apps: if settings.kill_switch {
                vec![]
            } else {
                settings.rules.apps.clone()
            },
        })
    }

    pub fn config(&self) -> Result<Value> {
        if self.normal < 1024
            || self.selected < 1024
            || self.normal == self.selected
            || self.password.len() != 32
            || !self.password.bytes().all(|b| b.is_ascii_hexdigit())
            || self.apps.len() > 1024
        {
            return Err(ERROR);
        }
        let outbound = |port: u16, tag: &str| {
            json!({"type":"socks","tag":tag,"server":"127.0.0.1","server_port":port,
            "username":"feint","password":self.password,"version":"5"})
        };
        // Resolve process matches here, before forwarding to the user's SOCKS listener.
        let mut rules = vec![
            json!({"process_path":["/Applications/Feint.app/Contents/Helpers/sing-box","/Applications/Feint.app/Contents/Helpers/xray","/Library/PrivilegedHelperTools/cloud.feint.sing-box"],"action":"route","outbound":"direct"}),
        ];
        // An implicit TUN DNS address would be intercepted in this helper,
        // which has no encrypted upstreams. Forward to the user's DNS policy.
        rules.push(json!({"port":53,"action":"route","outbound":"bridge"}));
        if !self.apps.is_empty() {
            rules.push(json!({"process_name":self.apps,"action":"route","outbound":"selected"}));
        }
        Ok(json!({
            "log":{"disabled":true},
            "inbounds":[{"type":"tun","address":["172.29.155.1/30","fdfe:dcba:9876::1/126"],"auto_route":true,"dns_address":["172.29.155.2","fdfe:dcba:9876::2"],"strict_route":true,"mtu":1400,"stack":"mixed"}],
            "outbounds":[outbound(self.normal,"bridge"),outbound(self.selected,"selected"),{"type":"direct","tag":"direct"}],
            "route":{"auto_detect_interface":true,"rules":rules,"final":"bridge"}
        }))
    }
}
