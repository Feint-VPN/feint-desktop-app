//! Drain both pipes independently of UI speed. Only fixed diagnostic terms
//! reach the queue, never user-controlled addresses, paths, links or keys.
use std::{collections::VecDeque, io::Read, process::Child, sync::Mutex};
const CAPACITY: usize = 96;
static PENDING: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

pub fn attach(child: &mut Child, source: &'static str) {
    if let Some(pipe) = child.stdout.take() {
        reader(pipe, source);
    }
    if let Some(pipe) = child.stderr.take() {
        reader(pipe, source);
    }
}
fn reader(mut pipe: impl Read + Send + 'static, source: &'static str) {
    let _ = std::thread::Builder::new()
        .name("core-log".into())
        .spawn(move || {
            let mut buf = [0; 4096];
            let mut row = Vec::with_capacity(1024);
            while let Ok(n) = pipe.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for &b in &buf[..n] {
                    if b == b'\n' || b == b'\r' {
                        capture(source, &row);
                        row.clear();
                    } else if row.len() < 1024 {
                        row.push(b);
                    }
                }
            }
            capture(source, &row);
        });
}
fn summarize(raw: &str) -> Option<String> {
    let s = raw.to_ascii_lowercase();
    let level = if s.contains("fatal") {
        "FATAL"
    } else if s.contains("error") || s.contains("failed") {
        "ERROR"
    } else if s.contains("warn") {
        "WARN"
    } else {
        "INFO"
    };
    let fields = [
        "sing-box started",
        "reading config",
        "xray",
        "windivert",
        "winws",
        "clash-api",
        "updated default interface",
        "inbound/mixed",
        "inbound/tun",
        "outbound",
        "socks",
        "trojan",
        "hysteria2",
        "vless",
        "vmess",
        "shadowsocks",
        "tailscale",
        "dns",
        "udp",
        "tcp",
        "tls",
        "quic",
        "handshake",
        "certificate",
        "authentication",
        "listening",
        "server started",
        "started at",
        "connection from",
        "connection to",
        "accepted",
        "rejected",
        "invalid",
        "failed to start",
        "failed to parse",
        "failed to connect",
        "connection refused",
        "reset by peer",
        "deadline exceeded",
        "timed out",
        "timeout",
        "closed",
        "no route",
        "not found",
        "unreachable",
        "address already in use",
        "bind:",
        "access is denied",
        "permission denied",
        "forbidden",
        "driver",
        "filters",
        "capture",
        "eof",
    ];
    let mut parts: Vec<_> = fields
        .iter()
        .filter_map(|&token| s.find(token).map(|pos| (pos, token)))
        .collect();
    parts.sort_unstable_by_key(|v| v.0);
    let mut end = 0;
    parts.retain(|&(pos, word)| {
        if pos < end {
            return false;
        }
        end = pos + word.len();
        true
    });
    if parts.is_empty() && level == "INFO" {
        return None;
    }
    if parts.is_empty() {
        parts.push((0, "details hidden"));
    }
    Some(format!(
        "{level} {}",
        parts
            .into_iter()
            .take(7)
            .map(|(_, word)| word)
            .collect::<Vec<_>>()
            .join(" ")
    ))
}
fn capture(source: &str, line: &[u8]) {
    if line.is_empty() {
        return;
    }
    if source == "sing-box"
        && let Ok(text) = std::str::from_utf8(line)
        && text.contains("https://login.tailscale.com/")
    {
        crate::network::tail::capture(text);
        return;
    }
    let Some(detail) = summarize(&String::from_utf8_lossy(line)) else {
        return;
    };
    let msg = crate::network::logs::line(source, &detail);
    if let Ok(mut pending) = PENDING.lock() {
        if pending.back() == Some(&msg) {
            return;
        }
        if pending.len() >= CAPACITY {
            pending.pop_front();
        }
        pending.push_back(msg);
    }
}
pub fn drain() -> VecDeque<String> {
    PENDING
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default()
}
#[test]
fn no_raw_endpoint_or_credentials() {
    assert_eq!(
        summarize("tcp server started at 127.0.0.1:8080").unwrap(),
        "INFO tcp server started"
    );
    let result=summarize("ERROR inbound/mixed: connection from 127.0.0.1:8000 to https://private.example/a?key=secret failed to connect").unwrap();
    assert!(result.contains("ERROR") && result.contains("failed to connect"));
    for secret in ["secret", "private", "127.0", "8000", "https://"] {
        assert!(!result.contains(secret));
    }
}
