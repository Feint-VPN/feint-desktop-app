//! Desktop preferences, native lifecycle and connection actions.
#[cfg(windows)]
pub mod instance;
mod language;
#[cfg(windows)]
pub mod proxy;
#[cfg(unix)]
#[path = "system_proxy.rs"]
pub mod proxy;
#[cfg(windows)]
mod startup;
#[cfg(unix)]
#[path = "login_item.rs"]
mod startup;
#[cfg(windows)]
pub mod tray;
#[cfg(unix)]
pub mod unix;
use crate::{
    app::{App, Command, Desk, Reply, Sheet},
    connection::zapret,
    settings::Mode,
    ui::prelude::*,
};
#[cfg(windows)]
pub use clipboard_win as clipboard;
use serde::{Deserialize, Serialize};
use std::time::Duration;
#[cfg(unix)]
pub use unix as tray;
#[cfg(unix)]
pub use unix as clipboard;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub to_tray: bool,
    pub hidden: bool,
    pub connect: bool,
    pub resume: bool,
    pub system_proxy: bool,
    pub auto_update: bool,
    pub address: std::net::SocketAddrV4,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            to_tray: false,
            hidden: false,
            connect: false,
            resume: false,
            system_proxy: false,
            auto_update: true,
            address: std::net::SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, 32187),
        }
    }
}
pub fn address(raw: &str) -> crate::profiles::feed::Result<std::net::SocketAddrV4> {
    raw.trim()
        .parse()
        .ok()
        .filter(valid_address)
        .ok_or("proxy.invalid_address")
}
pub fn valid_address(v: &std::net::SocketAddrV4) -> bool {
    v.ip().is_loopback() && v.port() != 0
}
#[test]
fn local_address_only() {
    for s in [
        "0.0.0.0:80",
        "127.0.0.1:0",
        "10.0.0.1:1080",
        "127.0.0.1:65536",
    ] {
        assert!(address(s).is_err());
    }
    assert_eq!(address("127.0.0.2:9090").unwrap().port(), 9090);
}

// Never start a saved connection while handling an import or elevation request.
fn launch(
    cfg: &crate::settings::Settings,
    arg: Option<&std::ffi::OsStr>,
    tray: bool,
) -> (bool, bool) {
    let startup = arg == Some(std::ffi::OsStr::new("--startup"));
    let hide = startup && tray && cfg.desktop.hidden;
    let connect = (startup || arg.is_none())
        && cfg.desktop.connect
        && cfg.mode != Mode::Zapret
        && cfg.profile.current().is_some();
    (hide, connect)
}

