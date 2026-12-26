use crate::{app::App, settings::Mode, ui::prelude::*};

const MODES: &[(Mode, &str, &str, &str)] = &[
    (
        Mode::Vpn,
        "VPN",
        if cfg!(windows) {
            "mode.vpn_hint"
        } else {
            "mode.tunnel_hint"
        },
        "vpn-choice",
    ),
    (Mode::Proxy, "Proxy", "mode.proxy_hint", "proxy-choice"),
    (
        Mode::Zapret,
        "Zapret",
        if cfg!(windows) {
            "mode.zapret_hint"
        } else {
            "zapret.tpws_hint"
        },
        "zapret-choice",
    ),
];
const STEP: f32 = 44.;
const HEIGHT: f32 = STEP * MODES.len() as f32 + 8.;
pub(crate) fn mode_picker(a: &App, mode: Mode) -> View {
    let desk = a.clone();
    component(move |cx| {
        let open = cx.state(false);
        let pending = cx.state(None::<Mode>);
        let active = cx.state(mode);

        let visible = open.clone();
        let closing = pending.clone();
        let amount = spring(cx, 0., 15., move || {
            if visible.get() && closing.get().is_none() {
                1.
            } else {
                0.
            }
        });
        let (shown, choice, hot, level, owner) = (
            open.clone(),
            pending.clone(),
            active.clone(),
            amount.clone(),
            desk.clone(),
        );
        // Saving rebuilds the scene. Finish shrinking back to the trigger first.
        let finish = cx.runtime().effect(move || {
            if let Some(next) = choice.get() {
                if level.get() < 0.026 || !shown.get() {
                    shown.set(false);
                    choice.set(None);
                    if next != mode {
                        owner.save(|cfg| cfg.mode = next);
                    }
                }
            } else if !shown.get() {
                hot.set(mode);
            }
        });
        cx.retain(finish);
        let turn = amount.clone();
        let chevron =
            row()
                .size(30., 30.)
                .rounded(15.)
                .bg(rgba(0x0000000c))
                .items_center()
                .justify_center()
                .child(icon("chevron", INK, 16.).reactive_style(move || {
                    Styles::new().rotate(std::f32::consts::PI * turn.get())
                }));
        let label = MODES[mode as usize].1;
        let caption_mode = pending.clone();
        let guarded = mode == Mode::Vpn && desk.settings.borrow().kill_switch;
        let live = desk.online.clone();
        let current_label = changing(
            move || {
                if guarded && live.get() {
                    return "VPN · Kill Switch".to_owned();
                }
                MODES[caption_mode.get().unwrap_or(mode) as usize]
                    .1
                    .to_owned()
            },
            15.,
            INK,
        );
        let blocked = desk.clone();
        let base = soft_control(cx, base_button())
            .label(crate::i18n::t("mode.accessible").replace("{label}", label))
            .veil()
            .disabled_when(move || blocked.blocked.get() || blocked.busy.get().is_some());
        let trigger = base
            .w(219.)
            .h(44.)
            .pl(16.)
            .pr(7.)
            .rounded(22.)
            .child(
                current_label
                    .text_size(15.)
                    .line_height(21.)
                    .text_color(rgb(INK)),
            )
            .child(space())
            .child(chevron);
        let opacity = amount.clone();
        let trigger = trigger.more_style(move |_, out| {
            *out = Some(
                out.take()
                    .unwrap_or_default()
                    .opacity(1. - (opacity.get() * 1.65).min(1.)),
            );
        });
        let edge = amount.clone();
        let anchor = (26. + mode as usize as f32 * STEP) / HEIGHT;
        let start = 44. / HEIGHT;
        let stretch = move |t: f32| {
            let bulge = t * (1. - t);
            let x = (219. + 21. * t) / 240.;
            (x + 0.08 * bulge, start + (1. - start) * t + 0.24 * bulge)
        };
        let shell = div()
            .veil()
            .blur(15.)
            .bg(rgba(0xfafafad8))
            .pointer_events(false)
            .reactive_style(move || {
                let t = edge.get();
                let bulge = t * (1. - t);
                Styles::new()
                    .rounded(22. + 24. * bulge)
                    .transform_origin(0.5, anchor)
                    .scale_xy(stretch(t).0, stretch(t).1)
                    .opacity((t * 1.94).min(1.))
            });
        let target = active.clone();
        let track = spring(cx, mode as u8 as f32, 24., move || {
            target.get() as u8 as f32
        });
        let highlight = div()
            .w_full()
            .h(42.)
            .rounded(20.)
            .bg(rgba(0x0000000e))
            .pointer_events(false)
            .reactive_style(move || {
                let t = track.get();
                Styles::new()
                    .translate(0., STEP * t)
                    .scale_xy(1., 1. + 0.42 * t.fract() * (1. - t.fract()))
            });
        let mut rows = column().w_full().gap(2.);
        for &(next, name, hint, id) in MODES {
            let (hot, choose, checked) = (active.clone(), pending.clone(), pending.clone());
            let mark = pending.clone();
            rows = rows.child(
                menu_item(name)
                    .id(id)
                    .menu_radio()
                    .menu_checked_when(move || checked.get().unwrap_or(mode) == next)
                    .keep_open()
                    .w_full()
                    .h(42.)
                    .px(12.)
                    .gap(10.)
                    .items_center()
                    .border(0.)
                    .bg(rgba(CLEAR))
                    .hover(|s| s)
                    .active(|s| s)
                    .focus(|s| s)
                    .accessible_description(crate::i18n::t(hint))
                    .child(
                        div()
                            .size(9., 9.)
                            .rounded(4.5)
                            .bg(rgb(INK))
                            .pointer_events(false)
                            .reactive_style(move || {
                                Styles::new().opacity(if mark.get().unwrap_or(mode) == next {
                                    1.
                                } else {
                                    0.
                                })
                            }),
                    )
                    .child(caption(name, 14., INK).pointer_events(false))
                    .on_event(move |e| {
                        if matches!(
                            e.event,
                            InputEvent::PointerEnter
                                | InputEvent::PointerMove { .. }
                                | InputEvent::Focus
                        ) {
                            hot.set(next);
                        }
                    })
                    .on_click(move || {
                        if choose.get().is_none() {
                            choose.set(Some(next));
                        }
                    }),
            );
        }
        let items = overlay()
            .w_full()
            .h(HEIGHT - 10.)
            .child(column().child(highlight))
            .child(rows)
            .reactive_style(move || {
                let t = amount.get();
                Styles::new()
                    .filter_blur(4. * (1. - t))
                    .opacity(((t - 0.13) / 0.65).clamp(0., 1.))
                    .transform_origin(0.5, anchor)
                    .scale_xy(stretch(t).0, stretch(t).1)
            });
        menu("mode.title", open, trigger)
            .open_over(move || MODES[mode as usize].3.into())
            .match_anchor_width()
            .p(0.)
            .border(0.)
            .bg(rgba(CLEAR))
            .shadows(Vec::<zgx::scene::BoxShadow>::new())
            .rounded(0.)
            .child(
                overlay()
                    .w_full()
                    .h(HEIGHT)
                    .child(shell)
                    .child(column().p(5.).child(items)),
            )
    })
}
