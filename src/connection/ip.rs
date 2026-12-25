//! Public IP is fetched on demand. No saved address or background polling.
use crate::{
    app::{App, Scene},
    settings::Mode,
    ui::prelude::*,
};
use futures_util::future::{AbortHandle, Abortable};
use std::{
    cell::{Cell, RefCell},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    time::Duration,
};

pub(super) const HOST: &str = "api64.ipify.org";
#[derive(Clone, Copy, PartialEq)]
enum State {
    Hidden,
    Pending,
    Visible(IpAddr),
    Failed,
}

pub struct Spoiler {
    state: Signal<State>,
    request: RefCell<Option<AbortHandle>>,
    pub port: Cell<Option<u16>>,
}
impl Spoiler {
    pub fn new(cx: &zgx_desktop::WindowContext) -> Self {
        Self {
            state: cx.ui.signal(State::Hidden),
            request: RefCell::new(None),
            port: Cell::new(None),
        }
    }
    pub fn hide(&self) {
        if let Some(task) = self.request.take() {
            task.abort();
        }
        self.state.set(State::Hidden);
    }
}
fn parse(bytes: &[u8]) -> Option<IpAddr> {
    if bytes.len() > 64 {
        return None;
    }
    std::str::from_utf8(bytes).ok()?.trim().parse().ok()
}
async fn lookup(port: Option<u16>) -> Option<IpAddr> {
    let mut client = reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8));
    let url = if let Some(port) = port {
        // Keep TLS and SNI bound to the real host, but dial only sing-box.
        client = client.resolve(HOST, SocketAddr::from((Ipv4Addr::LOCALHOST, port)));
        format!("https://{HOST}:{port}/")
    } else {
        format!("https://{HOST}/")
    };
    let mut res = client
        .build()
        .ok()?
        .get(url)
        .header(reqwest::header::HOST, HOST)
        .send()
        .await
        .ok()?;
    if res.status() != reqwest::StatusCode::OK {
        return None;
    }
    let mut buf = Vec::new();
    while let Some(chunk) = res.chunk().await.ok()? {
        if buf.len() + chunk.len() > 64 {
            return None;
        }
        buf.extend_from_slice(&chunk);
    }
    parse(&buf)
}
fn toggle(a: &App) {
    if matches!(a.ip.state.get(), State::Visible(_) | State::Pending) {
        a.ip.hide();
        return;
    }
    if a.blocked.get()
        || a.busy.get().is_some()
        || a.scene.get() != Scene::Overview
        || a.sheet.get().is_some()
    {
        return;
    }
    let port = if a.online.get() && a.settings.borrow().mode != Mode::Zapret {
        let Some(port) = a.ip.port.get() else {
            a.ip.state.set(State::Failed);
            return;
        };
        Some(port)
    } else {
        None
    };
    a.ip.hide();
    let (handle, reg) = AbortHandle::new_pair();
    let (tx, rx) = futures_channel::oneshot::channel();
    if std::thread::Builder::new()
        .name("public-ip".into())
        .spawn(move || {
            let ip = crate::profiles::load::run(async {
                Ok(Abortable::new(lookup(port), reg).await.ok().flatten())
            });
            let _ = tx.send(ip.ok().flatten());
        })
        .is_err()
    {
        a.ip.state.set(State::Failed);
        return;
    }
    a.ip.request.replace(Some(handle.clone()));
    a.ip.state.set(State::Pending);
    let owner = std::rc::Rc::downgrade(a);
    a.tasks.spawn(async move {
        let ip = rx.await.ok().flatten();
        if handle.is_aborted() {
            return;
        }
        if let Some(desk) = owner.upgrade() {
            desk.ip.state.set(ip.map_or(State::Failed, State::Visible));
        }
        zgx::timer::sleep(Duration::from_secs(15)).await;
        if !handle.is_aborted()
            && let Some(desk) = owner.upgrade()
        {
            desk.ip.hide();
        }
    });
}

pub(super) fn control(a: &App, cx: &mut Context) -> View {
    let watch = a.clone();
    cx.retain(cx.runtime().effect(move || {
        // Invalidate pending results on any change of connection or page.
        let _ = (
            watch.scene.get(),
            watch.sheet.get(),
            watch.online.get(),
            watch.busy.get(),
            watch.blocked.get(),
            watch.revision.get(),
        );
        watch.ip.hide();
    }));
    let state = a.ip.state.clone();
    let desk = a.clone();
    let busy = a.busy.clone();
    let blocked = a.blocked.clone();
    // Drop the revealed label immediately on concealment. Only the incoming
    // view animates, so even the first frame after restore is private.
    let content = switch(
        move || state.get(),
        move |state, cx| {
            let k = spring(cx, 0., 20., || 1.);
            let line = row().items_center().gap(6.).pointer_events(false);
            let label = match state {
                State::Hidden => line
                    .child(icon("eye-off", DIM, 16.))
                    .child(title("IP", 13.))
                    .child(caption("•••  •••  •••  •••", 13., DIM)),
                State::Pending => line
                    .child(crate::ui::progress::dots("Определяем IP", false).w(26.))
                    .child(icon("close", DIM, 14.)),
                State::Failed => line.child(icon("sync", DIM, 15.)).child(caption(
                    "Повторить запрос IP",
                    13.,
                    DIM,
                )),
                State::Visible(ip) => {
                    let text = ip.to_string();
                    if text.len() > 26 {
                        let split = text[..23].rfind(':').unwrap_or(19) + 1;
                        line.child(icon("eye", DIM, 16.)).child(
                            column()
                                .items_center()
                                .child(caption(&text[..split], 12., INK).line_height(14.))
                                .child(caption(&text[split..], 12., INK).line_height(14.)),
                        )
                    } else {
                        line.child(icon("eye", DIM, 16.)).child(title(text, 13.))
                    }
                }
            };
            label.reactive_style(move || {
                Styles::new()
                    .opacity(k.get())
                    .filter_blur(3. * (1. - k.get()))
            })
        },
    );
    menu_control(cx, base_button())
        .h(34.)
        .px(10.)
        .rounded(17.)
        .label(crate::i18n::t("Показать или скрыть внешний IP"))
        .child(content)
        .disabled_when(move || busy.get().is_some() || blocked.get())
        .on_click(move || toggle(&desk))
}
#[test]
fn accepts_only_a_single_address() {
    assert_eq!(parse(b"192.0.2.1\n"), "192.0.2.1".parse().ok());
    assert_eq!(parse(b"2001:db8::1"), "2001:db8::1".parse().ok());
    for input in [
        "",
        "not an address",
        "192.0.2.1:7777",
        "1.2.3.4\n::1",
        &"a".repeat(65),
    ] {
        assert!(parse(input.as_bytes()).is_none());
    }
}

#[test]
fn tunnel_lookup_only_dials_the_local_listener() {
    use std::{io::Read, net::TcpListener};
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let check = std::thread::spawn(move || {
        crate::profiles::load::run(async { Ok(lookup(Some(port)).await) }).unwrap()
    });
    let start = std::time::Instant::now();
    loop {
        if let Ok((mut stream, _)) = listener.accept() {
            // macOS can inherit O_NONBLOCK from the listener. Only accept
            // should poll. Wait for the TLS header with the timeout below.
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut hello = [0; 5];
            stream.read_exact(&mut hello).unwrap();
            assert_eq!(hello[0], 22);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(check.join().unwrap().is_none());
}
