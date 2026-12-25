use super::api::{Change, Member};
use crate::{
    app::{App, Scene, Sheet},
    ui::{prelude::*, sheet::intro},
};
use serde_json::{Map, Value};

fn portrait(m: &Member, size: f32) -> View {
    let v = if let Some(pixels) = m.photo.clone() {
        zgx::compose::image("", pixels).size(size, size)
    } else {
        let initial =
            m.me.nickname
                .chars()
                .next()
                .unwrap_or('F')
                .to_uppercase()
                .to_string();
        row()
            .size(size, size)
            .items_center()
            .justify_center()
            .bg(rgb(INK))
            .child(raw_text(initial, size * 0.43, 0xffffff).font_weight(600))
    };
    row()
        .size(size, size)
        .rounded(size / 2.)
        .overflow_hidden()
        .pointer_events(false)
        .child(v)
}

pub fn footer(a: &App) -> View {
    let revision = a.member_revision.clone();
    let ui = a.clone();
    morph(
        move || revision.get(),
        move |_, _| {
            let desk = ui.clone();
            let data = ui.member.borrow();
            if let Some(member) = data.as_ref() {
                hit()
                    .size(38., 38.)
                    .veil()
                    .rounded(19.)
                    .label(crate::i18n::t("Аккаунт Feint"))
                    .child(portrait(member, 34.))
                    .on_click(move || desk.goto(Scene::Member))
            } else {
                tool("Аккаунт Feint", "user").on_click(move || desk.open(Sheet::Account))
            }
        },
    )
}

fn status(m: &Member) -> &'static str {
    match m.me.status.reason.as_str() {
        "active" => "Доступ активен",
        "frozen" => "Доступ на паузе",
        "blocked" => "Доступ заблокирован",
        "empty_balance" => "Недостаточно средств",
        "no_subscription" => "Нет подписки",
        _ => "Аккаунт Feint",
    }
}

fn metric(name: &str, value: String) -> View {
    column()
        .grow()
        .w(0.)
        .gap(3.)
        .items_center()
        .child(caption(name, 12., DIM))
        .child(raw_text(value, 14., INK).font_weight(600).truncate())
}

pub fn view(a: &App) -> View {
    let revision = a.member_revision.clone();
    let ui = a.clone();
    morph(
        move || revision.get(),
        move |_, _| {
            let data = ui.member.borrow();
            let Some(m) = data.as_ref() else {
                return div().grow();
            };
            let edit = ui.clone();
            let reload = ui.clone();
            let mut page = column()
                .grow()
                .px(14.)
                .pt(6.)
                .gap(8.)
                .child(
                    row()
                        .items_center()
                        .gap(12.)
                        .px(6.)
                        .h(76.)
                        .child(
                            hit()
                                .size(66., 66.)
                                .rounded(33.)
                                .label(crate::i18n::t("Аватар"))
                                .child(portrait(m, 66.))
                                .on_click(move || edit.open(Sheet::Picture)),
                        )
                        .child(
                            column()
                                .grow()
                                .w(0.)
                                .gap(3.)
                                .child(
                                    raw_text(m.me.nickname.clone(), 20., INK)
                                        .font_weight(600)
                                        .truncate(),
                                )
                                .child(caption(status(m), 13., DIM).truncate()),
                        )
                        .child(
                            tool("Обновить", "sync")
                                .on_click(move || reload.account_change(Change::Read)),
                        ),
                )
                .child(
                    tile().p(12.).child(
                        row()
                            .items_center()
                            .gap(4.)
                            .child(metric(
                                "Баланс",
                                m.balance.clone().unwrap_or_else(|| "—".into()),
                            ))
                            .child(metric(
                                "Трафик",
                                m.traffic
                                    .map(crate::connection::bytes)
                                    .unwrap_or_else(|| "—".into()),
                            ))
                            .child(metric(
                                "Подписки",
                                m.urls
                                    .as_ref()
                                    .map(|u| u.len().to_string())
                                    .unwrap_or_else(|| "—".into()),
                            )),
                    ),
                );
            for (page_id, icon_name, label) in [
                (Sheet::Identity, "user", "Личные данные"),
                (Sheet::Picture, "pencil", "Аватар"),
                (Sheet::Password, "password", "Сменить пароль"),
                (
                    Sheet::Pause,
                    "shield",
                    if m.me.frozen {
                        "Возобновить доступ"
                    } else {
                        "Приостановить доступ"
                    },
                ),
            ] {
                if page_id == Sheet::Pause && m.me.blocked {
                    continue;
                }
                let desk = ui.clone();
                page = page.child(
                    hit()
                        .veil()
                        .px(16.)
                        .h(44.)
                        .gap(12.)
                        .child(icon(icon_name, INK, 19.))
                        .child(title(label, 14.))
                        .child(space())
                        .child(icon("arrow", DIM, 15.))
                        .on_click(move || desk.open(page_id)),
                );
            }
            let sync = ui.clone();
            let logout = ui.clone();
            let pending = ui.loading.clone();
            page.child(space())
                .child(
                    action("Обновить подписки", "sync", true)
                        .h(44.)
                        .disabled_when(move || pending.get().is_some())
                        .on_click(move || sync.account_change(Change::Sync)),
                )
                .child(
                    action("Выйти из аккаунта", "", false)
                        .h(42.)
                        .on_click(move || {
                            logout.logout();
                            logout.note.set(
                                "После выхода загруженные профили останутся на устройстве.".into(),
                            );
                        }),
                )
        },
    )
}

