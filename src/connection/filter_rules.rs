//! Pure firewall inputs. Test the same rules on every host without network privileges.
#[cfg(any(test, target_os = "linux"))]
pub(super) mod linux {
    use std::net::SocketAddr;
    pub fn policy(table: &str, peer: SocketAddr) -> String {
        let family = if peer.is_ipv4() { "ip" } else { "ip6" };
        format!(
            r#"create table inet {table}
add set inet {table} guard {{ type nf_proto; flags timeout; timeout 60s; }}
add element inet {table} guard {{ ipv4, ipv6 }}
add chain inet {table} outbound {{ type filter hook output priority -5; policy accept; }}
add rule inet {table} outbound oifname {{ "lo", "Feint" }} accept
add rule inet {table} outbound {family} daddr {} meta l4proto {{ tcp, udp }} th dport {} accept
add rule inet {table} outbound meta nfproto @guard drop
"#,
            peer.ip(),
            peer.port()
        )
    }
    #[test]
    fn scoped_guard() {
        let rules = policy("feint_test", "[2001:db8::1]:443".parse().unwrap());
        assert!(rules.contains("ip6 daddr 2001:db8::1"));
        assert!(rules.contains("th dport 443"));
        assert!(rules.contains("meta nfproto @guard drop"));
        assert!(!rules.contains("flush ruleset"));
        if let Some(dir) = std::env::var_os("FEINT_FILTER_FIXTURES") {
            let path = std::path::Path::new(&dir);
            std::fs::write(path.join("feint-v6.nft"), rules).unwrap();
            std::fs::write(
                path.join("feint-v4.nft"),
                policy("feint_test", "192.0.2.1:443".parse().unwrap()),
            )
            .unwrap();
        }
    }
}
#[cfg(any(test, target_os = "macos"))]
pub(super) mod mac {
    use crate::profiles::feed::Result;
    use std::net::SocketAddr;
    pub const ERROR: &str = "mac.guard";
    pub fn configured(status: &str, rules: &str) -> bool {
        status.lines().any(|l| l.starts_with("Status: Enabled"))
            && matches!(
                rules
                    .lines()
                    .find(|line| !line.trim().is_empty())
                    .map(str::trim),
                Some("anchor \"feint/*\" all" | "anchor \"feint/*\"")
            )
    }
    pub fn policy(dev: &str, peer: SocketAddr) -> Result<String> {
        let index = dev.strip_prefix("utun").ok_or(ERROR)?;
        if index.is_empty()
            || index.len() > 6
            || !index.bytes().all(|b| b.is_ascii_digit())
            || peer.ip().is_unspecified()
            || peer.ip().is_multicast()
            || peer.port() == 0
        {
            return Err(ERROR);
        }
        // No pass rules: the host firewall continues to govern allowed traffic.
        let ip = peer.ip();
        let port = peer.port();
        Ok(format!(
            "table <feint_exempt> const {{ 127.0.0.0/8, ::1, {ip} }}\nblock drop out quick on ! {dev} from any to ! <feint_exempt>\nblock drop out quick on ! {dev} proto {{ tcp, udp }} from any to {ip} port != {port}\n"
        ))
    }
    #[test]
    fn requires_explicit_wildcard_before_other_filters() {
        let status = "Status: Enabled for 1 day";
        assert!(configured(status, "anchor \"feint/*\" all\npass all"));
        assert!(!configured(
            status,
            "pass quick all\nanchor \"feint/*\" all"
        ));
        assert!(!configured("Status: Disabled", "anchor \"feint/*\" all"));
    }
    #[test]
    fn only_tunnel_and_pinned_address_are_exempt() {
        let addr = "[2001:db8::1]:443".parse().unwrap();
        let rules = policy("utun5", addr).unwrap();
        assert!(rules.contains("on ! utun5"));
        assert!(rules.contains("to 2001:db8::1 port != 443"));
        assert!(!rules.contains("pass "));
        assert!(policy("utun5\npass all", addr).is_err());
        if let Some(dir) = std::env::var_os("FEINT_FILTER_FIXTURES") {
            let path = std::path::Path::new(&dir);
            std::fs::write(path.join("feint-v6.pf"), rules).unwrap();
            std::fs::write(
                path.join("feint-v4.pf"),
                policy("utun5", "192.0.2.1:443".parse().unwrap()).unwrap(),
            )
            .unwrap();
        }
    }
}
