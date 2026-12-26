//! Keep the public SOCKS address stable when switching TCP and UDP independently.
use super::{Draft, Options};
use crate::connection::{
    engine::{self, Job, ManagedChild},
    zapret_relay,
};
use crate::{
    app::App,
    profiles::feed::Result,
    ui::{prelude::*, sheet::intro},
};
use std::{
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
const MISSING: &str = "zapret.tpws_missing";
const FAILED: &str = "zapret.tpws_failed";
fn executable() -> Option<&'static Path> {
    [
        "/opt/zapret/binaries/my/tpws",
        "/usr/local/bin/tpws",
        "/usr/bin/tpws",
        "/opt/homebrew/bin/tpws",
    ]
    .into_iter()
    .map(Path::new)
    .find(|p| p.is_file())
}
pub fn available() -> bool {
    executable().is_some()
}
const PORT: u16 = 32188;
const RELAY: &str = "zapret.relay_failed";
impl Options {
    pub fn needs_tpws(self) -> bool {
        self.http || self.https
    }
    fn tcp(self, exe: &Path, port: u16) -> Command {
        let mut cmd = Command::new(exe);
        cmd.args(["--socks", "--bind-addr=127.0.0.1"])
            .arg(format!("--port={port}"))
            .stdin(Stdio::null());
        if self.http {
            cmd.args(["--filter-tcp=80", "--methodeol"]);
        }
        if self.http && self.https {
            cmd.arg("--new");
        }
        if self.https {
            cmd.args(["--filter-tcp=443", "--split-pos=1,midsld"]);
        }
        cmd
    }
}
pub struct Session {
    relay: Option<ManagedChild>,
    tcp: Option<ManagedChild>,
    since: Instant,
}
impl Session {
    pub fn start(options: Options) -> Result<Self> {
        options.validate()?;
        let failure = if options.datagrams { RELAY } else { FAILED };
        // Reserve the public port while picking the loopback backend.
        let public = std::net::TcpListener::bind(("127.0.0.1", PORT)).map_err(|_| failure)?;
        let tcp_port = if options.needs_tpws() {
            Some(if options.datagrams {
                engine::free_port()?
            } else {
                PORT
            })
        } else {
            None
        };
        drop(public);
        let mut session = Self {
            relay: None,
            tcp: None,
            since: Instant::now(),
        };
        if let Some(port) = tcp_port {
            let cmd = options.tcp(executable().ok_or(MISSING)?, port);
            session.tcp = Some(Job.spawn_logged(cmd, "Zapret").map_err(|_| FAILED)?);
            session.ready(port, FAILED)?;
        }
        if options.datagrams {
            let config = zapret_relay::config(PORT, tcp_port);
            session.relay = Some(
                Job.launch("sing-box", &["run", "-c", "stdin"], &config)
                    .map_err(|_| RELAY)?,
            );
            session.ready(PORT, RELAY)?;
        }
        Ok(session)
    }
    fn ready(&mut self, port: u16, error: &'static str) -> Result<()> {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(70));
            if !self.alive() {
                break;
            }
            if std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(100)).is_ok() {
                return Ok(());
            }
        }
        Err(error)
    }
    pub fn elapsed(&self) -> u64 {
        self.since.elapsed().as_secs()
    }
    pub fn alive(&mut self) -> bool {
        self.tcp.as_mut().is_none_or(ManagedChild::alive)
            && self.relay.as_mut().is_none_or(ManagedChild::alive)
    }
}
pub fn details(d: &App, cx: &mut Context) -> (View, View) {
    let draft = Draft::new(cx, d.settings.borrow().zapret);
    let body = column()
        .w_full()
        .px(18.)
        .gap(10.)
        .child(intro(
            "sliders",
            "Zapret",
            if available() || !draft.read().needs_tpws() {
                "zapret.tpws_hint"
            } else {
                MISSING
            },
        ))
        .child(draft.view());
    let ui = d.clone();
    (
        body,
        action("common.save", "tick", true)
            .h(46.)
            .w_full()
            .on_click(move || {
                let options = draft.read();
                if let Err(e) = options.validate() {
                    ui.note.set(e.into());
                    return;
                }
                ui.save(|s| s.zapret = options);
            }),
    )
}
#[test]
fn udp_never_reaches_tpws() {
    for flags in 0..8 {
        let options = Options {
            http: flags & 1 != 0,
            https: flags & 2 != 0,
            datagrams: flags & 4 != 0,
        };
        assert_eq!(options.validate().is_ok(), flags != 0);
        assert_eq!(options.needs_tpws(), flags & 3 != 0);
        if options.needs_tpws() {
            let cmd = options.tcp(Path::new("tpws"), 31415);
            let args: Vec<_> = cmd.get_args().map(|s| s.to_str().unwrap()).collect();
            assert!(args.contains(&"--bind-addr=127.0.0.1") && args.contains(&"--port=31415"));
            assert!(!args.iter().any(|arg| arg.contains("udp")));
            assert_eq!(args.contains(&"--filter-tcp=80"), options.http);
            assert_eq!(args.contains(&"--filter-tcp=443"), options.https);
        }
    }
}
