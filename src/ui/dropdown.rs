//! In-window menu. Keep the surface mounted during dismissal and dispatch
//! the choice only after the spring has returned to the source control.
use super::{prelude::*, veil::shadow};
use crate::app::App;
use std::{cell::RefCell, rc::Rc};
use zgx::input::Key;
type Action = Box<dyn FnOnce()>;
#[derive(Clone)]
pub struct Flyout {
    open: Signal<bool>,
    action: Rc<RefCell<Option<Action>>>,
}
pub fn choice(label: &str) -> View {
    component(|cx| super::veil::menu_control(cx, base_button()))
        .label(label)
        .justify_start()
        .w_full()
        .h(39.)
        .px(11.)
        .gap(10.)
        .rounded(19.5)
}
impl Flyout {
    pub fn new(cx: &mut Context) -> Self {
        Self {
            open: cx.state(false),
            action: Default::default(),
        }
    }
    pub fn choose(&self, action: impl FnOnce() + 'static) {
        if self.open.get() {
            self.action.replace(Some(Box::new(action)));
            self.open.set(false);
        }
    }
    pub fn command(&self, label: &str, glyph: &str, f: impl Fn() + 'static) -> View {
        let menu = self.clone();
        let f = Rc::new(f);
        choice(&crate::i18n::t(label))
            .child(icon(glyph, INK, 17.).pointer_events(false))
            .child(caption(label, 14., INK).pointer_events(false))
            .on_click(move || {
                let run = f.clone();
                menu.choose(move || run())
            })
    }
    pub fn render(
        self,
        cx: &mut Context,
        a: &App,
        label: &str,
        trigger: View,
        width: f32,
        content: View,
    ) -> View {
        let anchor = cx.state([0.; 4]);
        let write = anchor.clone();
        let bounds_rt = cx.runtime();
        let show = self.open.clone();
        let trigger = trigger
            .on_mount(move |node| {
                if let Some(bounds) = node.observe_bounds() {
                    node.retain(bounds_rt.effect(move || {
                        let r = bounds.get();
                        write.set([r.x, r.y, r.width, r.height]);
                    }));
                }
            })
            .on_click(move || {
                show.set(true);
            });
        let visible = cx.state(false);
        let mounted = visible.clone();
        let request = self.open.clone();
        let opened = self.open.clone();
        let t = spring(cx, 0., 18., move || if request.get() { 1. } else { 0. });
        let progress = t.clone();
        cx.retain(cx.runtime().effect(move || {
            if opened.get() {
                mounted.set(true);
            } else if progress.get() < 0.015 {
                mounted.set(false);
                if let Some(run) = self.action.take() {
                    run();
                }
            }
        }));
        let height = cx.state(0f32);
        let measured = height.clone();
        let rt = cx.runtime();
        let size = a.viewport.clone();
        let available = size.clone();
        let on = self.open.clone();
        let escape = self.open.clone();
        let outside = self.open.clone();
        let glass = t.clone();
        let shell = column()
            .w(width)
            .gap(2.)
            .p(6.)
            .veil()
            .blur(18.)
            .bg(rgba(0xfafafacb))
            .shadows([
                shadow(0x0000002a, 0., 12., 32., -6.),
                shadow(0x00000010, 0., 3., 9., -2.),
            ])
            .child(content.reactive_style(move || {
                let b = (1. - glass.get()).clamp(0., 1.);
                Styles::new()
                    .filter_blur(5. * b)
                    .opacity((1. - b * 1.35).max(0.))
            }))
            .pointer_events_when(move || on.get())
            .on_mount(move |node| {
                if let Some(sz) = node.observe_size() {
                    node.retain(rt.effect(move || {
                        let h = sz.get().1;
                        if h > 0. {
                            measured.set(h);
                        }
                    }));
                }
            })
            .absolute()
            .reactive_style(move || {
                let (w, h) = available.get();
                let [x, y, aw, ah] = anchor.get();
                let ph = height.get();
                let right = x + aw * 0.5 > w * 0.5;
                let top = y + ah + 5. + ph > h - 12. && y >= ph + 10.;
                let left =
                    if right { x + aw - width } else { x }.clamp(12., (w - width - 12.).max(12.));
                let y =
                    if top { y - ph - 5. } else { y + ah + 5. }.clamp(9., (h - ph - 9.).max(9.));
                let k = t.get().clamp(0., 1.);
                let f = 1. - k;
                Styles::new()
                    .left(left)
                    .top(y)
                    .rounded(25. + 12. * f)
                    .transform_origin(if right { 0.91 } else { 0.15 }, if top { 1. } else { 0. })
                    .scale_xy(1. - 0.21 * f * f, 1. - 0.54 * f)
                    .translate(0., if top { 10. * f } else { -10. * f })
                    .opacity(if ph > 0. { (k * 1.6).min(1.) } else { 0. })
            });
        let panel = modal(crate::i18n::t(label), visible)
            .autofocus(false)
            .p(0.)
            .border(0.)
            .rounded(0.)
            .bg(rgba(CLEAR))
            .max_w(440.)
            .max_h(680.)
            .shadows(Vec::<zgx::scene::BoxShadow>::new())
            .reactive_style(move || {
                let (w, h) = size.get();
                Styles::new().size(w, h)
            })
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
                    escape.set(false);
                }
            })
            .on_dismiss(move || {
                self.open.set(false);
            })
            .child(
                overlay()
                    .w_full()
                    .h_full()
                    .child(div().w_full().h_full().on_click(move || {
                        outside.set(false);
                    }))
                    .child(shell),
            );
        row().items_center().child(trigger).child(panel)
    }
}
