//! Capture before writing. Restore only values that still belong to this session.
use crate::profiles::feed::Result;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    net::SocketAddrV4,
    os::unix::fs::OpenOptionsExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
const READ: &str = "proxy.read_failed";
const WRITE: &str = "proxy.configure_failed";
const RESTORE: &str = "proxy.restore_failed";

fn run(program: &str, args: &[&str]) -> Result<String> {
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| READ)?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => break,
            Ok(Some(_)) => return Err(READ),
            Ok(None) if start.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(12))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(READ);
            }
        }
    }
    let bytes = child.wait_with_output().map_err(|_| READ)?.stdout;
    Ok(String::from_utf8(bytes)
        .map_err(|_| READ)?
        .trim()
        .to_owned())
}

#[derive(Serialize, Deserialize)]
struct Change {
    key: Key,
    before: String,
    after: String,
}

fn journal() -> Result<std::path::PathBuf> {
    Ok(crate::settings::home()?.join("system-proxy.json"))
}
pub fn recover() -> Result<()> {
    let path = journal()?;
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Ok(info) if info.is_file() && info.len() <= 32768 => (),
        _ => return Err(RESTORE),
    }
    let changes: Vec<Change> =
        serde_json::from_slice(&fs::read(&path).map_err(|_| RESTORE)?).map_err(|_| RESTORE)?;
    let mut failed = false;
    for change in changes.iter().rev() {
        match change.key.read() {
            Ok(current) if current == change.after => {
                if change.key.write(&change.before).is_err() {
                    failed = true
                }
            }
            Err(_) => failed = true,
            _ => (),
        }
    }
    if failed {
        return Err(RESTORE);
    }
    fs::remove_file(path).map_err(|_| RESTORE)
}
pub fn enable(addr: SocketAddrV4) -> Result<()> {
    recover()?;
    if !super::valid_address(&addr) {
        return Err(WRITE);
    }
    let mut changes = Vec::new();
    for (key, after) in plan(addr)? {
        let before = key.read()?;
        if before != after {
            changes.push(Change { key, before, after });
        }
    }
    if changes.is_empty() {
        return Ok(());
    }
    let path = journal()?;
    let tmp = path.with_extension(uuid::Uuid::new_v4().simple().to_string());
    let data = serde_json::to_vec(&changes).map_err(|_| WRITE)?;
    if data.len() > 32768 {
        return Err(WRITE);
    }
    let mut f = fs::OpenOptions::new()
        .mode(0o600)
        .create_new(true)
        .write(true)
        .open(&tmp)
        .map_err(|_| WRITE)?;
    f.write_all(&data)
        .and_then(|_| f.sync_all())
        .and_then(|_| fs::rename(tmp, path))
        .map_err(|_| WRITE)?;
    for change in changes {
        if change.key.read().as_ref() != Ok(&change.before)
            || change.key.write(&change.after).is_err()
            || change.key.read().as_ref() != Ok(&change.after)
        {
            recover()?;
            return Err(WRITE);
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[derive(Serialize, Deserialize)]
struct Key(String, String);
#[cfg(target_os = "linux")]
impl Key {
    fn args(&self) -> Result<(&str, &str)> {
        match (self.0.as_str(), self.1.as_str()) {
            ("org.gnome.system.proxy", "mode")
            | (
                "org.gnome.system.proxy.http"
                | "org.gnome.system.proxy.https"
                | "org.gnome.system.proxy.socks",
                "host" | "port",
            ) => Ok((&self.0, &self.1)),
            _ => Err(READ),
        }
    }
    fn read(&self) -> Result<String> {
        let (s, k) = self.args()?;
        run("/usr/bin/gsettings", &["get", s, k])
    }
    fn write(&self, v: &str) -> Result<()> {
        let (s, k) = self.args()?;
        run("/usr/bin/gsettings", &["set", s, k, v]).map(|_| ())
    }
}
#[cfg(target_os = "linux")]
fn plan(addr: SocketAddrV4) -> Result<Vec<(Key, String)>> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !desktop
        .split(':')
        .any(|s| matches!(s, "gnome" | "unity" | "ubuntu"))
    {
        return Err("proxy.unsupported");
    }
    if run(
        "/usr/bin/gsettings",
        &["get", "org.gnome.system.proxy.http", "use-authentication"],
    )? != "false"
    {
        return Err("proxy.auth");
    }
    let mut v = vec![];
    for kind in ["http", "https", "socks"] {
        let schema = format!("org.gnome.system.proxy.{kind}");
        v.push((
            Key(schema.clone(), "host".into()),
            format!("'{}'", addr.ip()),
        ));
        v.push((Key(schema, "port".into()), addr.port().to_string()));
    }
    v.push((
        Key("org.gnome.system.proxy".into(), "mode".into()),
        "'manual'".into(),
    ));
    Ok(v)
}

#[cfg(target_os = "macos")]
#[derive(Serialize, Deserialize)]
struct Key {
    service: String,
    tls: bool,
}
#[cfg(target_os = "macos")]
fn network(args: &[&str]) -> Result<String> {
    let s = run("/usr/sbin/networksetup", args)?;
    if s.contains("** Error:") {
        Err(READ)
    } else {
        Ok(s)
    }
}
#[cfg(target_os = "macos")]
impl Key {
    fn read(&self) -> Result<String> {
        let s = network(&[
            if self.tls {
                "-getsecurewebproxy"
            } else {
                "-getwebproxy"
            },
            &self.service,
        ])?;
        let get = |prefix: &str| {
            s.lines()
                .find_map(|l| l.strip_prefix(prefix))
                .map(str::trim)
                .ok_or(READ)
        };
        if get("Authenticated Proxy Enabled:")? != "0" {
            return Err("proxy.auth");
        }
        let enabled = get("Enabled:")? == "Yes";
        Ok(format!(
            "{} {} {}",
            if enabled { "on" } else { "off" },
            get("Port:")?,
            get("Server:")?
        ))
    }
    fn write(&self, v: &str) -> Result<()> {
        let mut parts = v.splitn(3, ' ');
        let enabled = parts.next().ok_or(WRITE)?;
        let port = parts.next().ok_or(WRITE)?;
        let host = parts.next().ok_or(WRITE)?;
        if !host.is_empty() && port != "0" {
            network(&[
                if self.tls {
                    "-setsecurewebproxy"
                } else {
                    "-setwebproxy"
                },
                &self.service,
                host,
                port,
                "off",
            ])?;
        }
        if enabled == "off" {
            network(&[
                if self.tls {
                    "-setsecurewebproxystate"
                } else {
                    "-setwebproxystate"
                },
                &self.service,
                "off",
            ])?;
        }
        Ok(())
    }
}
#[cfg(target_os = "macos")]
fn plan(addr: SocketAddrV4) -> Result<Vec<(Key, String)>> {
    let route = run("/sbin/route", &["-n", "get", "default"])?;
    let iface = route
        .lines()
        .find_map(|l| l.trim().strip_prefix("interface: "))
        .ok_or(READ)?
        .trim();
    let services = network(&["-listnetworkserviceorder"])?;
    let mut prev = "";
    for line in services.lines() {
        if line.ends_with(&format!("Device: {iface})")) {
            let service = prev.split_once(") ").ok_or(READ)?.1;
            if service.starts_with(['-', '*']) {
                return Err(READ);
            }
            let pac = network(&["-getautoproxyurl", service])?;
            if pac.contains("Enabled: Yes") {
                return Err("proxy.unsupported");
            }
            return Ok([false, true]
                .map(|tls| {
                    (
                        Key {
                            service: service.into(),
                            tls,
                        },
                        format!("on {} {}", addr.port(), addr.ip()),
                    )
                })
                .into());
        }
        prev = line;
    }
    Err(READ)
}
