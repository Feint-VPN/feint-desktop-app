//! Swap only while the outgoing label is soft. A fast edit replaces the
//! pending target, so stale results never queue up behind the current query.
use super::prelude::*;

pub fn morph<K: Clone + PartialEq + 'static>(
    read: impl Fn() -> K + 'static,
    mut build: impl FnMut(K, &mut Context) -> View + 'static,
) -> View {
    component(move |cx| {
        let shown = cx.state(read());
        let target = shown.clone();
        let wanted = cx.state(shown.get());
        let requested = wanted.clone();
        cx.retain(cx.runtime().effect(move || {
            requested.set(read());
        }));
        let goal = wanted.clone();
        let phase = spring(cx, 0., 29., move || {
            if target.get() != goal.get() { 1. } else { 0. }
        });
        let t = phase.clone();
        let state = shown.clone();
        cx.retain(cx.runtime().effect(move || {
            if t.get() >= 0.76 && state.get() != wanted.get() {
                state.set(wanted.get());
            }
        }));
        switch(
            move || shown.get(),
            move |key, cx| {
                let v = phase.clone();
                build(key, cx).more_style(move |_, out| {
                    let k = (v.get() / 0.80).min(1.);
                    *out = Some(
                        out.take()
                            .unwrap_or_default()
                            .transform_origin(0.5, 0.5)
                            .scale_xy(1. - 0.045 * k, 1. - 0.105 * k)
                            .filter_blur(4.6 * k)
                            .opacity(1. - k * k),
                    );
                })
            },
        )
    })
}
pub fn changing(read: impl Fn() -> String + 'static, size: f32, color: u32) -> View {
    morph(read, move |s, _| caption(s, size, color))
}

// Keep the digit cells mounted through ticks, including a minute carry.
pub(crate) fn timer(stats: Signal<[String; 3]>) -> View {
    let mut line = row().items_center();
    // Grow the hours field only at 100 h, 1000 h, etc.
    for slot in (0..12).rev() {
        let read = stats.clone();
        line = line.child(morph(
            move || {
                read.with(|s| {
                    s[2].as_bytes()
                        .get(s[2].len().wrapping_sub(slot + 1))
                        .copied()
                })
            },
            |digit, _| {
                let Some(ch) = digit else {
                    return div().size(0., 0.);
                };
                caption((ch as char).to_string(), 13., 0xdcdcdc)
                    .font_family("Allerta Stencil")
                    .w(if ch == b':' { 5. } else { 8. })
                    .text_align(zgx::text_layout::TextAlign::Center)
            },
        ));
    }
    line
}

pub(crate) fn counter(read: impl Fn() -> String + 'static, size: f32, color: u32) -> View {
    component(move |cx| {
        // Compute and format each reading once, then animate only changed digits.
        let text = cx.state(read());
        let next = text.clone();
        cx.retain(cx.runtime().effect(move || {
            next.set(read());
        }));
        let mut line = row().items_center();
        for slot in (0..12).rev() {
            let source = text.clone();
            line = line.child(morph(
                move || source.with(|s| s.chars().rev().nth(slot)),
                move |ch, _| match ch {
                    None => div().size(0., 0.),
                    Some(' ') => div().size(3., 1.),
                    Some(c) => raw_text(c.to_string(), size, color),
                },
            ));
        }
        line
    })
}