fn patch(before: [&str; 3], after: [String; 3]) -> crate::profiles::feed::Result<Change> {
    let mut fields = Map::new();
    for ((field, old), new) in ["nickname", "email", "phone"]
        .into_iter()
        .zip(before)
        .zip(after)
    {
        let new = new.trim();
        if old != new {
            if new.is_empty() {
                return Err("Заполненные контакты нельзя очистить.");
            }
            fields.insert(field.to_string(), Value::String(new.to_owned()));
        }
    }
    if fields.is_empty() {
        return Err("Нет изменений.");
    }
    Ok(Change::Identity(Value::Object(fields)))
}

pub fn form(a: &App, kind: Sheet, cx: &mut Context) -> (View, View) {
    let data = a.member.borrow();
    let Some(m) = data.as_ref() else {
        return (div(), div());
    };
    let ui = a.clone();
    let panel = column().w_full().px(18.).gap(9.);
    let submit = |label: &str| action(label, "", true).w_full().h(46.);
    match kind {
        Sheet::Identity => {
            let old = [
                m.me.nickname.clone(),
                m.me.email.clone().unwrap_or_default(),
                m.me.phone.clone().unwrap_or_default(),
            ];
            let values = old.clone().map(|v| cx.state(v));
            let mut fields = panel.child(intro(
                "user",
                "Личные данные",
                "Ник, почта и телефон в аккаунте Feint.",
            ));
            for (name, value) in ["Ник", "Почта", "Телефон"].into_iter().zip(values.clone())
            {
                fields = fields.child(input(name, name, value, false));
            }
            (
                fields,
                submit("Сохранить").on_click(move || {
                    match patch(
                        old.each_ref().map(String::as_str),
                        values.each_ref().map(|v| v.get()),
                    ) {
                        Ok(change) => ui.account_change(change),
                        Err(msg) => ui.note.set(msg.into()),
                    }
                }),
            )
        }
        Sheet::Picture => {
            let url = cx.state(m.avatar_url.clone().unwrap_or_default());
            let clear = url.clone();
            let paste = url.clone();
            let mut fields = panel
                .items_center()
                .child(portrait(m, 76.))
                .child(title("Аватар", 20.))
                .child(crate::ui::sheet::copy(
                    "Вставьте прямую ссылку на изображение с i.pinimg.com.",
                ))
                .child(
                    row()
                        .w_full()
                        .gap(6.)
                        .items_center()
                        .child(
                            input("Аватар", "https://i.pinimg.com/…", url.clone(), false)
                                .grow()
                                .w(0.),
                        )
                        .child(tool("Вставить", "paste").on_click(move || {
                            if let Ok(text) = crate::desktop::clipboard::get_clipboard_string()
                                && text.len() <= 1024
                            {
                                paste.set(text.trim().to_owned());
                            }
                        })),
                );
            if m.avatar_url.is_some() {
                fields = fields.child(action("Убрать аватар", "trash", false).w_full().on_click(
                    move || {
                        clear.set(String::new());
                    },
                ));
            }
            let old = m.avatar_url.clone();
            (
                fields,
                submit("Сохранить").on_click(move || {
                    let link = url.get().trim().to_owned();
                    let next = (!link.is_empty()).then_some(link);
                    if old == next {
                        ui.note.set("Нет изменений.".into());
                        return;
                    }
                    ui.account_change(Change::Picture(next));
                }),
            )
        }
        Sheet::Password => {
            let old = cx.state(String::new());
            let new = cx.state(String::new());
            let confirm = cx.state(String::new());
            let fields = panel
                .child(intro(
                    "password",
                    "Сменить пароль",
                    "От 8 до 256 символов. На других устройствах понадобится войти снова.",
                ))
                .child(secret_field(a, None, "Текущий пароль", old.clone(), None))
                .child(secret_field(a, None, "Новый пароль", new.clone(), None))
                .child(secret_field(
                    a,
                    None,
                    "Повторите пароль",
                    confirm.clone(),
                    None,
                ));
            (
                fields,
                submit("Сменить пароль").on_click(move || {
                    let (current, password) = (old.get(), new.get());
                    if !(8..=256).contains(&password.chars().count()) || current.is_empty() {
                        ui.note.set("Проверьте длину пароля.".into());
                        return;
                    }
                    if password != confirm.get() {
                        ui.note.set("Пароли не совпадают.".into());
                        return;
                    }
                    old.set(String::new());
                    new.set(String::new());
                    confirm.set(String::new());
                    ui.account_change(Change::Password(current, password));
                }),
            )
        }
        Sheet::Pause => {
            let pause = !m.me.frozen;
            let (label, hint) = if pause {
                (
                    "Приостановить доступ",
                    "Это повлияет на все устройства аккаунта Feint.",
                )
            } else {
                (
                    "Возобновить доступ",
                    "Доступ и списания возобновятся по условиям подписки.",
                )
            };
            (
                panel.child(intro("shield", label, hint)),
                submit(label).on_click(move || ui.account_change(Change::Pause(pause))),
            )
        }
        _ => unreachable!(),
    }
}

#[test]
fn patch_does_not_clear_contacts_or_resend_unchanged_fields() {
    let old = ["Demo", "user@example.org", ""];
    let Change::Identity(value) =
        patch(old, ["New", "user@example.org", ""].map(String::from)).unwrap()
    else {
        panic!()
    };
    assert_eq!(value, serde_json::json!({"nickname":"New"}));
    assert!(patch(old, ["Demo", "", ""].map(String::from)).is_err());
    assert!(patch(old, old.map(String::from)).is_err());
}
