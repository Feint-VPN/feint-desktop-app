mod editor;
pub(crate) mod feed;
mod install;
pub(crate) mod load;
use load::Load;
mod library;
pub(crate) mod transfer;
use crate::{
    app::{Activity, App, Scene, Sheet},
    ui::{
        prelude::*,
        sheet::{intro, proceed},
    },
};
pub(crate) use editor::{delete_server, server, share};

pub fn incoming() -> Option<String> {
    std::env::args_os()
        .nth(1)
        .and_then(|v| v.into_string().ok())
        .filter(|s| s.starts_with("feint://import/"))
}
pub(crate) fn import_form(d: &App, cx: &mut Context) -> (View, View) {
    let link = cx.state(d.incoming.borrow_mut().take().unwrap_or_default());
    let clipboard = paste_button(d, link.clone());
    let field = secret_field(
        d,
        Some(Activity::Import),
        "Ссылка или Base64",
        link.clone(),
        Some(clipboard),
    );
    let panel = column()
        .w_full()
        .px(18.)
        .gap(18.)
        .child(intro(
            "import",
            "Импорт профиля",
            "Вставьте ссылку, выберите файл подписки или изображение с QR-кодом.",
        ))
        .child(field)
        .child({
            let files = d.clone();
            let manual = d.clone();
            row()
                .gap(8.)
                .child(
                    action("Файл или QR", "folder", false)
                        .grow()
                        .on_click(move || {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_title(crate::i18n::t("Импорт профиля"))
                                .add_filter(
                                    "Подписка или QR-код",
                                    &["txt", "json", "conf", "png", "jpg", "jpeg"],
                                )
                                .pick_file()
                            {
                                files.load(Load::File(path));
                            }
                        }),
                )
                .child(
                    action("Вручную", "pencil", false)
                        .grow()
                        .on_click(move || manual.open(Sheet::Server(None))),
                )
        });
    let a = d.clone();
    let submit = proceed().on_click(move || {
        let raw = link.get();
        if raw.trim().is_empty() {
            a.note.set("Сначала вставьте ссылку.".into());
            return;
        }
        a.load(Load::Import(raw));
    });
    (panel, submit)
}

fn paste_button(d: &App, link: Signal<String>) -> View {
    let ui = d.clone();
    let paste = link;
    base_button()
        .label(crate::i18n::t("Вставить из буфера обмена"))
        .size(36., 36.)
        .rounded(18.)
        .hover(|s| s.bg(rgba(0x0000000c)))
        .active(|s| s.bg(rgba(0x00000018)))
        .focus(|s| s.bg(rgba(0x00000010)))
        .child(icon("paste", INK, 20.))
        .on_click(
            move || match crate::desktop::clipboard::get_clipboard_string() {
                Ok(s) if !s.trim().is_empty() && s.len() <= 2 * 1024 * 1024 => {
                    paste.set(s.trim().to_owned());
                    ui.note.set(String::new());
                }
                _ => {
                    ui.note.set("Скопируйте ссылку или подписку.".into());
                }
            },
        )
}

pub fn picker(a: &App) -> View {
    let desk = a.clone();
    component(move |cx| {
        let cfg = desk.settings.borrow();
        let menu = Flyout::new(cx);
        let actions = menu.clone();
        let state = desk.loading.clone();
        let trigger = hit()
            .label(crate::i18n::t("Профили"))
            .veil()
            .rounded(19.)
            .h(38.)
            .reactive_style(move || {
                Styles::new().w(
                    if matches!(state.get(), Some(Activity::Import | Activity::Login)) {
                        112.
                    } else {
                        162.
                    },
                )
            })
            .px(10.)
            .gap(6.)
            .child(icon("folder", INK, 17.))
            .child(title(cfg.profile.name(), 14.).grow().w(0.).truncate())
            .child(icon("chevron", DIM, 14.));
        let page = cx.state(0usize);
        let page_no = page.clone();
        let d = desk.clone();
        let list = morph(
            move || page_no.get(),
            move |n, _| {
                const SIZE: usize = 5;
                let cfg = d.settings.borrow();
                let last = cfg.profiles().count().saturating_sub(1) / SIZE;
                let mut rows = column().w_full().gap(2.);
                for (i, p) in cfg.profiles().enumerate().skip(n * SIZE).take(SIZE) {
                    let pick = d.clone();
                    let select = actions.clone();
                    let label = p.name();
                    rows = rows.child(
                        choice(&label)
                            .pressed_when(move || i == 0)
                            .child(mark(i == 0))
                            .child(
                                title(label, 14.)
                                    .grow()
                                    .w(0.)
                                    .truncate()
                                    .pointer_events(false),
                            )
                            .child(
                                caption(p.routes.len().to_string(), 12., DIM).pointer_events(false),
                            )
                            .on_click(move || {
                                let a = pick.clone();
                                select.choose(move || {
                                    if i != 0 && a.save(|s| s.select_profile(i)) {
                                        a.reset_list();
                                    }
                                });
                            }),
                    );
                }
                if last > 0 {
                    let prev = page.clone();
                    let next = page.clone();
                    rows = rows.child(
                        row()
                            .w_full()
                            .gap(6.)
                            .child(
                                choice("Назад")
                                    .w(0.)
                                    .grow()
                                    .disabled(n == 0)
                                    .child(icon("left", INK, 16.))
                                    .on_click(move || {
                                        prev.set(n.saturating_sub(1));
                                    }),
                            )
                            .child(
                                choice("Далее")
                                    .w(0.)
                                    .grow()
                                    .disabled(n >= last)
                                    .child(caption(format!("{} / {}", n + 1, last + 1), 13., INK))
                                    .child(icon("arrow", INK, 16.))
                                    .on_click(move || {
                                        next.set(n + 1);
                                    }),
                            ),
                    );
                }
                rows
            },
        );
        let owner = desk.clone();
        let add = desk.clone();
        let content = column()
            .w_full()
            .gap(2.)
            .child(list)
            .child(menu.command("Настроить профиль", "sliders", move || {
                owner.open(Sheet::Profile(0))
            }))
            .child(menu.command("Добавить профиль", "plus", move || {
                add.open(Sheet::Import)
            }));
        menu.render(cx, &desk, "Профили", trigger, 258., content)
    })
}

