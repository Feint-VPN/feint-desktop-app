use crate::{
    profiles::feed::{Result, Route},
    settings::{Mode, Settings, home},
};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream, ToSocketAddrs},
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
#[cfg(windows)]
use std::{
    os::windows::{io::AsRawHandle, process::CommandExt},
    ptr::null,
};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::JobObjects::*,
};

const FAIL: &str = "core.start_failed";
pub(super) const TUN_IP: std::net::Ipv4Addr = std::net::Ipv4Addr::new(172, 29, 155, 1);
#[cfg(windows)]
const JOB: &str = "guard.isolation_failed";
#[cfg(windows)]
const TUN: &str = "connection.admin_required";
#[cfg(target_os = "linux")]
const TUN: &str = "linux.tunnel";
#[cfg(target_os = "macos")]
const TUN: &str = "mac.tunnel";

pub fn core(name: &str) -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    #[cfg(target_os = "macos")]
    if let Some(bin) = exe.parent()
        && bin.ends_with("Contents/MacOS")
        && let Some(contents) = bin.parent()
    {
        return contents.join("Helpers").join(name);
    }
    let local = exe
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("runtime");
    let dir = if local.is_dir() || (!cfg!(debug_assertions) && !cfg!(test)) {
        local
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("runtime")
    };
    dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}
