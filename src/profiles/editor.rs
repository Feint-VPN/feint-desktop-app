use super::{
    feed::{self, Profile},
    paste_button, transfer, valid_name,
};
use crate::{
    app::{App, Scene, Sheet},
    ui::{prelude::*, sheet::intro},
};

pub fn server(d: &App, index: Option<usize>, cx: &mut Context) -> (View, View, View) {
    let cfg = d.settings.borrow();
    let p = &cfg.profile;
    let Some(i) = index else { return manual(d, cx) };
    let Some(r) = p.routes.get(i) else {
        return (div(), div(), div());
    };
    let local = p.urls.is_empty();
    let name = cx.state(r.name().to_owned());
    let source = cx.state(String::new());
    let mut panel = column()
        .w_full()
        .px(18.)
        .gap(12.)
        .child(intro(
            "server",
            "Сервер",
            if local {
                "Чтобы заменить конфигурацию, вставьте новую ссылку."
            } else {
                "Название и избранное сохранятся при обновлении подписки."
            },
        ))
        .child(input("Название", "Название", name.clone(), false));
    if local {
        panel = panel.child(secret_field(
            d,
            None,
            "Новая ссылка",
            source.clone(),
            Some(paste_button(d, source.clone())),
        ));
    }
    let favorite = cx.state(r.favorite);
    let star = favorite.clone();
    let toggle = favorite.clone();
    let share = d.clone();
    panel = panel.child(
        row()
            .gap(8.)
            .child(
                hit()
                    .veil()
                    .grow()
                    .h(42.)
                    .child(morph(
                        move || star.get(),
                        |on, _| icon(if on { "favorite" } else { "star" }, INK, 18.),
                    ))
                    .child(caption("Избранное", 14., INK))
                    .on_click(move || {
                        toggle.set(!toggle.get());
                    }),
            )
            .child(
                action("Экспорт", "share", false)
                    .disabled(r.source.is_empty())
                    .on_click(move || share.open(Sheet::Share(i))),
            ),
    );
    let a = d.clone();
    let submit = action("Сохранить", "", true)
        .h(46.)
        .w_full()
        .on_click(move || {
            let text = name.get();
            if !valid_name(&text) {
                a.note.set("Введите название до 96 символов.".into());
                return;
            }
            let raw = source.get();
            let replacement = if raw.trim().is_empty() {
                None
            } else {
                let Ok(item) = feed::route(raw.trim()) else {
                    a.note.set("Проверьте ссылку сервера.".into());
                    return;
                };
                Some(item)
            };
            let changed = replacement.is_some();
            if a.save(|s| {
                let item = &mut s.profile.routes[i];
                if let Some(new) = replacement {
                    *item = new;
                }
                item.favorite = favorite.get();
                item.alias = if text.trim() == item.title {
                    String::new()
                } else {
                    text.trim().into()
                };
            }) && changed
            {
                a.latency.update(|values| values.retain(|(n, _)| *n != i));
            }
        });
    let del = d.clone();
    let leading = if local {
        tool("Удалить сервер", "trash").on_click(move || del.open(Sheet::DeleteServer(i)))
    } else {
        div().size(38., 38.)
    };
    (panel, submit, leading)
}

