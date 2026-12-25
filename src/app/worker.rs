//! Keep blocking work and the lifetime of the running cores on one thread.
use super::Desk;
#[cfg(windows)]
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
    Stats(u64, Option<(u64, u64)>),
}
pub(super) type Request = (Command, oneshot::Sender<Result<Reply>>);
enum Running {
    Tunnel(Box<Session>),
    #[cfg(windows)]
    Local(zapret::Session),
}
fn execute(c: Command, session: &mut Option<Running>) -> Result<Reply> {
    match c {
        Command::Start(s) => {
            if session.is_some() {
                return Err("Сначала отключите текущий режим.");
            }
            let (active, port, speed) = match s.mode {
                #[cfg(unix)]
                Mode::Zapret => return Err("Настройки требуют Windows."),
                #[cfg(windows)]
                Mode::Zapret => (
                    Running::Local(zapret::Session::start(s.zapret)?),
                    None,
                    None,
                ),
                Mode::Vpn | Mode::Proxy => {
                    let tunnel = Session::start(&s, false)?;
                    let (port, speed) = (tunnel.ip_port, tunnel.speed_port);
                    (Running::Tunnel(Box::new(tunnel)), port, speed)
                }
            };
            *session = Some(active);
            Ok(Reply::Started(port, speed))
        }
        Command::Stop => {
            *session = None;
            Ok(Reply::Stopped)
        }
        Command::Tick => {
            if let Some(active) = session {
                match active {
                    #[cfg(windows)]
                    Running::Local(local) => {
                        if local.alive() {
                            return Ok(Reply::Stats(local.elapsed(), None));
                        }
                    }
                    Running::Tunnel(t) => {
                        if t.alive() {
                            return Ok(Reply::Stats(t.since.elapsed().as_secs(), t.totals()));
                        }
                        if t.hold_after_failure() {
                            return Ok(Reply::Blocked);
                        }
                    }
                }
            }
            *session = None;
            Err("Связь прервалась. Проверьте профиль и подключитесь снова.")
        }
    }
}
pub(super) fn spawn() -> SyncSender<Request> {
    let (worker, rx) = sync_channel::<Request>(2);
    std::thread::spawn(move || {
        let mut session = None;
        for (cmd, tx) in rx {
            let _ = tx.send(execute(cmd, &mut session));
        }
    });

    worker
}
impl Desk {
    #[cfg(unix)]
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
            .map_err(|_| "Сетевой модуль недоступен.")?;
        rx.await.map_err(|_| "Сетевой модуль остановлен.")?
    }
}
