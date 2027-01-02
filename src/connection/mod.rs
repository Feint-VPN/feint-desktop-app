pub(crate) mod engine;
#[cfg(any(unix, test))]
mod filter_rules;
#[cfg(windows)]
mod guard;
pub(crate) mod ip;
#[cfg(target_os = "linux")]
pub(crate) mod linux;
#[cfg(target_os = "macos")]
pub(crate) mod mac;
#[cfg(any(target_os = "macos", test))]
mod mac_bridge;
#[cfg(target_os = "macos")]
mod mac_guard;
mod mode;
pub(crate) mod output;
mod session;
mod smile;
mod visual;
pub(crate) mod zapret;
#[cfg(any(test, unix))]
mod zapret_relay;
use crate::settings::Mode;
use crate::{
    app::{Activity, App, Scene, Sheet},
    ui::prelude::*,
};
use mode::mode_picker;
pub(crate) use session::{bytes, empty};

const ORBIT: f32 = 310.;

pub(crate) fn view(a: &App, cx: &mut Context) -> View {
    let cfg = a.settings.borrow();
    let route = cfg.profile.current();
    let automatic = cfg.selection() != crate::settings::Selection::Manual;
    let mode = cfg.mode;
    let local = mode == Mode::Zapret;
    let ready = local || route.is_some();
    let hover = cx.state(false);
    let pressed = cx.state(false);
    let glow = hover.clone();
    let focus_key = cx.state(false);
    let key = focus_key.clone();
    let press = pressed.clone();
    let on = a.online.clone();
    let busy = a.busy.clone();
    let active = spring(cx, if on.get() { 1. } else { 0. }, 8., move || {
        if on.get() { 1. } else { 0. }
    });
    let focus = spring(cx, 0., 9., move || {
        if glow.get()
            || key.get()
            || matches!(busy.get(), Some(Activity::Connect | Activity::Disconnect))
        {
            1.
        } else {
            0.
        }
    });
    let depth = spring(cx, 0., 16., move || if press.get() { 1. } else { 0. });
    let pointer = cx.state([0., 0.]);
    let direction = [0, 1].map(|i| {
        let target = pointer.clone();
        spring(cx, 0., 14., move || target.get()[i])
    });
    let shown = cx.state(false);
    let click = smile::on_click(a.clone(), cx, shown.clone());
    let app = a.clone();
    let watch = a.clone();
    let face = morph(
        move || {
            shown.get() && !watch.online.get() && !watch.blocked.get() && watch.busy.get().is_none()
        },
        move |smiling, _| {
            if smiling {
                return smile::mark();
            }
            overlay()
                .size(200., 200.)
                .items_center()
                .justify_center()
                .pointer_events(false)
                .child(visual::mark())
                .child(status(&app, mode))
        },
    );
    let primary = base_button()
        .size(200., 200.)
        .hover(|s| s)
        .active(|s| s)
        .rounded(100.)
        .focus(|s| s)
        .label(crate::i18n::t(if local {
            "connection.toggle_zapret"
        } else {
            "connection.toggle_vpn"
        }))
        .child(face)
        .on_mount(move |node| {
            let Some(bounds) = node.observe_bounds() else {
                return;
            };
            node.on_event(move |e| match e.event {
                InputEvent::PointerMove { x, y } | InputEvent::PointerDown { x, y, .. } => {
                    let rect = bounds.get();
                    let dx = (x - rect.x - rect.width * 0.5) / 100.;
                    let dy = (y - rect.y - rect.height * 0.5) / 100.;
                    let d = dx.hypot(dy).max(1.);
                    pointer.set([dx / d, dy / d]);
                }
                InputEvent::PointerLeave | InputEvent::PointerCancel => {
                    pointer.set([0., 0.]);
                }
                _ => {}
            });
        })
        .on_event(move |e| match e.event {
            InputEvent::Focus => {
                focus_key.set(true);
            }
            InputEvent::Blur => {
                focus_key.set(false);
            }
            InputEvent::PointerEnter => {
                hover.set(true);
            }
            InputEvent::PointerDown { .. } => {
                pressed.set(true);
            }
            InputEvent::PointerLeave | InputEvent::PointerCancel => {
                hover.set(false);
                pressed.set(false);
            }
            InputEvent::PointerUp { .. } => {
                pressed.set(false);
            }
            _ => {}
        })
        .on_click(click);
    let control = overlay()
        .size(ORBIT, ORBIT)
        .items_center()
        .justify_center()
        .child(visual::ripple(focus, active, depth, direction))
        .child(primary);
    let picker = mode_picker(a, mode);
    let go = a.clone();
    let mut server = hit()
        .w_full()
        .h(76.)
        .shrink_0()
        .px(14.)
        .gap(12.)
        .rounded(26.)
        .veil()
        .child(
            row()
                .size(44., 44.)
                .rounded(22.)
                .items_center()
                .justify_center()
                .bg(rgba(0xffffffbb))
                .child(
                    if !local
                        && !automatic
                        && let Some(flag) =
                            route.and_then(|r| crate::locations::flags::flag(r, 28.))
                    {
                        flag
                    } else {
                        icon(
                            if local {
                                "sliders"
                            } else if ready {
                                "location"
                            } else {
                                "plus"
                            },
                            INK,
                            23.,
                        )
                    },
                ),
        );
    let (name, sub) = if local {
        ("zapret.settings", cfg.zapret.summary())
    } else {
        match route {
            Some(r) => (
                r.name(),
                format!(
                    "{}  ·  {}",
                    r.protocol,
                    if r.xray() { "Xray" } else { "sing-box" }
                ),
            ),
            None => ("servers.none_selected", "subscription.add".to_owned()),
        }
    };
    server = server.child(
        column()
            .w(0.)
            .grow()
            .gap(2.)
            .child(
                if automatic && route.is_some() {
                    let active = a.active_server.clone();
                    let key = if cfg.selection() == crate::settings::Selection::Profiles {
                        "profiles.automatic"
                    } else {
                        "servers.automatic"
                    };
                    column()
                        .w_full()
                        .child(title(key, 16.).truncate())
                        .child(morph(
                            move || active.get(),
                            |name, _| {
                                raw_text(
                                    name.unwrap_or_else(|| {
                                        crate::i18n::t("servers.best_available")
                                    }),
                                    13.,
                                    DIM,
                                )
                                .truncate()
                            },
                        ))
                } else if route.is_some() && !local {
                    raw_text(name, 16., INK).font_weight(600)
                } else {
                    title(name, 16.)
                }
                .truncate(),
            )
            .child(if automatic && route.is_some() {
                div().h(0.)
            } else {
                caption(sub, 13., DIM).truncate()
            }),
    );
    if !local && ready {
        let ping = a.diagnostics.ping.clone();
        let checked = a.latency.clone();
        let index = cfg.profile.selected;
        server = server.child(crate::ui::motion::counter(
            move || {
                ping.get()
                    .or_else(|| {
                        if automatic {
                            return None;
                        }
                        checked.with(|v| v.iter().find(|(i, _)| *i == index).and_then(|p| p.1))
                    })
                    .map(crate::network::speed::delay)
                    .unwrap_or_default()
            },
            13.,
            DIM,
        ));
    }
    server = server.child(icon("arrow", DIM, 17.)).on_click(move || {
        if local {
            go.open(Sheet::Zapret)
        } else if ready {
            go.goto(Scene::Locations)
        } else {
            go.open(Sheet::Import)
        }
    });
    let settings = a.clone();
    let watch = a.clone();
    let desk = a.clone();
    let summary = morph(
        move || (watch.online.get(), watch.blocked.get()),
        move |(active, blocked), _| {
            if blocked {
                return caption(
                    if cfg!(target_os = "macos") {
                        "mac.blocked"
                    } else {
                        "guard.vpn_lost"
                    },
                    12.,
                    INK,
                );
            }
            if !active || local {
                return div().h(0.);
            }
            let mut counters = row().gap(10.).items_center().justify_center();
            for (i, icon_name) in ["down", "up"].iter().enumerate() {
                let stats = desk.stats.clone();
                counters = counters.child(
                    row()
                        .items_center()
                        .gap(3.)
                        .child(icon(icon_name, DIM, 14.))
                        .child(crate::ui::motion::counter(
                            move || stats.get()[i].clone(),
                            12.,
                            INK,
                        )),
                );
            }
            counters
        },
    );
    let footer = row()
        .w_full()
        .h(62.)
        .shrink_0()
        .items_center()
        .gap(6.)
        .child(crate::account::footer(a))
        .child(
            column()
                .grow()
                .w(0.)
                .items_center()
                .justify_center()
                .child(ip::control(a, cx))
                .child(summary),
        )
        .child(tool("settings.title", "settings").on_click(move || settings.goto(Scene::Network)));
    column()
        .grow()
        .h(0.)
        .px(16.)
        .items_center()
        .gap(6.)
        .child(
            column()
                .grow()
                .h(0.)
                .w_full()
                .items_center()
                .justify_center()
                .child(control),
        )
        .child(picker)
        .child(server)
        .child(footer)
}

