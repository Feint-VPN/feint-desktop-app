use crate::{app::App, i18n::Locale, ui::prelude::*};

pub(super) fn picker(a: &App, cx: &mut Context, selected: Signal<Locale>) -> View {
    let menu = Flyout::new(cx);
    let current = selected.clone();
    let trigger = hit()
        .veil()
        .h(56.)
        .w_full()
        .px(13.)
        .gap(8.)
        .label(crate::i18n::t("settings.language"))
        .child(icon("world", INK, 19.))
        .child(title("settings.language", 15.))
        .child(space())
        .child(changing(move || current.get().name().into(), 14., DIM))
        .child(icon("chevron", DIM, 16.));

    let mut list = column().w_full().gap(2.);
    for language in Locale::all() {
        let active = selected.clone();
        let checked = selected.clone();
        let write = selected.clone();
        let popup = menu.clone();
        list = list.child(
            choice(language.name())
                .pressed_when(move || active.get() == language)
                .child(morph(move || checked.get() == language, |on, _| mark(on)))
                .child(raw_text(language.name(), 14., INK))
                .on_click(move || {
                    let write = write.clone();
                    popup.choose(move || {
                        write.set(language);
                    });
                }),
        );
    }
    menu.render(cx, a, "settings.language", trigger, 204., list)
        .w_full()
}