#[test]
fn startup_requires_consent_and_an_available_target() {
    use crate::{profiles::feed::Profile, settings::Settings};
    let mut cfg = Settings::default();
    let startup = Some(std::ffi::OsStr::new("--startup"));
    assert_eq!(launch(&cfg, startup, true), (false, false));
    cfg.desktop.hidden = true;
    cfg.desktop.connect = true;
    assert_eq!(launch(&cfg, startup, false), (false, false));
    cfg.profile = Profile::parse("trojan://demo@example.org:443#test").unwrap();
    for mode in [Mode::Vpn, Mode::Proxy] {
        cfg.mode = mode;
        assert_eq!(launch(&cfg, startup, true), (true, true));
        assert_eq!(launch(&cfg, startup, false), (false, true));
        assert_eq!(launch(&cfg, None, true), (false, true));
        for arg in ["feint://import/test", "--restart", "--unknown"] {
            assert_eq!(launch(&cfg, Some(arg.as_ref()), true), (false, false));
        }
    }
    cfg.mode = Mode::Zapret;
    assert_eq!(launch(&cfg, startup, true), (true, false));
    cfg.mode = Mode::Vpn;
    cfg.desktop.connect = false;
    assert_eq!(launch(&cfg, None, true), (false, false));
}
impl Desk {
    pub fn toggle_connection(self: &App) {
        if self.busy.get().is_some() || self.sheet.get().is_some() {
            return;
        }
        if self.online.get() {
            self.send(Command::Stop);
            return;
        }
        let (mode, ready) = {
            let cfg = self.settings.borrow();
            (cfg.mode, cfg.profile.current().is_some())
        };
        if mode == Mode::Zapret {
            #[cfg(unix)]
            if self.settings.borrow().zapret.needs_tpws() && !zapret::available() {
                tray::show(self);
                self.open(Sheet::Zapret);
                return;
            }
            #[cfg(windows)]
            if !zapret::available() || !zapret::elevated() {
                tray::show(self);
                self.open(Sheet::Zapret);
                return;
            }
        } else if !ready {
            tray::show(self);
            self.open(Sheet::Import);
            return;
        }
        let config = self.settings.borrow().session();
        self.send(Command::Start(Box::new(config)))
    }
    fn launch_preferences(self: &App) {
        if !self.storage_ok || self.sheet.get().is_some() || !self.note.is_empty() {
            return;
        }
        let arg = std::env::args_os().nth(1);
        let (hide, connect) = launch(&self.settings.borrow(), arg.as_deref(), self.tray.get());
        if hide {
            self.window.set_visible(false);
        }
        if connect {
            self.toggle_connection();
        }
    }
    pub fn restore_proxy(&self) {
        #[cfg(windows)]
        if self.proxy_active.get() {
            match proxy::recover() {
                Ok(()) => self.proxy_active.set(false),
                Err(message) => {
                    self.note.set(message.into());
                }
            }
        }
    }
    pub(crate) fn activate_proxy(&self) -> crate::profiles::feed::Result<()> {
        #[cfg(windows)]
        let cfg = self.settings.borrow();
        #[cfg(windows)]
        if cfg.mode == Mode::Proxy && cfg.desktop.system_proxy {
            proxy::enable(cfg.desktop.address)?;
            self.proxy_active.set(true);
        }
        Ok(())
    }
    pub async fn connected(self: &App, epoch: u64) {
        if let Err(e) = self.activate_proxy() {
            let _ = self.request(Command::Stop).await;
            self.reset_connection();
            self.busy.set(None);
            self.note.set(e.into());
            tray::show(self);
            return;
        }
        self.busy.set(None);
        self.log(match self.settings.borrow().mode {
            Mode::Vpn => "connection.vpn_started",
            Mode::Proxy => "connection.proxy_started",
            Mode::Zapret => "connection.zapret_started",
        });
        self.monitor(epoch).await;
    }
    pub async fn stop_session(self: &App, epoch: u64) -> bool {
        self.restore_proxy();
        // Keep the listener alive if Windows still relies on it.
        if !self.proxy_active.get() {
            match self.request(Command::Stop).await {
                Ok(Reply::Stopped) => {
                    self.log("connection.disconnected");
                    self.reset_connection();
                    self.busy.set(None);
                    return true;
                }
                Err(message) => self.note.set(message.into()),
                _ => self.note.set("connection.stop_failed".into()),
            };
        }
        self.busy.set(None);
        tray::show(self);
        self.monitor(epoch).await;
        false
    }
    pub fn wake(self: &App) {
        let cfg = self.settings.borrow();
        if (cfg.mode == Mode::Vpn && cfg.kill_switch)
            || !cfg.desktop.resume
            || cfg.mode == Mode::Zapret
            || !self.online.get()
            || self.busy.get().is_some()
        {
            return;
        }
        drop(cfg);
        let a = self.clone();
        let epoch = self.epoch.get();
        self.tasks.spawn(async move {
            zgx::timer::sleep(Duration::from_secs(2)).await;
            if a.epoch.get() != epoch || a.busy.get().is_some() || !a.online.get() {
                return;
            }
            a.log("connection.wake_reconnect");
            a.epoch.set(epoch + 1);
            a.busy.set(Some(crate::app::Activity::Connect));
            if a.stop_session(epoch + 1).await {
                a.toggle_connection();
            }
        });
    }
}
pub(crate) fn option(label: &'static str, hint: &'static str, value: Signal<bool>) -> View {
    let read = value.clone();
    let write = value.clone();
    hit()
        .veil()
        .h(56.)
        .px(13.)
        .gap(8.)
        .child(
            column()
                .grow()
                .w(0.)
                .gap(1.)
                .child(title(label, 15.).truncate())
                .child(caption(hint, 12., DIM).truncate()),
        )
        .child(toggle(value).pointer_events(false))
        .pressed_when(move || read.get())
        .on_click(move || {
            write.set(!write.get());
        })
}
pub fn view(a: &App, cx: &mut Context) -> View {
    let prefs = a.settings.borrow().desktop;
    let registered = startup::enabled();
    if let Err(message) = registered {
        a.note.set(message.into());
    }
    let start = cx.state(registered.unwrap_or(false));
    let hidden = cx.state(prefs.hidden);
    let tray = cx.state(prefs.to_tray);
    let connect = cx.state(prefs.connect);
    let resume = cx.state(prefs.resume);

    let desk = a.clone();
    let apply = action("common.save", "tick", true).w_full().h(44.);
    let locale = cx.state(a.settings.borrow().locale);
    let list = column().grow().w_full().px(14.).pt(5.).gap(7.);
    let list = list
        .child(
            option(
                if cfg!(windows) {
                    "settings.startup"
                } else {
                    "settings.login_item"
                },
                "settings.startup_hint",
                start.clone(),
            )
            .disabled(registered.is_err()),
        )
        .child(
            option(
                "settings.start_in_tray",
                if cfg!(windows) {
                    "settings.start_in_tray_hint"
                } else {
                    "settings.startup_hint"
                },
                hidden.clone(),
            )
            .disabled(!a.tray.get()),
        )
        .child(
            option(
                "settings.close_to_tray",
                "settings.close_to_tray_hint",
                tray.clone(),
            )
            .disabled(!a.tray.get()),
        );
    let list = list.child(option(
        "settings.auto_connect",
        "settings.auto_connect_hint",
        connect.clone(),
    ));
    let list = list.child(option(
        "settings.after_sleep",
        "settings.after_sleep_hint",
        resume.clone(),
    ));
    list.child(language::picker(a, cx, locale.clone()))
        .child(space())
        .child(apply.on_click(move || {
            if !desk.editable() {
                return;
            }
            let changed = registered.is_ok_and(|before| before != start.get());
            if changed && let Err(e) = startup::set(start.get()) {
                desk.note.set(e.into());
                return;
            }
            let prefs = Preferences {
                hidden: hidden.get(),
                to_tray: tray.get(),
                connect: connect.get(),
                resume: resume.get(),
                ..prefs
            };
            if desk.save(|cfg| {
                cfg.desktop = prefs;
                cfg.locale = locale.get();
            }) {
                desk.goto(crate::app::Scene::Network);
            } else {
                if changed && startup::set(!start.get()).is_err() {
                    desk.note.set("settings.startup_error".into());
                }
            }
        }))
}