fn status(a: &App, mode: Mode) -> View {
    let local = mode == Mode::Zapret;
    let watch = a.clone();
    let session = a.stats.clone();
    morph(
        move || (watch.online.get(), watch.busy.get(), watch.blocked.get()),
        move |(live, busy, blocked), cx| {
            let pending = matches!(busy, Some(Activity::Connect | Activity::Disconnect));
            let label = if let Some(task @ (Activity::Connect | Activity::Disconnect)) = busy {
                if task == Activity::Connect {
                    "connection.connecting"
                } else {
                    task.label()
                }
            } else if blocked {
                "guard.unblock"
            } else if live {
                match mode {
                    Mode::Vpn => "connection.connected",
                    Mode::Proxy => "connection.proxy_on",
                    Mode::Zapret => "connection.zapret_on",
                }
            } else if local {
                "connection.enable"
            } else {
                "connection.start"
            };
            let reveal = spring(cx, 0., 12., || 1.);
            let mut state = column()
                .items_center()
                .gap(4.)
                .pt(if live || pending { 72. } else { 51. })
                .child(caption(label, 19., 0xffffff).font_weight(600));
            if pending {
                state = state.child(crate::ui::progress::dots(label, true));
            } else if blocked {
                state = state.child(caption("Kill Switch", 13., 0xdcdcdc));
            } else if live {
                let stats = session.clone();
                state = state.child(crate::ui::motion::timer(stats));
            }
            state.reactive_style(move || Styles::new().translate(0., (1. - reveal.get()) * 4.))
        },
    )
}
