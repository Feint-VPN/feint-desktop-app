//! Light Hayo Veil for a monochrome backdrop. A single physical frame
//! clock drives each visible control and stops when the value settles.
use std::{cell::Cell, rc::Rc};
use zgx::{
    canvas::GradientStop,
    compose::prelude::*,
    reactive::Signal,
    scene::{BoxShadow, Transform},
};

pub(super) fn shadow(color: u32, x: f32, y: f32, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow {
        color: rgba(color),
        offset: Transform { x, y },
        blur_radius: blur,
        spread,
    }
}

pub fn ground() -> View {
    div()
        .bg_gradient(
            1.09,
            [
                GradientStop {
                    offset: 0.,
                    color: rgb(0xdadada),
                },
                GradientStop {
                    offset: 0.38,
                    color: rgb(0xf5f5f5),
                },
                GradientStop {
                    offset: 0.72,
                    color: rgb(0xe4e4e4),
                },
                GradientStop {
                    offset: 1.,
                    color: rgb(0xf3f3f3),
                },
            ],
        )
        .pointer_events(false)
}

pub trait Veil {
    fn veil(self) -> Self;
}
impl Veil for View {
    fn veil(self) -> Self {
        self.bg(rgba(0xffffff74))
            .border(0.)
            .shadows(depth(0.))
            .inset_shadows([
                shadow(0xffffffe6, 1., 1.3, 1., -0.7),
                shadow(0xffffffba, -1., -1., 1., -0.5),
                shadow(0xffffff80, 0., -3., 6., -2.),
            ])
    }
}

fn depth(amount: f32) -> [BoxShadow; 3] {
    [
        shadow(0x00000010, 0., 6., 11., -4.),
        shadow(0x0000000a, 0., 1.5, 2., -1.),
        shadow((24. * amount).round() as u32, 0., 3., 15., -2.),
    ]
}

// Keep layout and hit testing fixed. Keyboard focus survives pointer leave.
pub fn soft_control(cx: &mut Context, view: View) -> View {
    interaction(cx, view, |level| Styles::new().shadows(depth(level)))
}

// Editors keep the Veil highlights. Lighten the frosted fill on focus instead
// of giving the whole field the elevation of a floating button.
pub fn field(cx: &mut Context, view: View) -> View {
    interaction(cx, view.veil(), |level| {
        let alpha = (92. + 55. * level).round() as u32;
        Styles::new()
            .bg(rgba(0xffffff00 | alpha))
            .shadows([shadow((9. + 10. * level).round() as u32, 0., 2., 9., -3.)])
            .inset_shadows([
                shadow(0xffffffea, 0., 1.2, 1.3, -0.5),
                shadow(0xffffff8c, 0., -2., 5., -1.),
                shadow(0x0000000b, 0., 2., 5., -2.),
            ])
    })
}

pub(crate) fn menu_control(cx: &mut Context, view: View) -> View {
    interaction(cx, view, |level| {
        Styles::new().bg(rgba((18. * level).round() as u32))
    })
}

fn interaction(cx: &mut Context, view: View, material: fn(f32) -> Styles) -> View {
    use zgx::input::InputEvent;
    let hover = cx.state(false);
    let focus = cx.state(false);
    let pressed = cx.state(false);
    let down = pressed.clone();
    let compression = spring(cx, 0., 24., move || if down.get() { 1. } else { 0. });
    let over = hover.clone();
    let focused = focus.clone();
    let level = spring(cx, 0., 17., move || {
        if focused.get() {
            1.
        } else if over.get() {
            0.66
        } else {
            0.
        }
    });
    view.hover(|s| s)
        .focus(|s| s)
        .active(|s| s)
        .on_event(move |e| match e.event {
            InputEvent::PointerDown { .. } => {
                pressed.set(true);
            }
            InputEvent::PointerUp { .. } => {
                pressed.set(false);
            }
            InputEvent::PointerEnter => {
                hover.set(true);
            }
            InputEvent::PointerLeave | InputEvent::PointerCancel => {
                pressed.set(false);
                hover.set(false);
            }
            InputEvent::Focus => {
                focus.set(true);
            }
            InputEvent::Blur => {
                focus.set(false);
            }
            _ => {}
        })
        .reactive_style(move || {
            let k = compression.get();
            material(level.get())
                .transform_origin(0.5, 0.5)
                .scale_xy(1. - 0.018 * k, 1. - 0.045 * k)
        })
}

// Exact critically damped step. Changing target mid-flight keeps velocity.
// Avoid skipping the whole transition when rendering stalls or the window resumes.
const MAX_FRAME_SECONDS: f32 = 1. / 30.;
fn step(x: f32, v: f32, goal: f32, w: f32, dt: f32) -> (f32, f32) {
    let delta = x - goal;
    let c = v + w * delta;
    let decay = (-w * dt).exp();
    (goal + (delta + c * dt) * decay, (v - w * c * dt) * decay)
}
pub fn spring(
    cx: &mut Context,
    initial: f32,
    rate: f32,
    target: impl Fn() -> f32 + 'static,
) -> Signal<f32> {
    let output = cx.state(initial);
    let value = output.clone();
    let tasks = cx.tasks();
    let frames = cx.frames();
    let theme = zgx::theme::Themes::of(&cx.runtime());
    let goal = Rc::new(Cell::new(initial));
    let active = Rc::new(Cell::new(false));
    let watch = cx.runtime().effect(move || {
        let next = target();
        goal.set(next);
        if theme.system_preferences().reduced_motion {
            value.set(next);
            return;
        }
        let start = value.with_untracked(|x| *x);
        if start == next || active.replace(true) {
            return;
        }
        let preferences = theme.clone();
        let (goal, value, active, frames) =
            (goal.clone(), value.clone(), active.clone(), frames.clone());
        tasks.spawn(async move {
            let mut last = zgx::clock::now();
            let (mut x, mut v) = (start, 0.);
            loop {
                let now = frames.next().await.time;
                if preferences.system_preferences().reduced_motion {
                    active.set(false);
                    value.set(goal.get());
                    break;
                }
                let dt = now
                    .saturating_duration_since(last)
                    .as_secs_f32()
                    .min(MAX_FRAME_SECONDS);
                last = now;
                (x, v) = step(x, v, goal.get(), rate, dt);
                if (goal.get() - x).abs() < 0.001 && v.abs() < 0.01 {
                    active.set(false);
                    value.set(goal.get());
                    break;
                }
                value.set(x);
            }
        });
    });
    cx.retain(watch);
    output
}

#[test]
fn same_motion_at_different_refresh_rates() {
    for hz in [30, 60, 90, 120, 144, 180] {
        let (mut x, mut v) = (0., 0.);
        for _ in 0..hz / 2 {
            let prev = x;
            (x, v) = step(x, v, 1., 10., 1. / hz as f32);
            assert!((prev..=1.).contains(&x));
        }
        assert!((x - 0.95957).abs() < 0.0001);
        for _ in 0..hz {
            (x, v) = step(x, v, 0., 12., 1. / hz as f32);
        }
        assert!(x.abs() < 0.001);
    }
}

#[test]
fn reversing_a_press_preserves_velocity() {
    let (x, v) = step(0., 0., -2., 16., 0.05);
    let (next, speed) = step(x, v, 1., 16., 0.001);
    assert!(next < x && speed < 0.);
    let (settled, speed) = step(next, speed, 1., 16., 1.);
    assert!((settled - 1.).abs() < 0.001 && speed.abs() < 0.01);
}