pub fn connection(a: &App, cx: &mut Context) -> View {
    let cfg = a.settings.borrow();
    let value = cx.state(cfg.desktop.address.to_string());
    let system = cx.state(cfg.desktop.system_proxy);
    let desk = a.clone();
    let selected_mode = cx.state(cfg.mode);
    let tail = a.clone();
    let enabled = cfg.browser_tail || !cfg.tail_key.is_empty();
    let kill = cx.state(cfg.kill_switch);
    let zap = zapret::Draft::new(cx, cfg.zapret);
    let mut group = column().gap(6.);
    for (mode, label, hint) in [
        (Mode::Vpn, "VPN", "mode.tunnel"),
        (Mode::Proxy, "Proxy", "mode.protocols"),
        (Mode::Zapret, "Zapret", "mode.direct"),
    ] {
        let selected = selected_mode.clone();
        let pick = selected.clone();
        let mark_state = selected.clone();
        group = group.child(
            base_button()
                .h(42.)
                .px(12.)
                .justify_start()
                .reactive_style(move || {
                    Styles::new().bg(rgba(if selected.get() == mode {
                        0xffffffce
                    } else {
                        CLEAR
                    }))
                })
                .hover(|s| s.bg(rgba(0xffffff85)))
                .child(morph(move || mark_state.get() == mode, |on, _| mark(on)))
                .child(title(label, 14.))
                .child(space())
                .child(caption(hint, 12., DIM))
                .on_click(move || {
                    pick.set(mode);
                }),
        );
    }
    let page = selected_mode.clone();
    let address_text = value.clone();
    let os_proxy = system.clone();
    let protected = kill.clone();
    let options = zap.clone();
    let details = morph(
        move || page.get(),
        move |mode, _| {
            let section = column().gap(9.).w_full();
            match mode {
                Mode::Vpn => {
                    let section = section.child(option(
                        "Kill Switch",
                        if cfg!(target_os = "macos") {
                            "mac.guard_summary"
                        } else {
                            "guard.summary"
                        },
                        protected.clone(),
                    ));
                    let read = protected.clone();
                    let owner = tail.clone();
                    section.child(morph(
                        move || read.get(),
                        move |strict, _| {
                            if !strict {
                                return tail_button(owner.clone(), enabled);
                            }
                            let hint = if cfg!(target_os = "macos") {
                                "mac.guard_hint"
                            } else {
                                "guard.description"
                            };
                            caption(hint, 13., DIM)
                                .line_height(18.)
                                .text_wrap(true)
                                .px(8.)
                        },
                    ))
                }
                Mode::Proxy => {
                    let section = section
                        .child(title("proxy.address", 14.).pl(6.))
                        .child(input(
                            "proxy.address",
                            "127.0.0.1:32187",
                            address_text.clone(),
                            false,
                        ));
                    let section = section.child(option(
                        "proxy.system",
                        if cfg!(windows) {
                            "proxy.system_hint"
                        } else {
                            "proxy.desktop_hint"
                        },
                        os_proxy.clone(),
                    ));
                    section.child(tail_button(tail.clone(), enabled))
                }
                Mode::Zapret => section.child(options.view()).child(
                    caption(
                        if cfg!(windows) {
                            "zapret.warning"
                        } else {
                            "zapret.tpws_hint"
                        },
                        13.,
                        DIM,
                    )
                    .text_wrap(true)
                    .px(8.),
                ),
            }
        },
    );
    column()
        .grow()
        .gap(9.)
        .px(14.)
        .pt(4.)
        .child(tile().p(5.).child(group))
        .child(details)
        .child(space())
        .child(
            action("common.save", "tick", true)
                .h(44.)
                .on_click(move || {
                    let mode = selected_mode.get();
                    let options = zap.read();
                    if mode == Mode::Zapret
                        && let Err(e) = options.validate()
                    {
                        desk.note.set(e.into());
                        return;
                    }
                    let proxy = if mode == Mode::Proxy {
                        match address(&value.get()) {
                            Ok(addr) => Some(addr),
                            Err(e) => {
                                desk.note.set(e.into());
                                return;
                            }
                        }
                    } else {
                        None
                    };
                    if desk.save(|s| {
                        s.mode = mode;
                        if mode == Mode::Vpn {
                            s.kill_switch = kill.get();
                        }
                        if mode == Mode::Zapret {
                            s.zapret = options;
                        }
                        if let Some(addr) = proxy {
                            s.desktop.system_proxy = system.get();
                            s.desktop.address = addr;
                        }
                    }) {
                        desk.goto(crate::app::Scene::Network);
                    }
                }),
        )
}
fn tail_button(tail: App, enabled: bool) -> View {
    hit()
        .veil()
        .h(54.)
        .px(14.)
        .child(icon("net", INK, 20.))
        .child(title("Tailscale", 15.))
        .child(space())
        .child(caption(
            if enabled {
                "common.configured"
            } else {
                "common.disabled"
            },
            13.,
            DIM,
        ))
        .child(icon("arrow", DIM, 16.))
        .on_click(move || tail.open(Sheet::Tail))
}

/// Open a URL already validated by its feature.
pub(crate) fn launch_browser(url: &str) -> bool {
    #[cfg(unix)]
    {
        crate::desktop::unix::open_link(url)
    }
    #[cfg(windows)]
    let wide: Vec<_> = url.encode_utf16().chain([0]).collect();
    // Validated web URL, no command interpreter or arguments.
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::core::w!("open"),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        ) as isize
            > 32
    }
}