struct Config {
    sing: Value,
    xray: Option<Value>,
    ip_port: Option<u16>,
    pub speed_port: Option<u16>,
    api: u16,
    secret: String,
    port: u16,
}
pub(super) fn free_port() -> Result<u16> {
    TcpListener::bind(("127.0.0.1", 0))
        .and_then(|s| s.local_addr())
        .map(|a| a.port())
        .map_err(|_| FAIL)
}
fn protected(s: &Settings, probe: bool) -> bool {
    !probe && s.mode == Mode::Vpn && s.kill_switch
}
fn config(s: &Settings, probe: bool) -> Result<Config> {
    let route = s.profile.current().ok_or("profiles.add_first")?;
    let port = if probe || s.mode == Mode::Vpn {
        free_port()?
    } else {
        if !crate::desktop::valid_address(&s.desktop.address) {
            return Err("proxy.check_address");
        }
        s.desktop.address.port()
    };
    let listen = if probe {
        "127.0.0.1".to_string()
    } else {
        s.desktop.address.ip().to_string()
    };
    let api = free_port()?;
    let secret = uuid::Uuid::new_v4().simple().to_string();
    let mut xray = None;
    let mut out = route.outbound.clone();
    if route.xray() {
        let bridge = free_port()?;
        let key = uuid::Uuid::new_v4().simple().to_string();
        xray = Some(
            json!({"log":{"loglevel":if probe{"none"}else{"info"}},"inbounds":[{"listen":"127.0.0.1","port":bridge,
            "protocol":"socks","settings":{"auth":"password","accounts":[{"user":"feint","pass":key}],"udp":true,"ip":"127.0.0.1"}}],
            "outbounds":[out]}),
        );
        out = json!({"type":"socks","tag":"vpn","server":"127.0.0.1","server_port":bridge,
            "username":"feint","password":key,"version":"5"});
    }
    let mut inbounds = vec![];
    if s.mode == Mode::Proxy || probe {
        inbounds.push(json!({"type":"mixed","tag":"local","listen":listen,"listen_port":port}));
    }
    let mut rules = vec![];
    // Only the IP check uses this fixed destination. An unavailable tunnel
    // must not send the lookup over the default route, even with split rules.
    let ip_port = if probe {
        None
    } else {
        let local = if s.mode == Mode::Vpn {
            port
        } else {
            free_port()?
        };
        inbounds.push(json!({"type":"direct", "tag":"ip-check", "network":"tcp",
            "listen":"127.0.0.1", "listen_port":local,
            "override_address":super::ip::HOST,"override_port":443}));
        rules.push(json!({"inbound":["ip-check"],"action":"route","outbound":"vpn"}));
        Some(local)
    };
    let speed_port = if probe {
        None
    } else {
        let local = free_port()?;
        inbounds.push(json!({"type":"direct","tag":"speed-check","network":"tcp","listen":"127.0.0.1",
            "listen_port":local,"override_address":crate::network::speed::HOST,"override_port":443}));
        rules.push(json!({"inbound":["speed-check"],"action":"route","outbound":"vpn"}));
        Some(local)
    };
    if s.mode == Mode::Vpn && !probe {
        let interface = if cfg!(target_os = "macos") {
            ""
        } else {
            "Feint"
        };
        inbounds.push(json!({"type":"tun","tag":"tun","interface_name":interface,"address":[format!("{}/30",TUN_IP),"fdfe:dcba:9876::1/126"],
          "auto_route":true,"strict_route":true,"mtu":1400,"stack":"mixed"}));
        if xray.is_some() {
            rules.push(json!({"process_path":[core("xray")],"action":"route","outbound":"direct"}));
        }
    }
    rules.push(json!({"action":"sniff","timeout":"300ms"}));
    rules.push(json!({"protocol":"dns","action":"hijack-dns"}));
    let mut sets = Vec::new();
    let mut endpoints = vec![];
    if !probe && !protected(s, probe) {
        if s.browser_tail || !s.tail_key.is_empty() {
            endpoints.push(json!({"type":"tailscale","tag":"tail","state_directory":home()?.join(format!("tailnet-{}",s.tail_id)),
                "auth_key":s.tail_key,"hostname":"feint-desktop","accept_routes":false,"system_interface":false}));
            rules.push(json!({"ip_cidr":["100.64.0.0/10","fd7a:115c:a1e0::/48"],"action":"route","outbound":"tail"}));
        }
        if s.bypass_lan {
            rules.push(json!({"ip_is_private":true,"action":"route","outbound":"direct"}));
        }
        let target = if s.rules.only { "vpn" } else { "direct" };
        for (index, set) in s.rules.sets.iter().enumerate() {
            let tag = format!("import-{index}");
            sets.push(json!({"type":"local","tag":tag,"format":"binary","path":set.path()?}));
        }
        if !s.rules.domains.is_empty() {
            rules.push(json!({"domain_suffix":s.rules.domains,"action":"route","outbound":target}));
        }
        if !s.rules.apps.is_empty() && s.mode == Mode::Vpn {
            rules.push(json!({"process_name":s.rules.apps,"action":"route","outbound":target}));
        }
        if !sets.is_empty() {
            let tags: Vec<_> = sets.iter().map(|set| &set["tag"]).collect();
            // Match GeoSite names before DNS. SOCKS/HTTP clients can pass a domain
            // with no destination IP, so retry address rules after secure resolution.
            let imported = json!({"rule_set":tags,"action":"route","outbound":target});
            if s.mode == Mode::Proxy {
                rules.push(imported.clone());
                rules.push(json!({"inbound":["local"],"action":"resolve","server":"secure"}));
            }
            rules.push(imported);
        }
    }
    let end = if !probe && !protected(s, probe) && s.rules.only {
        "direct"
    } else {
        "vpn"
    };
    let sing = json!({
        "log":{"disabled":probe,"level":"info","timestamp":false},
        "inbounds":inbounds,"endpoints":endpoints,"outbounds":[out,{"type":"direct","tag":"direct"}],
        "dns":{"servers":[{"type":"local","tag":"system"},{"type":"https","tag":"secure","server":"1.1.1.1","detour":"vpn"}],
            "final":"secure","reverse_mapping":true},
        "route":{"rule_set":sets,"auto_detect_interface":true,"default_domain_resolver":"system","rules":rules,"final":end},
        "experimental":{"clash_api":{"external_controller":format!("127.0.0.1:{api}"),"secret":secret}}
    });
    Ok(Config {
        sing,
        ip_port,
        speed_port,
        xray,
        api,
        secret,
        port,
    })
}

// A job belongs to exactly one session. Closing the last handle also covers an
// unexpected GUI exit. No global process lookup or system-wide kill command.
#[cfg(windows)]
pub(super) struct Job(HANDLE);
#[cfg(unix)]
pub(super) struct Job;

pub(super) struct ManagedChild(Child);
impl ManagedChild {
    pub(super) fn alive(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }
}
impl Drop for ManagedChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(windows)]
impl Job {
    pub(super) fn new() -> Result<Self> {
        // The handle is owned until Drop. The kernel copies the limit struct.
        unsafe {
            let handle = CreateJobObjectW(null(), null());
            if handle.is_null() {
                return Err(JOB);
            }
            let job = Self(handle);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&limits) as u32,
            ) == 0
            {
                return Err(JOB);
            }
            Ok(job)
        }
    }
    pub(super) fn own(&self, mut child: Child) -> Result<Child> {
        // SAFETY: job and child handles are owned and live for this call.
        if unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle()) } == 0 {
            let _ = child.kill();
            let _ = child.wait();
            return Err(JOB);
        }
        Ok(child)
    }
}

