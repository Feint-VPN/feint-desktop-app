use super::prelude::*;
use crate::{
    account,
    app::{App, Sheet},
    network, profiles,
};
use zgx::input::{Key, PointerButton};

const INSET: f32 = 10.;
const RATE: f32 = 11.5;

fn smooth(value: f32, from: f32, to: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Glass stretches on each axis. Its contents follow the shorter axis so
// labels never distort or spill beyond the surface as the form changes.
fn glass_size(t: f32, height_ratio: f32, pull: f32) -> (f32, f32) {
    let rest = 1. - t;
    let swell = t * rest;
    let x = 1. - 0.68 * rest.powi(3) + 0.14 * swell - pull * 0.04;
    let y = 0.16 * rest + height_ratio + 0.96 * swell + pull * 0.035;
    (x, y)
}

#[test]
fn glass_settles_without_distorting_the_form() {
    assert_eq!(glass_size(0., 0., 0.), (0.32, 0.16));
    assert_eq!(glass_size(1., 1., 0.), (1., 1.));
    for frame in 0..=100 {
        let t = frame as f32 / 100.;
        let (w, h) = glass_size(t, t, 0.);
        assert!((0.3..=1.03).contains(&w));
        assert!((0.15..=1.01).contains(&h));
        assert!(smooth(t, 0.24, 0.88) <= smooth(t, 0., 0.54));
    }
}

fn dismiss_sheet(a: &App) {
    if matches!(
        (a.sheet.get(), a.loading.get()),
        (Some(Sheet::Account), Some(crate::app::Activity::Login))
            | (
                Some(Sheet::Wallet | Sheet::Details(_)),
                Some(crate::app::Activity::Account)
            )
    ) {
        a.cancel_load();
    }
    if a.sheet.get().is_some() {
        a.sheet.set(None);
        a.note.set(String::new());
    }
}

// Keep the focus scope and form mounted until the glass has disappeared.
pub(super) fn sheets(a: &App, viewport: Signal<(f32, f32)>) -> View {
    let a = a.clone();
    component(move |cx| {
        let presented = cx.state(false);
        let content = cx.state(None);
        let height = cx.state(0.0_f32);
        let drag = cx.state(0.0_f32);
        let requested = a.sheet.clone();
        let size = height.clone();
        let progress = spring(cx, 0., RATE, move || {
            if requested.get().is_some() && size.get() > 0. {
                1.
            } else {
                0.
            }
        });
        // Animate the measured height separately so switching forms or adding
        // a validation message cannot restart the backdrop transition.
        let requested = a.sheet.clone();
        let size = height.clone();
        let extent = spring(cx, 0., RATE, move || {
            if requested.get().is_some() {
                size.get()
            } else {
                0.
            }
        });
        let pull = drag.clone();
        let shift = spring(cx, 0., 23., move || pull.get());
        // For a change of form, hand over at the dimmest point of one
        // continuous spring. No empty frame between the two layouts.
        let next = a.sheet.clone();
        let mounted = content.clone();
        let swap = spring(cx, 0., 22., move || match (mounted.get(), next.get()) {
            (Some(old), Some(new)) if old != new => 1.,
            _ => 0.,
        });
        let requested = a.sheet.clone();
        let current = content.clone();
        let fade = swap.clone();
        let visible = presented.clone();
        let travel = progress.clone();
        let reset_drag = drag.clone();
        let watch = cx.runtime().effect(move || {
            if let Some(kind) = requested.get() {
                if current.get().is_none() || (current.get() != Some(kind) && fade.get() >= 0.84) {
                    current.set(Some(kind));
                }
                visible.set(true);
            } else if travel.get() < 0.014 {
                visible.set(false);
                current.set(None);
                reset_drag.set(0.);
            }
        });
        cx.retain(watch);

        let desk = a.clone();
        let size = height.clone();
        let offset = drag.clone();
        let scrim = progress.clone();
        let drift = shift.clone();
        let surface = switch_or_none(
            move || content.get(),
            move |kind, cx| {
                let kind = kind?;
                let height = size.clone();
                let position = size.clone();
                let reveal = progress.clone();
                let travel = progress.clone();
                let enabled = progress.clone();
                let distance = shift.clone();
                let lift = progress.clone();
                let tall = size.clone();
                let stretch = shift.clone();
                let span = extent.clone();
                let phase = progress.clone();
                let geometry = move || {
                    let h = position.get().max(1.);
                    let pull = stretch.get() / h;
                    let axes = glass_size(phase.get(), (span.get() / h).min(2.), pull);
                    (axes, pull)
                };
                let content_size = geometry.clone();
                let inputs = desk.sheet.clone();
                let card = sheet_form(
                    &desk,
                    kind,
                    cx,
                    grabber(&desk, offset.clone(), size.clone()),
                );
                let form = swap.clone();
                let runtime = cx.runtime();
                Some(
                    overlay()
                        .w_full()
                        .shrink_0()
                        .child(
                            div()
                                .veil()
                                // A gradient on the moving, rounded sheet forces a new
                                // raster on every frame. Keep Veil's edge lighting and
                                // animate only the shape over a uniform surface.
                                .bg(rgb(0xf5f5f5))
                                .reactive_style(move || {
                                    let ((x, y), pull) = geometry();
                                    let t = travel.get();
                                    Styles::new()
                                        .transform_origin(0.5, 1.)
                                        .scale_xy(x, y)
                                        .rounded(29. + 98. * (1. - t).powi(2) + 14. * pull)
                                        .opacity(smooth(t, 0., 0.54))
                                }),
                        )
                        .child(card.reactive_style(move || {
                            let ((x, y), _) = content_size();
                            let show = smooth(reveal.get(), 0.24, 0.88) * (1. - form.get());
                            Styles::new()
                                .opacity(show)
                                .filter_blur(5. * form.get() + 2.8 * (1. - reveal.get()))
                                .transform_origin(0.5, 1.)
                                .scale(x.min(y).min(1.))
                        }))
                        .on_mount(move |node| {
                            let Some(bounds) = node.observe_size() else {
                                return;
                            };
                            let measure = runtime.effect(move || {
                                let h = bounds.get().1;
                                if h > 0. {
                                    height.set(h);
                                }
                            });
                            node.retain(measure);
                        })
                        .pointer_events_when(move || {
                            inputs.get() == Some(kind) && enabled.get() > 0.62
                        })
                        .reactive_style(move || {
                            Styles::new().translate(
                                0.,
                                distance.get()
                                    + (1. - lift.get()).powi(2) * (tall.get() * 0.5 + INSET),
                            )
                        }),
                )
            },
        );

        let outside = || {
            let close = a.clone();
            div().grow().w_full().on_click(move || {
                dismiss_sheet(&close);
            })
        };
        let escape = a.clone();
        let dismiss = a.clone();
        let layers = overlay()
            .w_full()
            .h_full()
            .child(div().pointer_events(false).reactive_style(move || {
                let pull = drift.get() / height.get().max(1.);
                Styles::new().bg(rgba((86. * scrim.get() * (1. - pull * 0.6)).round() as u32))
            }))
            .child(
                column()
                    .w_full()
                    .h_full()
                    .child(outside())
                    .child(column().px(INSET).pb(INSET).shrink_0().child(surface)),
            )
            .child(super::notice::bubbles(&a, true));
        modal("Feint", presented)
            .autofocus(false)
            .reactive_style(move || {
                let (w, h) = viewport.get();
                Styles::new().size(w, h)
            })
            .max_w(440.)
            .max_h(680.)
            .p(0.)
            .border(0.)
            .rounded(0.)
            .bg(rgba(CLEAR))
            .on_event(move |e| {
                if matches!(
                    e.event,
                    InputEvent::KeyDown {
                        key: Key::Escape,
                        ..
                    }
                ) {
                    e.prevent_default();
                    e.stop_propagation();
                    dismiss_sheet(&escape);
                }
            })
            .on_dismiss(move || {
                dismiss_sheet(&dismiss);
            })
            .child(layers)
    })
}

// Only the handle owns the drag. The fields below keep their text-selection gestures.
fn grabber(a: &App, drag: Signal<f32>, height: Signal<f32>) -> View {
    let request = a.clone();
    let mut origin = None;
    row()
        .w_full()
        .h(21.)
        .items_center()
        .justify_center()
        .child(
            div()
                .size(36., 4.)
                .rounded(2.)
                .bg(rgba(0x0000003a))
                .pointer_events(false),
        )
        .on_event(move |e| match e.event {
            InputEvent::PointerDown {
                y,
                button: PointerButton::Primary,
                ..
            } => {
                origin = Some(y);
                e.capture_pointer();
            }
            InputEvent::PointerMove { y, .. } => {
                if let Some(start) = origin {
                    drag.set((y - start).clamp(0., height.get()));
                }
            }
            InputEvent::PointerUp { y, .. } => {
                if let Some(start) = origin.take() {
                    e.release_pointer();
                    if y - start > (height.get() * 0.28).min(88.) {
                        dismiss_sheet(&request);
                    }
                    drag.set(0.);
                }
            }
            InputEvent::PointerCancel => {
                origin = None;
                drag.set(0.);
            }
            _ => {}
        })
}

pub(crate) fn copy(text: &str) -> View {
    caption(text, 14., DIM)
        .line_height(20.)
        .text_wrap(true)
        .text_align(zgx::text_layout::TextAlign::Center)
}

pub(crate) fn intro(glyph: &str, heading: &str, description: &str) -> View {
    column()
        .w_full()
        .items_center()
        .child(art::sheet_emblem(glyph))
        .child(title(heading, 20.).pt(6.))
        .child(copy(description).w_full().pt(6.))
}

pub(crate) fn proceed() -> View {
    hit()
        .veil()
        .h(46.)
        .w_full()
        .rounded(23.)
        .bg(rgb(INK))
        .child(title("common.continue", 15.).text_color(rgb(0xffffff)))
}
fn sheet_form(d: &App, kind: Sheet, cx: &mut Context, handle: View) -> View {
    let loaded = d.settings.borrow().profile.current().is_some();
    let mut leading = div().size(38., 38.).pointer_events(false);

    let (panel, submit) = match kind {
        Sheet::Wallet => account::wallet::form(d, cx),
        Sheet::Details(section) => account::panel::form(d, section, cx),
        Sheet::Import => profiles::import_form(d, cx),
        Sheet::Identity | Sheet::Picture | Sheet::Password | Sheet::Pause => {
            account::form(d, kind, cx)
        }
        Sheet::Account => {
            let (pages, submit, button) = account::account_form(d, loaded, cx);
            leading = button;
            (pages, submit)
        }
        Sheet::Zapret => crate::connection::zapret::details(d, cx),
        Sheet::Tail => network::tail::form(d, cx),
        Sheet::RuleSets => crate::routing::sets::form(d, cx),
        Sheet::Remove(i) => profiles::remove(d, i),
        Sheet::DeleteServer(i) => profiles::delete_server(d, i),
        Sheet::Profile(i) => {
            let (p, s, b) = profiles::edit(d, i, cx);
            leading = b;
            (p, s)
        }
        Sheet::Server(i) => {
            let (p, s, b) = profiles::server(d, i, cx);
            leading = b;
            (p, s)
        }
        Sheet::Share(i) => {
            let (p, s, b) = profiles::share(d, i);
            leading = b;
            (p, s)
        }
    };
    let dismiss = d.clone();
    let close = tool("common.close", "close").on_click(move || {
        dismiss_sheet(&dismiss);
    });
    let busy = d.loading.clone();
    let cancel = d.clone();
    let waiting = d.loading.clone();
    let pending = move || {
        matches!(
            (kind, waiting.get()),
            (Sheet::Account, Some(crate::app::Activity::Login))
                | (
                    Sheet::Identity
                        | Sheet::Picture
                        | Sheet::Password
                        | Sheet::Wallet
                        | Sheet::Details(_)
                        | Sheet::Pause,
                    Some(crate::app::Activity::Account)
                )
                | (Sheet::Import, Some(crate::app::Activity::Import))
        )
    };
    let alpha = spring(cx, if pending() { 1. } else { 0. }, 21., move || {
        if pending() { 1. } else { 0. }
    });
    let fade = alpha.clone();
    let visible = alpha.clone();
    let top = row()
        .w_full()
        .items_center()
        .px(14.)
        .child(leading)
        .child(space())
        .child(close);
    column()
        .w_full()
        .pb(18.)
        .child(handle)
        .child(
            overlay()
                .w_full()
                .child(panel)
                .child(column().h(38.).child(top)),
        )
        .child(
            column()
                .w_full()
                .px(18.)
                .pt(if kind == Sheet::Account { 2. } else { 12. })
                .child(
                    overlay()
                        .w_full()
                        .child(
                            column()
                                .w_full()
                                .reactive_style(move || {
                                    let t = fade.get();
                                    Styles::new().opacity(1. - t).filter_blur(4. * t)
                                })
                                .child(submit.disabled_when(move || {
                                    matches!(
                                        (kind, busy.get()),
                                        (Sheet::Account, Some(crate::app::Activity::Login))
                                            | (
                                                Sheet::Identity
                                                    | Sheet::Picture
                                                    | Sheet::Password
                                                    | Sheet::Wallet
                                                    | Sheet::Details(_)
                                                    | Sheet::Pause,
                                                Some(crate::app::Activity::Account)
                                            )
                                            | (Sheet::Import, Some(crate::app::Activity::Import))
                                    )
                                })),
                        )
                        .child(switch_or_none(
                            move || visible.get() > 0.01,
                            move |running, _| {
                                let a = cancel.clone();
                                let level = alpha.clone();
                                let enabled = alpha.clone();
                                running.then(|| {
                                    column()
                                        .w_full()
                                        .reactive_style(move || {
                                            let t = level.get();
                                            Styles::new().opacity(t).filter_blur(4. * (1. - t))
                                        })
                                        .child(
                                            action("common.cancel", "close", true)
                                                .h(46.)
                                                .w_full()
                                                .pointer_events_when(move || enabled.get() > 0.5)
                                                .on_click(move || a.cancel_load()),
                                        )
                                })
                            },
                        )),
                ),
        )
}
