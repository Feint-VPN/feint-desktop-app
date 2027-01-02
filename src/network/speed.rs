//! Bound the amount transferred and pin tests to the active VPN/Proxy.
use crate::{
    app::{App, Scene},
    settings::Mode,
    ui::prelude::*,
};
use futures_util::future::{AbortHandle, Abortable};
use reqwest::{Client, redirect::Policy};
use std::{
    cell::{Cell, RefCell},
    net::{Ipv4Addr, SocketAddr},
    rc::Rc,
    time::{Duration, Instant},
};
use zgx_desktop::WindowContext;
pub(crate) const HOST: &str = "speed.cloudflare.com";
const DOWN: usize = 8_000_000;
const UP: usize = 2_000_000;
#[derive(Clone, Default, PartialEq)]
struct Results {
    ms: Option<u64>,
    down: Option<f64>,
    up: Option<f64>,
}

pub(crate) struct Measurements {
    pub port: Cell<Option<u16>>,
    pub ping: Signal<Option<u64>>,
    result: Signal<Results>,
    running: Signal<bool>,
    cancel: RefCell<Option<AbortHandle>>,
}
impl Measurements {
    pub fn new(cx: &WindowContext) -> Self {
        Self {
            port: Cell::new(None),
            ping: cx.ui.signal(None),
            result: cx.ui.signal(Results::default()),
            running: cx.ui.signal(false),
            cancel: RefCell::default(),
        }
    }
    pub fn cancel(&self) {
        if let Some(task) = self.cancel.take() {
            task.abort();
        }
        self.running.set(false);
    }
    pub fn reset(&self) {
        self.cancel();
        self.ping.set(None);
        self.result.set(Results::default());
        self.port.set(None);
    }
}
pub(crate) fn delay(ms: u64) -> String {
    format!("{ms} {}", crate::i18n::t("units.ms"))
}
struct Target {
    http: Client,
    base: String,
}
impl Target {
    fn new(port: Option<u16>) -> Option<Self> {
        let mut builder = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .https_only(true)
            .timeout(Duration::from_secs(22));
        let base = if let Some(p) = port {
            builder = builder.resolve(HOST, SocketAddr::from((Ipv4Addr::LOCALHOST, p)));
            format!("https://{HOST}:{p}")
        } else {
            format!("https://{HOST}")
        };
        Some(Self {
            http: builder.build().ok()?,
            base,
        })
    }
    async fn download(&self, size: usize) -> Option<Duration> {
        let start = Instant::now();
        let mut r = self
            .http
            .get(format!("{}/__down?bytes={size}", self.base))
            .header("Host", HOST)
            .header("Cache-Control", "no-cache")
            .timeout(Duration::from_secs(if size == 0 { 6 } else { 22 }))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        if r.status() != reqwest::StatusCode::OK {
            return None;
        }
        let mut received = 0;
        while let Some(bytes) = r.chunk().await.ok()? {
            received += bytes.len();
            if received > size {
                return None;
            }
        }
        (received == size).then(|| start.elapsed())
    }
    async fn upload(&self) -> Option<Duration> {
        let data = vec![0u8; UP];
        let start = Instant::now();
        let reply = self
            .http
            .post(format!("{}/__up", self.base))
            .header("Host", HOST)
            .body(data)
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        reply.status().is_success().then(|| start.elapsed())
    }
}
fn mbps(bytes: usize, time: Duration) -> f64 {
    bytes as f64 * 8. / time.as_secs_f64().max(0.001) / 1e6
}
async fn measure(port: Option<u16>) -> Option<Results> {
    let target = Target::new(port)?;
    let ms = target.download(0).await?.as_millis() as u64;
    let down = mbps(DOWN, target.download(DOWN).await?);
    let up = target.upload().await.map(|time| mbps(UP, time));
    Some(Results {
        ms: Some(ms),
        down: Some(down),
        up,
    })
}

fn run(a: &App) {
    let d = &a.diagnostics;
    if d.running.get() {
        d.cancel();
        return;
    }
    if a.busy.get().is_some() || a.blocked.get() {
        return;
    }
    let port = d.port.get();
    if a.online.get() && a.settings.borrow().mode != Mode::Zapret && port.is_none() {
        return;
    }
    let (tx, rx) = futures_channel::oneshot::channel();
    let (task, registration) = AbortHandle::new_pair();
    d.cancel.replace(Some(task.clone()));
    d.result.set(Results::default());
    d.running.set(true);
    let epoch = a.epoch.get();
    let _ = std::thread::Builder::new()
        .name("speed-test".into())
        .spawn(move || {
            let r = crate::profiles::load::run(async {
                Ok(Abortable::new(measure(port), registration)
                    .await
                    .ok()
                    .flatten())
            });
            let _ = tx.send(r.ok().flatten());
        });
    let ui = a.clone();
    a.tasks.spawn(async move {
        let result = rx.await.ok().flatten();
        if task.is_aborted() {
            return;
        }
        let d = &ui.diagnostics;
        d.running.set(false);
        d.cancel.take();
        if epoch != ui.epoch.get() {
            return;
        }
        match result {
            Some(stats) => {
                if stats.up.is_none() {
                    ui.note.set("speed.upload_failed".into());
                }
                d.result.set(stats);
            }
            None => ui.note.set("speed.unavailable".into()),
        }
    });
}

