use super::Section;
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
                    .label(crate::i18n::t("account.title"))
                    .child(portrait(member, 34.))
                    .on_click(move || desk.goto(Scene::Member))
            } else {
                tool("account.title", "user").on_click(move || desk.open(Sheet::Account))
            }
        },
    )
}

fn status(m: &Member) -> &'static str {
    match m.me.status.reason.as_str() {
        "active" => "account.active",
        "frozen" => "account.paused",
        "blocked" => "account.blocked",
        "empty_balance" => "account.insufficient",
        "no_subscription" => "account.no_plan",
        _ => "account.title",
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
        move |_, cx| {
            let data = ui.member.borrow();
            let Some(m) = data.as_ref() else {
                return div().grow();
            };
            let edit = ui.clone();
            let subscriptions = ui.clone();
            let reload = ui.clone();
            let mut content = column()
                .w_full()
                .shrink_0()
                .pb(14.)
                .px(14.)
                .pt(3.)
                .gap(5.)
                .child(
                    row()
                        .items_center()
                        .gap(12.)
                        .px(6.)
                        .h(60.)
                        .child(
                            hit()
                                .size(56., 56.)
                                .rounded(33.)
                                .label(crate::i18n::t("avatar.title"))
                                .child(portrait(m, 56.))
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
                            tool("account.sync", "sync")
                                .disabled_when({
                                    let loading = ui.loading.clone();
                                    move || loading.get().is_some()
                                })
                                .on_click(move || reload.account_change(Change::Sync)),
                        ),
                )
                .child(
                    tile().p(8.).child(
                        row()
                            .items_center()
                            .gap(4.)
                            .child(metric(
                                "account.balance",
                                m.balance.clone().unwrap_or_else(|| "—".into()),
                            ))
                            .child(metric(
                                "account.traffic",
                                m.traffic
                                    .map(crate::connection::bytes)
                                    .unwrap_or_else(|| "—".into()),
                            ))
                            .child(
                                base_button()
                                    .grow()
                                    .w(0.)
                                    .rounded(12.)
                                    .label(crate::i18n::t("account.subscriptions"))
                                    .hover(|s| s.bg(rgba(0x00000008)))
                                    .child(metric(
                                        "account.subscriptions",
                                        m.urls
                                            .as_ref()
                                            .map(|u| u.len().to_string())
                                            .unwrap_or_else(|| "—".into()),
                                    ))
                                    .on_click(move || {
                                        subscriptions.open(Sheet::Details(Section::Plans))
                                    }),
                            ),
                    ),
                );
            let (password, password_hint) = if m.me.password_set == Some(false) {
                ("password.create", "account.create_password_summary")
            } else {
                ("account.change_password", "account.password_summary")
            };
            for (page_id, glyph, label, hint) in [
                (
                    Sheet::Identity,
                    "user",
                    "account.details",
                    "account.details_summary",
                ),
                (
                    Sheet::Wallet,
                    "plus",
                    "wallet.title",
                    "account.wallet_summary",
                ),
                (
                    Sheet::Details(Section::Sessions),
                    "desktop",
                    "session.title",
                    "account.sessions_summary",
                ),
                (
                    Sheet::Details(Section::History(7)),
                    "pulse",
                    "account.traffic",
                    "account.traffic_summary",
                ),
                (
                    Sheet::Details(Section::Invites),
                    "share",
                    "invite.title",
                    "account.invites_summary",
                ),
                (Sheet::Password, "password", password, password_hint),
            ] {
                let desk = ui.clone();
                content = content.child(navigation_row(glyph, label, hint, move || {
                    desk.open(page_id)
                }));
            }
            let page = column().grow().h(0.).child(
                scroll(cx.state(0.))
                    .grow()
                    .w_full()
                    .h(0.)
                    .overscroll_contain()
                    .child(content),
            );
            let mut actions = column().px(14.).gap(5.);
            if !m.me.blocked {
                let desk = ui.clone();
                let label = if m.me.frozen {
                    "account.resume"
                } else {
                    "account.pause"
                };
                actions = actions.child(
                    action(label, "shield", true)
                        .h(42.)
                        .on_click(move || desk.open(Sheet::Pause)),
                );
            }
            let logout = ui.clone();
            page.child(
                actions.child(
                    action("account.sign_out", "", false)
                        .h(42.)
                        .on_click(move || {
                            logout.logout();
                            logout.note.set("account.logout_hint".into());
                        }),
                ),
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
            if new.is_empty() && field == "email" {
                fields.insert(field.to_owned(), Value::Null);
                continue;
            }
            if new.is_empty() {
                return Err("account.contacts_required");
            }
            fields.insert(field.to_string(), Value::String(new.to_owned()));
        }
    }
    if fields.is_empty() {
        return Err("account.unchanged");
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
            let mut fields = panel.child(intro("user", "account.details", "account.details_hint"));
            for (name, value) in ["account.nickname", "account.email", "account.phone"]
                .into_iter()
                .zip(values.clone())
            {
                fields = fields.child(input(name, name, value, false));
            }
            (
                fields,
                submit("common.save").on_click(move || {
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
                .child(title("avatar.title", 20.))
                .child(crate::ui::sheet::copy("avatar.hint"))
                .child(
                    row()
                        .w_full()
                        .gap(6.)
                        .items_center()
                        .child(
                            input("avatar.title", "https://i.pinimg.com/…", url.clone(), false)
                                .grow()
                                .w(0.),
                        )
                        .child(tool("common.insert", "paste").on_click(move || {
                            if let Ok(text) = crate::desktop::clipboard::get_clipboard_string()
                                && text.len() <= 1024
                            {
                                paste.set(text.trim().to_owned());
                            }
                        })),
                );
            if m.avatar_url.is_some() {
                fields = fields.child(action("avatar.remove", "trash", false).w_full().on_click(
                    move || {
                        clear.set(String::new());
                    },
                ));
            }
            let old = m.avatar_url.clone();
            (
                fields,
                submit("common.save").on_click(move || {
                    let link = url.get().trim().to_owned();
                    let next = (!link.is_empty()).then_some(link);
                    if old == next {
                        ui.note.set("account.unchanged".into());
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
            let create = m.me.password_set == Some(false);
            let label = if create {
                "password.create"
            } else {
                "account.change_password"
            };
            let fields = panel
                .child(intro(
                    "password",
                    label,
                    if create {
                        "password.create_hint"
                    } else {
                        "password.hint"
                    },
                ))
                .child(if create {
                    input("password.username", "password.username", old.clone(), false)
                } else {
                    secret_field(a, None, "password.current", old.clone(), None)
                })
                .child(secret_field(a, None, "password.new", new.clone(), None))
                .child(secret_field(
                    a,
                    None,
                    "password.confirm",
                    confirm.clone(),
                    None,
                ));
            (
                fields,
                submit(label).on_click(move || {
                    let (current, password) = (old.get(), new.get());
                    if create && !(3..=64).contains(&current.trim().chars().count()) {
                        ui.note.set("password.create_hint".into());
                        return;
                    }
                    if !(8..=256).contains(&password.chars().count()) || current.is_empty() {
                        ui.note.set("password.length_error".into());
                        return;
                    }
                    if password != confirm.get() {
                        ui.note.set("password.mismatch".into());
                        return;
                    }
                    old.set(String::new());
                    new.set(String::new());
                    confirm.set(String::new());
                    ui.account_change(if create {
                        Change::CreatePassword(current.trim().into(), password)
                    } else {
                        Change::Password(current, password)
                    });
                }),
            )
        }
        Sheet::Pause => {
            let pause = !m.me.frozen;
            let (label, hint) = if pause {
                ("account.pause", "account.pause_hint")
            } else {
                ("account.resume", "account.resume_hint")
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
fn patch_only_clears_email_and_omits_unchanged_fields() {
    let old = ["Demo", "user@example.org", ""];
    let Change::Identity(value) =
        patch(old, ["New", "user@example.org", ""].map(String::from)).unwrap()
    else {
        panic!()
    };
    assert_eq!(value, serde_json::json!({"nickname":"New"}));
    let Change::Identity(clear) = patch(old, ["Demo", "", ""].map(String::from)).unwrap() else {
        panic!()
    };
    assert_eq!(clear, serde_json::json!({"email":null}));
    assert!(patch(["Demo", "", "123"], ["Demo", "", ""].map(String::from)).is_err());
    assert!(patch(old, old.map(String::from)).is_err());
}
