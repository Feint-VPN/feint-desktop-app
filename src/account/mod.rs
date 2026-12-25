pub(crate) mod api;
mod avatar;
mod state;
mod view;
use crate::{
    app::{Activity, App},
    profiles::load::Load,
    ui::{
        prelude::*,
        sheet::{intro, proceed},
    },
};
pub(crate) use view::{footer, form, view};

use zgx::input::Key;
pub(crate) fn account_form(d: &App, loaded: bool, cx: &mut Context) -> (View, View, View) {
    let destination = d.settings.borrow().experimental.api.clone();
    let warning = if destination.is_empty() {
        crate::i18n::t("login.identifier_hint")
    } else {
        format!("API · {destination}")
    };
    let user = cx.state(String::new());
    let pass = cx.state(String::new());
    let password = cx.state(false);
    let progress = switch_position(cx, password.clone());
    let width = cx.state(360.);
    let size = width.clone();
    let runtime = cx.runtime();
    let mut pages = overlay().w_full().overflow_hidden().on_mount(move |node| {
        if let Some(bounds) = node.observe_size() {
            node.retain(runtime.effect(move || {
                size.set(bounds.get().0);
            }));
        }
    });
    let a = d.clone();
    let advance = {
        let user = user.clone();
        let pass = pass.clone();
        let password = password.clone();
        move || {
            if a.loading.get().is_some() {
                return;
            }
            if !password.get() {
                if user.get().trim().is_empty() {
                    a.note.set("login.identifier_required".into());
                    return;
                }
                a.note.set(String::new());
                password.set(true);
            } else if pass.get().is_empty() {
                a.note.set("login.password_required".into());
            } else {
                let pw = pass.get();
                pass.set(String::new());
                a.load(Load::Login(
                    a.settings.borrow().experimental.api.clone(),
                    user.get(),
                    pw,
                ));
            }
        }
    };
    let first = intro("account", "account.sign_in", &warning);
    let second = intro(
        "password",
        "login.password_title",
        if loaded {
            "login.profile_hint"
        } else {
            "login.hint"
        },
    );
    for (second_page, intro, field) in [
        (
            false,
            first,
            input("login.title", "login.identifier", user.clone(), false)
                .h(46.)
                .rounded(23.),
        ),
        (
            true,
            second,
            secret_field(
                d,
                Some(Activity::Login),
                "common.password",
                pass.clone(),
                None,
            ),
        ),
    ] {
        let (position, w, active, disabled) = (
            progress.clone(),
            width.clone(),
            password.clone(),
            password.clone(),
        );
        let target = if second_page { 1. } else { 0. };
        let on_enter = advance.clone();
        let ready = progress.clone();
        let runtime = cx.runtime();
        let enabled = password.clone();
        let field = field
            .disabled_when(move || disabled.get() != second_page)
            .on_mount(move |node| {
                let editor = node.clone();
                let once = std::cell::Cell::new(false);
                node.retain(runtime.effect(move || {
                    let visible = (ready.get() - target).abs() < 0.1;
                    if visible && !once.replace(true) {
                        let focus = editor.clone();
                        editor.after_layout(move || {
                            focus.focus_with(false);
                        });
                    } else if !visible {
                        once.set(false);
                    }
                }));
            })
            .on_event(move |e| {
                if matches!(
                    e.event,
                    InputEvent::KeyDown {
                        key: Key::Enter,
                        ..
                    }
                ) && active.get() == second_page
                {
                    e.prevent_default();
                    e.stop_propagation();
                    on_enter();
                }
            });
        pages = pages.child(
            column()
                .px(18.)
                .pb(10.)
                .gap(18.)
                .pointer_events_when(move || enabled.get() == second_page)
                .child(intro)
                .child(field)
                .reactive_style(move || {
                    Styles::new().translate(w.get() * (target - position.get()), 0.)
                }),
        );
    }
    let ui = d.clone();
    let back_to_login = password.clone();
    let control = morph(
        move || password.get(),
        move |second, _| {
            let a = ui.clone();
            let pw = pass.clone();
            let back = back_to_login.clone();
            if second {
                tool("common.back", "left").on_click(move || {
                    if a.loading.get().is_none() {
                        a.note.set(String::new());
                        pw.set(String::new());
                        back.set(false);
                    }
                })
            } else {
                div().size(38., 38.)
            }
        },
    );
    (pages, proceed().on_click(advance), control)
}
