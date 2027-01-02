use super::prelude::*;
use crate::app::{App, Sheet};
use zgx::cursor::Cursor;
pub(crate) const INK: u32 = 0x111111;
pub(crate) const DIM: u32 = 0x555555;
pub(crate) const GAP: f32 = 8.;
pub(crate) const RADIUS: f32 = 22.;
pub(crate) const CLEAR: u32 = 0x00000000;

pub(crate) fn caption(t: impl Into<String>, size: f32, c: u32) -> View {
    raw_text(crate::i18n::t(&t.into()), size, c)
}
pub(crate) fn raw_text(t: impl Into<String>, size: f32, c: u32) -> View {
    text(t)
        .text_color(rgb(c))
        .text_size(size)
        .line_height(size + 6.)
        .font_weight(400)
}
pub(crate) fn title(t: impl Into<String>, size: f32) -> View {
    caption(t, size, INK).font_weight(600)
}
pub(crate) fn space() -> View {
    div().grow()
}
pub(crate) fn tile() -> View {
    column().veil().rounded(RADIUS)
}
pub(crate) fn hit() -> View {
    component(|cx| soft_control(cx, base_button()))
}
pub(crate) fn base_button() -> View {
    button()
        .p(0.)
        .gap(GAP)
        .border(0.)
        .rounded(RADIUS)
        .flex_row()
        .items_center()
        .justify_center()
        .bg(rgba(CLEAR))
        .cursor(Cursor::Pointer)
        .hover(|s| s)
        .focus(|s| s)
        .active(|s| s)
        .text_color(rgb(INK))
        .disabled_style(|s| s.opacity(0.45))
}
pub(crate) fn action(label: &str, glyph: &str, primary: bool) -> View {
    let fg = if primary { 0xffffff } else { INK };
    let mut button =
        hit()
            .h(42.)
            .px(13.)
            .veil()
            .bg(if primary { rgb(INK) } else { rgba(0xffffff99) });
    if !glyph.is_empty() {
        button = button.child(icon(glyph, fg, 17.))
    }
    button.child(caption(label, 14., fg).font_weight(400))
}
pub(crate) fn badge(name: &str, motion: Signal<f32>) -> View {
    let glyph = match name {
        "route" => art::route(motion),
        "net" => {
            icon(name, INK, 23.).reactive_style(move || Styles::new().rotate(0.32 * motion.get()))
        }
        _ => icon(name, INK, 23.)
            .reactive_style(move || Styles::new().scale(1. + 0.10 * motion.get())),
    };
    row()
        .size(44., 44.)
        .items_center()
        .justify_center()
        .child(glyph.pointer_events(false))
}

pub(crate) fn with_hover(build: impl FnOnce(Signal<f32>) -> View + 'static) -> View {
    component(move |cx| {
        let over = cx.state(false);
        let target = over.clone();
        let motion = spring(cx, 0., 8., move || if target.get() { 1. } else { 0. });
        build(motion).on_event(move |e| match e.event {
            InputEvent::PointerEnter | InputEvent::PointerDown { .. } => {
                over.set(true);
            }
            InputEvent::PointerLeave | InputEvent::PointerCancel => {
                over.set(false);
            }
            _ => {}
        })
    })
}
pub(crate) fn navigation_row(
    glyph: &'static str,
    name: &'static str,
    sub: &'static str,
    click: impl FnMut() + 'static,
) -> View {
    with_hover(move |motion| {
        hit()
            .h(47.)
            .px(13.)
            .gap(11.)
            .veil()
            .child(badge(glyph, motion))
            .child(
                column()
                    .grow()
                    .w(0.)
                    .gap(2.)
                    .child(title(name, 15.))
                    .child(caption(sub, 13., DIM).truncate()),
            )
            .child(icon("arrow", DIM, 16.))
            .on_click(click)
    })
}

pub(crate) fn entry(a: &App, label: &str, glyph: &str, p: Sheet, primary: bool) -> View {
    let d = a.clone();
    action(label, glyph, primary).on_click(move || d.open(p))
}
pub(crate) fn tool(label: &str, glyph: &str) -> View {
    let control = hit()
        .label(crate::i18n::t(label))
        .size(38., 38.)
        .rounded(19.)
        .veil();
    let symbol = icon(glyph, 0x181818, 20.);
    control.child(symbol)
}

pub(crate) fn pager(page: Signal<usize>, current: usize, last: usize) -> View {
    let arrow = |label: &str, glyph: &str, dest: usize| {
        let target = page.clone();
        component(|cx| menu_control(cx, base_button()))
            .size(36., 36.)
            .rounded(18.)
            .label(crate::i18n::t(label))
            .disabled(dest == current)
            .child(icon(glyph, INK, 17.).pointer_events(false))
            .on_click(move || {
                target.set(dest);
            })
    };
    row()
        .h(42.)
        .px(3.)
        .gap(3.)
        .items_center()
        .justify_center()
        .child(arrow(
            "common.previous_page",
            "left",
            current.saturating_sub(1),
        ))
        .child(raw_text(format!("{} / {}", current + 1, last + 1), 13., DIM).shrink_0())
        .child(arrow("common.next_page", "arrow", (current + 1).min(last)))
}

pub(crate) fn switch_position(cx: &mut Context, signal: Signal<bool>) -> Signal<f32> {
    let target = move || if signal.get() { 1. } else { 0. };
    spring(cx, target(), 15., target)
}

pub(crate) fn toggle(value: Signal<bool>) -> View {
    component(move |cx| {
        let position = switch_position(cx, value);
        let shade = position.clone();
        row()
            .size(46., 26.)
            .rounded(13.)
            .p(4.)
            .reactive_style(move || {
                let grey = (170. - 153. * shade.get()).round() as u32;
                Styles::new().bg(rgb(grey * 0x010101))
            })
            .child(
                div()
                    .size(18., 18.)
                    .rounded(9.)
                    .bg(rgb(0xffffff))
                    .reactive_style(move || Styles::new().translate(20. * position.get(), 0.)),
            )
    })
}

pub(crate) fn mark(checked: bool) -> View {
    row()
        .size(17., 17.)
        .rounded(9.)
        .border(if checked { 5. } else { 1.5 })
        .border_color(rgb(if checked { INK } else { 0x747474 }))
        .items_center()
        .justify_center()
        .bg(if checked { rgb(0xffffff) } else { rgba(CLEAR) })
        .shrink_0()
        .pointer_events(false)
}