impl Job {
    #[cfg(unix)]
    fn new() -> Result<Self> {
        Ok(Self)
    }

    pub(super) fn spawn_logged(
        &self,
        mut command: Command,
        name: &'static str,
    ) -> Result<ManagedChild> {
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::process::CommandExt;
            let parent = std::process::id();
            // SAFETY: only async-signal-safe syscalls between fork and exec.
            unsafe {
                command.pre_exec(move || {
                    if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    if libc::getppid() as u32 != parent {
                        return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
                    }
                    Ok(())
                });
            }
        }
        let child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| FAIL)?;
        #[cfg(windows)]
        let child = self.own(child)?;
        let mut child = ManagedChild(child);
        super::output::attach(&mut child.0, name);
        Ok(child)
    }
    pub(super) fn launch(
        &self,
        name: &'static str,
        args: &[&str],
        data: &Value,
    ) -> Result<ManagedChild> {
        let mut command = Command::new(core(name));
        command.args(args).stdin(Stdio::piped());
        let mut child = self.spawn_logged(command, name)?;
        child
            .0
            .stdin
            .take()
            .ok_or(FAIL)?
            .write_all(data.to_string().as_bytes())
            .map_err(|_| FAIL)?;
        Ok(child)
    }
}
#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub struct Session {
    #[cfg(unix)]
    pub managed_proxy: bool,
    pub ip_port: Option<u16>,
    pub speed_port: Option<u16>,
    #[cfg(test)]
    pub port: u16,
    #[cfg(windows)]
    job: Option<Job>,
    #[cfg(target_os = "linux")]
    tunnel: Option<super::linux::Tunnel>,
    #[cfg(target_os = "macos")]
    tunnel: Option<super::mac::Tunnel>,
    children: Vec<ManagedChild>,
    #[cfg(windows)]
    guard: Option<super::guard::Guard>,
    url: String,
    token: String,
    http: Client,
    pub since: Instant,
}
impl Session {
    pub fn start(settings: &Settings, probe: bool) -> Result<Self> {
        if !probe
            && settings.mode == Mode::Proxy
            && settings.rules.only
            && settings.rules.domains.is_empty()
            && settings.rules.sets.is_empty()
        {
            return Err("routing.vpn_required");
        }
        if !probe {
            crate::network::tail::clear();
        }
        let mut cfg = config(settings, probe)?;
        let protect = protected(settings, probe);
        let mut peer = None;
        if cfg.xray.is_some() || protect {
            // Pin the same IP in the engine and firewall before the tunnel takes over DNS.
            let r = settings.profile.current().ok_or(FAIL)?;
            let addr = (r.host.as_str(), r.port)
                .to_socket_addrs()
                .ok()
                .and_then(|mut a| a.next())
                .ok_or("server.resolve_failed")?;
            if let Some(x) = cfg.xray.as_mut() {
                x["outbounds"][0]["settings"]["address"] = json!(addr.ip().to_string());
            } else {
                cfg.sing["outbounds"][0]["server"] = json!(addr.ip().to_string());
            }
            if protect {
                peer = Some(addr);
            }
        }
        #[cfg(target_os = "macos")]
        let bridge = if !probe && settings.mode == Mode::Vpn {
            Some(super::mac_bridge::Bridge::prepare(
                &mut cfg.sing,
                settings,
                peer,
            )?)
        } else {
            None
        };
        let job = Job::new()?;
        let mut children = vec![];
        if let Some(x) = cfg.xray {
            children.push(job.launch("xray", &["run", "-config", "stdin:"], &x)?)
        }
        #[cfg(target_os = "linux")]
        let tunnel = if !probe && settings.mode == Mode::Vpn {
            Some(super::linux::Tunnel::launch(&cfg.sing)?)
        } else {
            None
        };
        if !cfg!(target_os = "linux") || probe || settings.mode != Mode::Vpn {
            children.push(job.launch("sing-box", &["run", "-c", "stdin"], &cfg.sing)?);
        }
        let session = Self {
            #[cfg(test)]
            port: cfg.port,
            #[cfg(windows)]
            guard: None,
            #[cfg(unix)]
            managed_proxy: !probe && settings.mode == Mode::Proxy && settings.desktop.system_proxy,
            ip_port: cfg.ip_port,
            speed_port: cfg.speed_port,
            #[cfg(windows)]
            job: Some(job),
            #[cfg(target_os = "linux")]
            tunnel,
            #[cfg(target_os = "macos")]
            tunnel: None,
            children,
            url: format!("http://127.0.0.1:{}", cfg.api),
            token: cfg.secret,
            http: Client::builder()
                .no_proxy()
                .timeout(Duration::from_millis(650))
                .build()
                .map_err(|_| FAIL)?,
            since: Instant::now(),
        };
        let mut session = session;
        let error = if probe || settings.mode == Mode::Proxy {
            FAIL
        } else {
            TUN
        };
        for _ in 0..60 {
            thread::sleep(Duration::from_millis(75));
            if !session.alive() {
                return Err(error);
            }
            if session.totals().is_some()
                && ((settings.mode == Mode::Vpn && !probe)
                    || TcpStream::connect((
                        if probe {
                            std::net::Ipv4Addr::LOCALHOST
                        } else {
                            *settings.desktop.address.ip()
                        },
                        cfg.port,
                    ))
                    .is_ok())
            {
                #[cfg(windows)]
                if let Some(addr) = peer {
                    session.guard = Some(super::guard::Guard::arm(addr)?);
                }
                #[cfg(target_os = "linux")]
                if let Some(addr) = peer {
                    session.tunnel.as_mut().ok_or(FAIL)?.arm(addr)?;
                }
                #[cfg(target_os = "macos")]
                if let Some(spec) = bridge {
                    session.tunnel = Some(super::mac::Tunnel::launch(spec)?);
                }
                return Ok(session);
            }
        }
        Err(error)
    }
    #[cfg(unix)]
    pub fn hold_after_failure(&mut self) -> bool {
        if self.tunnel.as_mut().is_some_and(|t| t.hold()) {
            self.children.clear();
            return true;
        }
        false
    }
    #[cfg(windows)]
    pub fn hold_after_failure(&mut self) -> bool {
        if self.guard.is_none() {
            return false;
        }
        // Stop any surviving companion without releasing the WFP session.
        drop(self.job.take());
        true
    }
    pub fn alive(&mut self) -> bool {
        #[cfg(unix)]
        if self.tunnel.as_mut().is_some_and(|t| !t.alive()) {
            return false;
        }
        #[cfg(windows)]
        if self
            .guard
            .as_ref()
            .is_some_and(|guard| !guard.tunnel_present())
        {
            return false;
        }
        self.children.iter_mut().all(ManagedChild::alive)
    }
    pub fn totals(&self) -> Option<(u64, u64)> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            download_total: u64,
            upload_total: u64,
        }
        let res = self
            .http
            .get(format!("{}/connections", self.url))
            .bearer_auth(&self.token)
            .send()
            .ok()?
            .error_for_status()
            .ok()?;
        let data: Data = serde_json::from_reader(res.take(4 * 1024 * 1024)).ok()?;
        Some((data.download_total, data.upload_total))
    }
    pub fn probe(route: Route, cancel: futures_util::future::AbortRegistration) -> Result<u64> {
        let mut s = Settings::default();
        s.profile.routes.push(route);
        let session = Self::start(&s, true)?;
        crate::profiles::load::run(async {
            futures_util::future::Abortable::new(
                async {
                    let client = reqwest::Client::builder()
                        .no_proxy()
                        .build()
                        .map_err(|_| FAIL)?;
                    let response = client
                        .get(format!("{}/proxies/vpn/delay", session.url))
                        .query(&[
                            ("url", "https://www.gstatic.com/generate_204"),
                            ("timeout", "6000"),
                        ])
                        .timeout(Duration::from_secs(8))
                        .bearer_auth(&session.token)
                        .send()
                        .await
                        .map_err(|_| FAIL)?;
                    response.json::<Value>().await.map_err(|_| FAIL)?["delay"]
                        .as_u64()
                        .ok_or(FAIL)
                },
                cancel,
            )
            .await
            .unwrap_or(Err(FAIL))
        })
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
