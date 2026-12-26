//! Packaged Linux VPN runs under the login UID in a transient systemd unit.
//! Only the tunnel worker and its children get CAP_NET_ADMIN. The control
//! pipe owns the session; no server credentials are passed in argv or files.
use crate::profiles::feed::Result;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::SocketAddr,
    os::fd::AsFd,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
const EXE: &str = "/opt/feint/Feint";
const SERVICE: &str = "linux.tunnel";
const GUARD: &str = "linux.guard";
const LIMIT: u64 = 4 * 1024 * 1024;
const SING: &str = "/opt/feint/runtime/sing-box";

pub struct Tunnel {
    child: Child,
    status: Receiver<String>,
    armed: bool,
    lost: bool,
}

fn trusted(path: &str) -> bool {
    use std::{os::unix::fs::MetadataExt, path::Path};
    Path::new(path).ancestors().all(|p| {
        std::fs::symlink_metadata(p)
            .is_ok_and(|m| !m.is_symlink() && m.uid() == 0 && m.mode() & 0o022 == 0)
    })
}
impl Tunnel {
    pub fn launch(config: &serde_json::Value) -> Result<Self> {
        if !trusted(EXE)
            || !trusted(SING)
            || std::env::current_exe().ok().as_deref() != Some(std::path::Path::new(EXE))
        {
            return Err("linux.install");
        }
        let bytes = serde_json::to_vec(config).map_err(|_| SERVICE)?;
        if bytes.len() as u64 >= LIMIT {
            return Err(SERVICE);
        }
        // SAFETY: these libc functions take no arguments and cannot fail.
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        if uid == 0 {
            return Err(SERVICE);
        }
        let mut child = Command::new("/usr/bin/systemd-run")
            .args([
                "--system",
                "--quiet",
                "--pipe",
                "--wait",
                "--collect",
                &format!("--uid={uid}"),
                &format!("--gid={gid}"),
                "--property=AmbientCapabilities=CAP_NET_ADMIN",
                "--property=CapabilityBoundingSet=CAP_NET_ADMIN",
                "--property=NoNewPrivileges=yes",
                "--property=KillMode=control-group",
                "--property=TimeoutStopSec=5s",
                EXE,
                "--tunnel-worker",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| SERVICE)?;
        let stdout = child.stdout.take().ok_or(SERVICE)?;
        super::output::attach(&mut child, "sing-box");
        let (tx, status) = mpsc::sync_channel(4);
        let mut runner = Self {
            child,
            status,
            armed: false,
            lost: false,
        };
        std::thread::Builder::new()
            .name("tun-status".into())
            .spawn(move || {
                for line in BufReader::new(stdout)
                    .lines()
                    .map_while(std::result::Result::ok)
                {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| SERVICE)?;
        if runner
            .status
            .recv_timeout(Duration::from_secs(60))
            .as_deref()
            != Ok("ready")
        {
            return Err(SERVICE);
        }
        runner.send(&bytes)?;
        if runner
            .status
            .recv_timeout(Duration::from_secs(8))
            .as_deref()
            != Ok("up")
        {
            return Err(SERVICE);
        }
        Ok(runner)
    }
    fn send(&mut self, bytes: &[u8]) -> Result<()> {
        let pipe = self.child.stdin.as_mut().ok_or(SERVICE)?;
        pipe.write_all(bytes)
            .and_then(|_| pipe.write_all(b"\n"))
            .map_err(|_| SERVICE)
    }
    pub fn arm(&mut self, peer: SocketAddr) -> Result<()> {
        self.send(peer.to_string().as_bytes())?;
        if self.status.recv_timeout(Duration::from_secs(5)).as_deref() != Ok("armed") {
            return Err(GUARD);
        }
        self.armed = true;
        Ok(())
    }
    pub fn alive(&mut self) -> bool {
        match self.status.try_recv() {
            Ok(msg) if msg == "blocked" => self.lost = true,
            Err(mpsc::TryRecvError::Empty) => (),
            _ => {
                self.armed = false;
                self.lost = true;
            }
        }
        !self.lost && self.running()
    }
    fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
    pub fn hold(&mut self) -> bool {
        self.lost = true;
        self.armed && self.running()
    }
}
impl Drop for Tunnel {
    fn drop(&mut self) {
        self.child.stdin.take();
        let start = Instant::now();
        while self.running() && start.elapsed() < Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(40));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn nft(script: &str) -> Result<()> {
    let mut child = Command::new("/usr/sbin/nft")
        .args(["-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| GUARD)?;
    let sent = child
        .stdin
        .take()
        .ok_or(GUARD)?
        .write_all(script.as_bytes());
    if !child.wait().is_ok_and(|s| s.success()) || sent.is_err() {
        return Err(GUARD);
    }
    Ok(())
}
use super::filter_rules::linux::policy;
struct Filter(String);
impl Filter {
    fn new(peer: SocketAddr) -> Result<Self> {
        let name = format!("feint_{}", uuid::Uuid::new_v4().simple());
        nft(&policy(&name, peer))?;
        Ok(Self(name))
    }
    fn renew(&self) -> Result<()> {
        // One atomic transaction; a dead supervisor cannot strand a permanent block.
        nft(&format!(
            "flush set inet {0} guard\nadd element inet {0} guard {{ ipv4, ipv6 }}\n",
            self.0
        ))
    }
}
impl Drop for Filter {
    fn drop(&mut self) {
        let _ = nft(&format!("delete table inet {}\n", self.0));
    }
}

fn monitor(
    child: &mut Child,
    mut pipe: BufReader<std::io::Stdin>,
    guard: &mut Option<Filter>,
) -> Result<()> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut peer = String::new();
        if pipe.by_ref().take(128).read_line(&mut peer).is_ok()
            && peer.ends_with('\n')
            && let Ok(addr) = peer.trim().parse::<SocketAddr>()
        {
            let _ = tx.send(addr);
            let _ = pipe.read(&mut [0u8; 1]);
        }
    });
    let mut last = Instant::now();
    let mut failed = false;
    let mut up = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(peer) => {
                if !interface() {
                    return Err(GUARD);
                }
                *guard = Some(Filter::new(peer)?);
                last = Instant::now();
                println!("armed");
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            _ => (),
        }
        let present = interface();
        if present && !up {
            up = true;
            println!("up");
        }
        if !failed && (child.try_wait().map_err(|_| SERVICE)?.is_some() || (up && !present)) {
            if guard.is_none() {
                return Err(SERVICE);
            }
            failed = true;
            println!("blocked");
        }
        if let Some(active) = guard
            && last.elapsed() >= Duration::from_secs(15)
        {
            active.renew()?;
            last = Instant::now();
        }
    }
}
fn interface() -> bool {
    std::path::Path::new("/sys/class/net/Feint/tun_flags").is_file()
}
pub fn worker() -> Result<()> {
    if std::env::var_os("INVOCATION_ID").is_none() || !trusted(SING) || interface() {
        return Err(SERVICE);
    }
    let mut input = BufReader::new(std::io::stdin());
    println!("ready");
    let mut data = Vec::new();
    input
        .by_ref()
        .take(LIMIT)
        .read_until(b'\n', &mut data)
        .map_err(|_| SERVICE)?;
    if data.last() != Some(&b'\n') {
        return Err(SERVICE);
    }
    let mut child = Command::new(SING)
        .args(["run", "-c", "stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::from(
            std::io::stderr()
                .as_fd()
                .try_clone_to_owned()
                .map_err(|_| SERVICE)?,
        ))
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|_| SERVICE)?;
    let mut guard = None;
    let result = child
        .stdin
        .take()
        .ok_or(SERVICE)?
        .write_all(&data)
        .map_err(|_| SERVICE);
    let result = result.and_then(|_| monitor(&mut child, input, &mut guard));
    if matches!(child.try_wait(), Ok(None)) {
        // SAFETY: this is our own live, unreaped child.
        unsafe {
            libc::kill(child.id() as i32, libc::SIGTERM);
        }
        for _ in 0..30 {
            if !matches!(child.try_wait(), Ok(None)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    drop(guard);
    result
}