// One outstanding probe. Never fall back to a direct test during a tunnel session.
pub fn watch(app: &App) {
    let weak = Rc::downgrade(app);
    app.tasks.spawn(async move {
        loop {
            zgx::timer::sleep(Duration::from_secs(1)).await;
            let Some(a) = weak.upgrade() else { return };
            let revision = a.revision.get();
            let epoch = a.epoch.get();
            if a.busy.get().is_some()
                || a.blocked.get()
                || a.diagnostics.running.get()
                || !matches!(a.scene.get(), Scene::Overview | Scene::Locations)
            {
                continue;
            }
            let port = a.diagnostics.port.get();
            let peer = {
                let s = a.settings.borrow();
                if !s.experimental.ping
                    || s.mode == Mode::Zapret
                    || (!a.online.get() && s.selection() != crate::settings::Selection::Manual)
                {
                    a.diagnostics.ping.set(None);
                    continue;
                }
                let Some(route) = s.profile.current() else {
                    continue;
                };
                (route.host.clone(), route.port)
            };
            let live = a.online.get();
            if live && port.is_none() {
                continue;
            }
            let (tx, rx) = futures_channel::oneshot::channel();
            let _ = std::thread::Builder::new()
                .name("selected-ping".into())
                .spawn(move || {
                    let time = crate::profiles::load::run(async {
                        let delay = if live {
                            if let Some(target) = Target::new(port) {
                                target.download(0).await
                            } else {
                                None
                            }
                        } else {
                            tokio::time::timeout(Duration::from_secs(4), async {
                                let mut addrs = tokio::net::lookup_host(peer).await.ok()?;
                                let address = addrs.next()?;
                                let start = Instant::now();
                                tokio::net::TcpStream::connect(address).await.ok()?;
                                Some(start.elapsed())
                            })
                            .await
                            .ok()
                            .flatten()
                        };
                        Ok(delay.map(|v| v.as_millis().max(1) as u64))
                    })
                    .ok()
                    .flatten();
                    let _ = tx.send(time);
                });
            let ms = rx.await.ok().flatten();
            if a.epoch.get() != epoch || a.revision.get() != revision || a.blocked.get() {
                continue;
            }
            a.diagnostics.ping.set(ms);
            for _ in 1..15 {
                zgx::timer::sleep(Duration::from_secs(1)).await;
                if a.epoch.get() != epoch || a.revision.get() != revision {
                    break;
                }
            }
        }
    });
}
pub fn view(a: &App) -> View {
    let mut list = column().grow().gap(9.).px(14.).pt(6.);
    for (i, (glyph, name)) in [
        ("pulse", "speed.latency"),
        ("down", "speed.download"),
        ("up", "speed.upload"),
    ]
    .into_iter()
    .enumerate()
    {
        let data = a.diagnostics.result.clone();
        list = list.child(
            tile()
                .p(16.)
                .gap(6.)
                .child(
                    row()
                        .items_center()
                        .gap(8.)
                        .child(icon(glyph, INK, 18.))
                        .child(title(name, 14.)),
                )
                .child(changing(
                    move || {
                        data.with(|s| {
                            if i == 0 {
                                return s.ms.map(delay).unwrap_or_else(|| "—".into());
                            }
                            (if i == 1 { s.down } else { s.up })
                                .map(|n| format!("{n:.1} {}", crate::i18n::t("units.mbps")))
                                .unwrap_or_else(|| "—".into())
                        })
                    },
                    25.,
                    INK,
                )),
        );
    }
    let busy = a.diagnostics.running.clone();
    let lock = a.clone();
    let go = a.clone();
    let connected = a.online.clone();
    let local = a.settings.borrow().mode == Mode::Zapret;
    list.child(space())
        .child(morph(
            move || connected.get() && !local,
            |tunnel, _| {
                caption(
                    if tunnel {
                        "speed.via_server"
                    } else {
                        "speed.direct"
                    },
                    13.,
                    DIM,
                )
                .text_wrap(true)
            },
        ))
        .child(
            hit()
                .h(46.)
                .rounded(23.)
                .bg(rgb(INK))
                .disabled_when(move || lock.busy.get().is_some() || lock.blocked.get())
                .child(morph(
                    move || busy.get(),
                    |running, _| {
                        let mut r = row().items_center().gap(8.);
                        if running {
                            r = r.child(crate::ui::progress::dots("speed.title", true));
                        }
                        r.child(
                            title(
                                if running {
                                    "common.cancel"
                                } else {
                                    "speed.start"
                                },
                                15.,
                            )
                            .text_color(rgb(0xffffff)),
                        )
                    },
                ))
                .on_click(move || run(&go)),
        )
}
#[test]
fn throughput_uses_decimal_megabits() {
    assert_eq!(mbps(1_000_000, Duration::from_secs(2)), 4.);
}

#[test]
fn latency_download_and_upload_on_loopback() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let worker = std::thread::spawn(move || {
        for (request, size) in [
            ("GET /__down?bytes=0 ", 0),
            ("GET /__down?bytes=8000000 ", DOWN),
            ("POST /__up ", 0),
        ] {
            let (mut client, _) = listener.accept().unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(8)))
                .unwrap();
            let mut headers = Vec::new();
            while !headers.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                client.read_exact(&mut byte).unwrap();
                headers.push(byte[0]);
                assert!(headers.len() < 4096);
            }
            assert!(headers.starts_with(request.as_bytes()));
            if request.starts_with("POST") {
                let mut bytes = vec![0; UP];
                client.read_exact(&mut bytes).unwrap();
            }
            write!(
                client,
                "HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            client.write_all(&vec![1; size]).unwrap();
        }
    });
    crate::profiles::load::run(async {
        let transport = Target {
            http: Client::builder().no_proxy().build().unwrap(),
            base: format!("http://{addr}"),
        };
        transport.download(0).await.unwrap();
        transport.download(DOWN).await.unwrap();
        transport.upload().await.unwrap();
        Ok(())
    })
    .unwrap();
    worker.join().unwrap();
}
