#[cfg(windows)]
mod icons;
#[cfg(unix)]
#[path = "unix.rs"]
mod icons;
#[cfg(windows)]
mod programs;
#[cfg(unix)]
use icons as programs;
mod tokens;
pub use tokens::Tokens;
mod rules;
pub(crate) mod sets;
use crate::{app::App, ui::prelude::*};
pub(crate) use rules::Rules;
pub(crate) use sets::Set;
fn options(signal: Signal<bool>, first: &'static str, second: &'static str) -> View {
    component(move |cx| {
        let amount = switch_position(cx, signal.clone());
        let indicator = row()
            .pointer_events(false)
            .child(div().reactive_style(move || Styles::new().w_percent(50. * amount.get())))
            .child(
                div()
                    .w_percent(50.)
                    .rounded(21.)
                    .veil()
                    .bg(rgba(0xffffffef)),
            );
        let mut group = row();
        for (flag, name) in [(false, first), (true, second)] {
            let read = signal.clone();
            let write = signal.clone();
            group = group.child(
                base_button()
                    .hover(|s| s.bg(rgba(CLEAR)))
                    .active(|s| s.bg(rgba(CLEAR)))
                    .focus(|s| s.bg(rgba(CLEAR)))
                    .w(0.)
                    .grow()
                    .rounded(21.)
                    .child(title(name, 14.))
                    .pressed_when(move || read.get() == flag)
                    .on_click(move || {
                        write.set(flag);
                    }),
            );
        }
        overlay()
            .bg(rgba(0x00000010))
            .h(50.)
            .p(4.)
            .rounded(25.)
            .child(indicator)
            .child(group)
    })
}

pub(crate) fn view(a: &App) -> View {
    let only = a.only.clone();
    let domains = a.domains.clone();
    let apps = a.apps.clone();
    let lan = a.lan.clone();
    let d = a.clone();
    let selected = only.clone();
    let read = lan.clone();
    let set = lan.clone();
    column()
        .grow()
        .px(14.)
        .gap(7.)
        .child(
            tile()
                .p(9.)
                .gap(4.)
                .child(options(only.clone(), "Исключить", "Только список"))
                .child(morph(
                    move || selected.get(),
                    |active, _| {
                        caption(
                            {
                                if active {
                                    "Только указанные адреса и приложения будут использовать VPN."
                                } else {
                                    "Указанные адреса и приложения будут подключаться напрямую."
                                }
                            },
                            14.,
                            DIM,
                        )
                        .line_height(17.)
                        .h(34.)
                        .text_wrap(true)
                    },
                ))
                .child(title("Домены и поддомены", 14.))
                .child(domains.field(a, None))
                .child(title("Программы · только для туннеля", 14.))
                .child(programs::field(a)),
        )
        .child(
            hit()
                .px(18.)
                .h(46.)
                .rounded(RADIUS)
                .veil()
                .child(icon("net", INK, 20.))
                .pressed_when({
                    let lan = lan.clone();
                    move || lan.get()
                })
                .child(title("Локальная сеть напрямую", 15.))
                .child(space())
                .child(toggle(read))
                .on_click(move || {
                    set.update(|v| *v = !*v);
                }),
        )
        .child(sets::button(a))
        .child(space())
        .child(action("Сохранить", "tick", true).on_click(move || {
            if !domains.commit(&d.note) || !apps.commit(&d.note) {
                return;
            }
            let sets = d.rule_sets.get();
            match Rules::parse(only.get() && sets.is_empty(), &domains.raw(), &apps.raw()) {
                Ok(mut rules) => {
                    rules.only = only.get();
                    rules.sets = sets;
                    if d.save(|s| {
                        s.rules = rules;
                        s.bypass_lan = lan.get();
                    }) {
                        d.goto(crate::app::Scene::Network);
                    }
                }
                Err(e) => {
                    d.note.set(e.into());
                }
            }
        }))
}
