//! Only the system package installs these root-owned helpers. The elevated
//! network process receives no profile JSON, file paths or subscriptions.
use super::{mac_bridge::Bridge, mac_guard};
use crate::profiles::feed::Result;
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::fd::AsRawFd,
    os::unix::{
        fs::{DirBuilderExt, MetadataExt},
        net::{UnixListener, UnixStream},
    },
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
const SERVICE: &str = "/Library/PrivilegedHelperTools/cloud.feint.tunnel";
const CORE: &str = "/Library/PrivilegedHelperTools/cloud.feint.sing-box";
const ERROR: &str = "mac.tunnel";

fn trusted(path: &str) -> bool {
    Path::new(path).ancestors().all(|p| {
        std::fs::symlink_metadata(p)
            .is_ok_and(|m| !m.is_symlink() && m.uid() == 0 && m.mode() & 0o022 == 0)
    })
}
pub struct Tunnel {
    child: Child,
    socket: Option<UnixStream>,
    armed: bool,
    lost: bool,
}
impl Tunnel {
    pub fn launch(spec: Bridge) -> Result<Self> {
        if !trusted(SERVICE)
            || !trusted(CORE)
            || std::env::current_exe().ok().as_deref()
                != Some(Path::new("/Applications/Feint.app/Contents/MacOS/Feint"))
        {
            return Err("mac.install");
        }
        let id = uuid::Uuid::new_v4().simple().to_string();
        let dir = format!("/private/tmp/feint-{id}");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|_| ERROR)?;
        let result = Self::accept(&id, &dir, spec);
        let _ = std::fs::remove_file(format!("{dir}/control"));
        let _ = std::fs::remove_dir(dir);
        result
    }
    fn accept(id: &str, dir: &str, spec: Bridge) -> Result<Self> {
        let listener = UnixListener::bind(format!("{dir}/control")).map_err(|_| ERROR)?;
        listener.set_nonblocking(true).map_err(|_| ERROR)?;
        // Fixed executable and a freshly generated hexadecimal socket name only.
        let prompt = format!(
            r#"do shell script "{SERVICE} --tunnel-worker {id}" with administrator privileges"#
        );
        let child = Command::new("/usr/bin/osascript")
            .args(["-e", &prompt])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| ERROR)?;
        let mut tunnel = Self {
            child,
            socket: None,
            armed: false,
            lost: false,
        };
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(60) && tunnel.alive() {
            if let Ok((mut peer, _)) = listener.accept() {
                let (mut uid, mut gid) = (1, 1);
                // SAFETY: peer owns a connected Unix fd. Both output pointers are writable.
                if unsafe { libc::getpeereid(peer.as_raw_fd(), &mut uid, &mut gid) } != 0
                    || uid != 0
                {
                    continue;
                }
                let mut bytes = serde_json::to_vec(&spec).map_err(|_| ERROR)?;
                bytes.push(b'\n');
                peer.write_all(&bytes).map_err(|_| ERROR)?;
                let mut status = [0];
                peer.set_read_timeout(Some(Duration::from_secs(12)))
                    .map_err(|_| ERROR)?;
                peer.read_exact(&mut status).map_err(|_| ERROR)?;
                match status[0] {
                    b'G' => return Err(mac_guard::ERROR),
                    b'R' => (),
                    _ => return Err(ERROR),
                }
                peer.set_nonblocking(true).map_err(|_| ERROR)?;
                tunnel.armed = spec.peer.is_some();
                tunnel.socket = Some(peer);
                return Ok(tunnel);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(ERROR)
    }
    pub fn alive(&mut self) -> bool {
        if let Some(socket) = &mut self.socket {
            let mut status = [0];
            match socket.read(&mut status) {
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => (),
                Ok(1) if status[0] == b'B' => self.lost = true,
                _ => {
                    self.lost = true;
                    self.armed = false;
                }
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
fn interface() -> Result<Option<String>> {
    let output = Command::new("/sbin/ifconfig")
        .arg("-a")
        .env_clear()
        .output()
        .map_err(|_| ERROR)?;
    if !output.status.success() {
        return Err(ERROR);
    }
    let interfaces = String::from_utf8_lossy(&output.stdout);
    let mut name = "";
    for line in interfaces.lines() {
        if !line.starts_with(char::is_whitespace) {
            name = line.split(':').next().unwrap_or("");
        } else if line.trim().starts_with("inet 172.29.155.1 ") {
            return Ok(Some(name.to_string()));
        }
    }
    Ok(None)
}
impl Drop for Tunnel {
    fn drop(&mut self) {
        if let Some(socket) = self.socket.take() {
            let _ = socket.shutdown(std::net::Shutdown::Both);
            for _ in 0..30 {
                if !self.running() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn worker(id: &str) -> Result<()> {
    if id.len() != 32
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
        || !trusted(CORE)
        || interface()?.is_some()
    {
        return Err(ERROR);
    }
    let socket =
        UnixStream::connect(format!("/private/tmp/feint-{id}/control")).map_err(|_| ERROR)?;
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|_| ERROR)?;
    let mut pipe = BufReader::new(socket);
    let mut bytes = Vec::new();
    pipe.by_ref()
        .take(32768)
        .read_until(b'\n', &mut bytes)
        .map_err(|_| ERROR)?;
    let spec: Bridge = serde_json::from_slice(&bytes).map_err(|_| ERROR)?;
    let config = spec.config()?;
    if spec.peer.is_some() && mac_guard::available().is_err() {
        let _ = pipe.get_mut().write_all(b"G");
        return Err(mac_guard::ERROR);
    }
    pipe.get_mut()
        .set_read_timeout(Some(Duration::from_millis(250)))
        .map_err(|_| ERROR)?;
    let mut child = Command::new(CORE)
        .args(["run", "-c", "stdin"])
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|_| ERROR)?;
    let sent = child
        .stdin
        .take()
        .ok_or(ERROR)?
        .write_all(config.to_string().as_bytes());
    let mut guard = None;
    let result = sent
        .map_err(|_| ERROR)
        .and_then(|_| supervise(&mut child, &mut pipe, spec.peer, &mut guard));
    if matches!(result, Err(mac_guard::ERROR)) {
        let _ = pipe.get_mut().write_all(b"G");
    }
    if matches!(child.try_wait(), Ok(None)) {
        // SAFETY: the PID is held by this unreaped child.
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
fn supervise(
    child: &mut Child,
    pipe: &mut BufReader<UnixStream>,
    peer: Option<std::net::SocketAddr>,
    guard: &mut Option<mac_guard::Guard>,
) -> Result<()> {
    let start = Instant::now();
    let dev = loop {
        if child.try_wait().map_err(|_| ERROR)?.is_some()
            || start.elapsed() > Duration::from_secs(6)
        {
            return Err(ERROR);
        }
        if let Some(dev) = interface()?
            && dev.starts_with("utun")
        {
            break dev;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if let Some(addr) = peer {
        *guard = Some(mac_guard::Guard::arm(&dev, addr)?);
    }
    pipe.get_mut().write_all(b"R").map_err(|_| ERROR)?;
    let mut last = Instant::now();
    let mut failed = false;
    loop {
        match pipe.read(&mut [0u8; 1]) {
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            _ => return Ok(()),
        }
        if last.elapsed() < Duration::from_secs(1) {
            continue;
        }
        last = Instant::now();
        if let Some(active) = guard {
            active.check()?;
        }
        if !failed
            && (child.try_wait().map_err(|_| ERROR)?.is_some()
                || interface().ok().flatten() != Some(dev.clone()))
        {
            if guard.is_none() {
                return Err(ERROR);
            }
            failed = true;
            pipe.get_mut().write_all(b"B").map_err(|_| ERROR)?;
        }
    }
}