pub fn edit(d: &App, i: usize, cx: &mut Context) -> (View, View, View) {
    let cfg = d.settings.borrow();
    let Some(p) = cfg.profiles().nth(i) else {
        return (div(), div(), div());
    };
    let name = cx.state(p.name());
    let mut details =
        vec![crate::i18n::t("Серверов · {}").replace("{}", &p.routes.len().to_string())];
    if let Some(total) = p.usage.transferred {
        let used = crate::connection::bytes(total);
        details.push(p.usage.total.map_or(used.clone(), |limit| {
            crate::i18n::t("{used} из {}")
                .replace("{used}", &used)
                .replace("{}", &crate::connection::bytes(limit))
        }));
    }
    if let Some(end) = p.usage.expires {
        let now = library::now();
        details.push(if end <= now {
            crate::i18n::t("Подписка истекла")
        } else {
            crate::i18n::t("Осталось {} дн.")
                .replace("{}", &(end - now).div_ceil(86400).to_string())
        });
    }
    let auto = cx.state(p.automatic());
    let mut panel = column()
        .w_full()
        .px(18.)
        .gap(14.)
        .child(intro(
            "sliders",
            "Настройки профиля",
            &details.join("  ·  "),
        ))
        .child(input(
            "Название профиля",
            "Название профиля",
            name.clone(),
            false,
        ));
    if !p.urls.is_empty() {
        let text = auto.clone();
        let toggle = auto.clone();
        let hours = p.interval.unwrap_or(24);
        panel = panel.child(
            hit()
                .veil()
                .h(44.)
                .px(14.)
                .child(caption("Автообновление", 14., INK))
                .child(space())
                .child(changing(
                    move || {
                        if text.get() {
                            crate::i18n::t("Каждые {hours} ч")
                                .replace("{hours}", &hours.to_string())
                        } else {
                            "Выкл.".into()
                        }
                    },
                    14.,
                    DIM,
                ))
                .on_click(move || {
                    toggle.set(!toggle.get());
                }),
        );
    }
    let a = d.clone();
    let del = d.clone();
    let submit = action("Сохранить", "", true)
        .w_full()
        .h(46.)
        .on_click(move || {
            let text = name.get();
            if !valid_name(&text) {
                a.note.set("Введите название до 96 символов.".into());
                return;
            }
            a.save(|s| {
                let p = s.slot(i);
                if p.name() != text.trim() {
                    p.alias = text.trim().to_owned()
                }
                if p.automatic() != auto.get() {
                    p.auto = Some(auto.get())
                }
            });
        });
    (
        panel,
        submit,
        tool("Удалить профиль", "trash").on_click(move || del.open(Sheet::Remove(i))),
    )
}
fn valid_name(s: &str) -> bool {
    !s.trim().is_empty() && s.chars().count() <= 96 && !s.chars().any(char::is_control)
}
pub fn remove(d: &App, i: usize) -> (View, View) {
    let a = d.clone();
    let back = d.clone();
    let panel = column().px(18.).child(intro(
        "trash",
        "Удалить профиль?",
        "Серверы этого профиля исчезнут с компьютера. Остальные профили и правила сохранятся.",
    ));
    let submit = row()
        .gap(GAP)
        .child(
            action("Отмена", "", false)
                .grow()
                .on_click(move || back.open(Sheet::Profile(i))),
        )
        .child(action("Удалить", "", true).grow().on_click(move || {
            if a.save(|s| s.remove_profile(i)) {
                if i == 0 {
                    a.reset_list()
                }
                a.goto(if a.settings.borrow().profile.current().is_some() {
                    Scene::Locations
                } else {
                    Scene::Overview
                });
            }
        }));
    (panel, submit)
}
