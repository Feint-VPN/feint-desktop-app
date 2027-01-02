//! Keep blocking work and the lifetime of the running cores on one thread.
use super::Desk;
use crate::connection::zapret;
use crate::{
    connection::engine::Session,
    profiles::feed::Result,
    settings::{Mode, Settings},
};
use futures_channel::oneshot;
use std::sync::mpsc::{SyncSender, sync_channel};
pub enum Command {
    Start(Box<Settings>),
    Stop,
    Tick,
}
pub(crate) enum Reply {
    Started(Option<u16>, Option<u16>),
    Stopped,
    Blocked,
    Stats(u64, Option<(u64, u64)>, Option<String>),
}
pub(super) type Request = (Command, oneshot::Sender<Result<Reply>>);
enum Running {
    Tunnel(Box<Session>),
    Local(zapret::Session),
}
fn stop(session: &mut Option<Running>) -> Result<()> {
    // Keep ownership and the listener until the OS has acknowledged restore.
    if matches!(session, Some(Running::Tunnel(t)) if t.managed_proxy) {
        crate::desktop::proxy::recover().map_err(|_| "proxy.restore_failed")?;
    }
    *session = None;
    Ok(())
}
fn execute(c: Command, session: &mut Option<Running>) -> Result<Reply> {
    match c {
        Command::Start(s) => {
            if session.is_some() {
                return Err("connection.stop_first");
            }
            let (active, port, speed) = match s.mode {
                Mode::Zapret => (
                    Running::Local(zapret::Session::start(s.zapret)?),
                    None,
                    None,
                ),
                Mode::Vpn | Mode::Proxy => {
                    let tunnel = Session::start(&s, false)?;
                    if tunnel.managed_proxy {
                        crate::desktop::proxy::enable(s.desktop.address)?;
                    }
                    let (port, speed) = (tunnel.ip_port, tunnel.speed_port);
                    (Running::Tunnel(Box::new(tunnel)), port, speed)
                }
            };
            *session = Some(active);
            Ok(Reply::Started(port, speed))
        }
        Command::Stop => {
            stop(session)?;
            Ok(Reply::Stopped)
        }
        Command::Tick => {
            if let Some(active) = session {
                match active {
                    Running::Local(local) => {
                        if local.alive() {
                            return Ok(Reply::Stats(local.elapsed(), None, None));
                        }
                    }
                    Running::Tunnel(t) => {
                        if t.alive() {
                            return Ok(Reply::Stats(
                                t.since.elapsed().as_secs(),
                                t.totals(),
                                t.active_server(),
                            ));
                        }
                        if t.hold_after_failure() {
                            return Ok(Reply::Blocked);
                        }
                    }
                }
            }
            stop(session)?;
            Err("connection.lost")
        }
    }
}
pub(super) fn spawn() -> SyncSender<Request> {
    let (worker, rx) = sync_channel::<Request>(2);
    std::thread::spawn(move || {
        let mut session = None;
        let mut failure = None;
        loop {
            let msg = if session.is_some() {
                rx.recv_timeout(std::time::Duration::from_secs(2))
            } else {
                rx.recv()
                    .map_err(|_| std::sync::mpsc::RecvTimeoutError::Disconnected)
            };
            if let Some(Running::Tunnel(t)) = session.as_mut()
                && t.lost()
            {
                failure = Some(stop(&mut session).err().unwrap_or("connection.auto_off"));
            }
            match msg {
                Ok((cmd, tx)) => {
                    if matches!(cmd, Command::Tick)
                        && let Some(message) = failure.take()
                    {
                        let _ = tx.send(Err(message));
                        continue;
                    }
                    failure = None;
                    let _ = tx.send(execute(cmd, &mut session));
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    let _ = stop(&mut session);
                    break;
                }
            }
        }
    });

    worker
}
impl Desk {
    pub(crate) fn shutdown(&self) {
        let (tx, rx) = oneshot::channel();
        if self.worker.send((Command::Stop, tx)).is_ok() {
            let _ = crate::profiles::load::run(async { rx.await.map_err(|_| "closed")? });
        }
    }
    pub(crate) async fn request(&self, c: Command) -> Result<Reply> {
        let (tx, rx) = oneshot::channel();
        self.worker
            .try_send((c, tx))
            .map_err(|_| "service.unavailable")?;
        rx.await.map_err(|_| "service.stopped")?
    }
}

#[test]
#[ignore = "local sing-box with a dead loopback peer, no system proxy or TUN"]
fn outage_disconnects_without_ui_ticks() {
    use std::{
        net::{TcpListener, TcpStream},
        time::{Duration, Instant},
    };
    let addr = || {
        TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
    };
    let upstream = addr();
    let mut s = Settings {
        mode: Mode::Proxy,
        ..Default::default()
    };
    s.desktop.system_proxy = false;
    s.desktop.address = addr().to_string().parse().unwrap();
    let listener = s.desktop.address;
    s.profile = crate::profiles::feed::Profile::parse("hy2://fixture@127.0.0.1:444#Dead").unwrap();
    s.profile.routes[0].outbound = serde_json::json!({"type":"socks","tag":"vpn","server":"127.0.0.1","server_port":upstream.port(),"version":"5"});
    let worker = spawn();
    let request = |cmd| {
        let (tx, rx) = oneshot::channel();
        worker.send((cmd, tx)).unwrap();
        crate::profiles::load::run(async { rx.await.unwrap() })
    };
    assert!(matches!(
        request(Command::Start(Box::new(s))),
        Ok(Reply::Started(..))
    ));
    assert!(TcpStream::connect(listener).is_ok());
    let start = Instant::now();
    while TcpStream::connect(listener).is_ok() {
        assert!(start.elapsed() < Duration::from_secs(40));
        std::thread::sleep(Duration::from_millis(400));
    }
    assert!(matches!(request(Command::Tick), Err("connection.auto_off")));
    assert!(matches!(request(Command::Stop), Ok(Reply::Stopped)));
}