fn manual(d: &App, cx: &mut Context) -> (View, View, View) {
    let host = cx.state(String::new());
    let port = cx.state("443".to_string());
    let password = cx.state(String::new());
    let title = cx.state(String::new());
    let hy = cx.state(false);
    let toggle = hy.clone();
    let display = hy.clone();
    let panel = column()
        .w_full()
        .px(18.)
        .gap(10.)
        .child(intro(
            "server",
            "Новый сервер",
            "Создайте отдельный профиль с проверкой TLS по адресу сервера.",
        ))
        .child(
            hit()
                .veil()
                .h(44.)
                .px(14.)
                .child(caption("Протокол", 14., DIM))
                .child(space())
                .child(changing(
                    move || {
                        if display.get() {
                            "Hysteria2".to_owned()
                        } else {
                            "Trojan TLS".to_owned()
                        }
                    },
                    14.,
                    INK,
                ))
                .child(icon("sync", DIM, 16.))
                .on_click(move || {
                    toggle.set(!toggle.get());
                }),
        )
        .child(input("Название", "Название", title.clone(), false))
        .child(
            row()
                .gap(8.)
                .child(
                    input("Адрес", "Адрес сервера", host.clone(), false)
                        .w(0.)
                        .grow(),
                )
                .child(input("Порт", "Порт", port.clone(), false).w(86.)),
        )
        .child(secret_field(d, None, "Пароль", password.clone(), None));
    let a = d.clone();
    let back = d.clone();
    let submit =
        action("Создать", "", true)
            .w_full()
            .h(46.)
            .on_click(move || {
                match manual_profile(
                    hy.get(),
                    &title.get(),
                    &host.get(),
                    &port.get(),
                    &password.get(),
                ) {
                    Ok(p) => a.install(p),
                    Err(msg) => {
                        a.note.set(msg.into());
                    }
                }
            });
    (
        panel,
        submit,
        tool("Назад", "left").on_click(move || back.open(Sheet::Import)),
    )
}
fn manual_profile(
    hy: bool,
    name: &str,
    host: &str,
    port: &str,
    password: &str,
) -> feed::Result<Profile> {
    if !valid_name(name) || password.is_empty() {
        return Err("Укажите название и пароль сервера.");
    }
    let host = host.trim();
    if host.contains(['@', '/', '?', '#', '\\', ' ']) || host.is_empty() {
        return Err("Проверьте адрес сервера.");
    }
    let host = url::Host::parse(host).map_err(|_| "Проверьте адрес сервера.")?;
    let port = port
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|v| *v != 0)
        .ok_or("Порт должен быть от 1 до 65535.")?;
    let protocol = if hy { "hy2" } else { "trojan" };
    let encode = |s: &str| {
        percent_encoding::utf8_percent_encode(s, percent_encoding::NON_ALPHANUMERIC).to_string()
    };
    let link = format!(
        "{protocol}://{}@{host}:{port}#{}",
        encode(password),
        encode(name.trim())
    );
    Profile::parse(&link)
}
pub fn delete_server(d: &App, i: usize) -> (View, View) {
    let last = d.settings.borrow().profile.routes.len() == 1;
    let panel = column().px(18.).child(intro(
        "trash",
        "Удалить сервер?",
        if last {
            "Это последний сервер. Локальный профиль тоже будет удалён."
        } else {
            "Сервер исчезнет из профиля на этом компьютере."
        },
    ));
    let back = d.clone();
    let a = d.clone();
    let submit = row()
        .gap(GAP)
        .child(
            action("Отмена", "", false)
                .grow()
                .on_click(move || back.open(Sheet::Server(Some(i)))),
        )
        .child(action("Удалить", "", true).grow().on_click(move || {
            if a.save(|s| {
                if last {
                    s.remove_profile(0)
                } else {
                    let p = &mut s.profile;
                    p.routes.remove(i);
                    if p.selected > i || p.selected == p.routes.len() {
                        p.selected -= 1;
                    }
                }
            }) {
                a.reset_list();
                if last {
                    a.goto(if a.settings.borrow().profile.current().is_some() {
                        Scene::Locations
                    } else {
                        Scene::Overview
                    });
                }
            }
        }));
    (panel, submit)
}
pub fn share(d: &App, i: usize) -> (View, View, View) {
    let cfg = d.settings.borrow();
    let Some(r) = cfg.profile.routes.get(i) else {
        return (div(), div(), div());
    };
    let text = r.source.clone();
    let qr = transfer::qr(&text);
    let preview = match &qr {
        Ok(bitmap) => {
            let side = bitmap.width();
            let pixels = image::DynamicImage::ImageLuma8(bitmap.clone())
                .into_rgba8()
                .into_raw();
            let data = zgx::image::ImageData::new(side, side, pixels).expect("RGBA QR");
            zgx::compose::image("QR-код сервера", std::sync::Arc::new(data))
                .size(252., 252.)
                .rounded(21.)
        }
        Err(msg) => caption(*msg, 14., DIM).text_wrap(true).py(18.),
    };
    let panel = column()
        .px(18.)
        .items_center()
        .gap(10.)
        .child(title(r.name(), 17.).max_w(188.).truncate().py(8.))
        .child(preview)
        .child(crate::ui::sheet::copy("QR-код содержит ключ доступа."));
    let status = d.note.clone();
    let file = d.note.clone();
    let back = d.clone();
    let submit = row()
        .gap(GAP)
        .child(action("Ссылка", "copy", false).grow().on_click(move || {
            status.set(
                if crate::desktop::clipboard::set_clipboard_string(&text).is_ok() {
                    "Ссылка скопирована."
                } else {
                    "Буфер обмена недоступен."
                }
                .into(),
            );
        }))
        .child(
            action("Сохранить PNG", "import", true)
                .grow()
                .disabled(qr.is_err())
                .on_click(move || {
                    if let Ok(bitmap) = &qr
                        && let Err(msg) = transfer::export(bitmap)
                    {
                        file.set(msg.into());
                    }
                }),
        );
    (
        panel,
        submit,
        tool("Назад", "left").on_click(move || {
            back.sheet.set(None);
            back.note.set(String::new());
        }),
    )
}
#[test]
fn manual_credentials_roundtrip() {
    let p = manual_profile(false, "Тест", "example.org", "443", "a#: @/%").unwrap();
    assert_eq!(p.routes[0].outbound["password"], "a#: @/%");
    assert_eq!(p.routes[0].title, "Тест");
    assert!(manual_profile(true, "Test", "bad.org@evil.org", "80", "p").is_err());
}
