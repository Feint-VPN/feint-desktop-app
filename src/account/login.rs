use super::api::{Credentials, Session};
use crate::{
    app::{Activity, App},
    profiles::load::Load,
    ui::{
        prelude::*,
        sheet::{intro, proceed},
    },
};
use std::time::{Duration, Instant};
use zgx::input::Key;

fn normalize_phone(raw: &str) -> Option<String> {
    let phone: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '(' | ')' | '-'))
        .collect();
    let digits = phone.strip_prefix('+')?;
    ((8..=15).contains(&digits.len())
        && !digits.starts_with('0')
        && digits.bytes().all(|b| b.is_ascii_digit()))
    .then_some(phone)
}

fn valid_code(code: &str) -> bool {
    code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit())
}

#[test]
fn telegram_input() {
    assert_eq!(
        normalize_phone(" +1 (202) 555-0123 ").as_deref(),
        Some("+12025550123")
    );
    for bad in [
        "12345678",
        "+012345678",
        "+12345",
        "+1234567890123456",
        "+1234x678",
    ] {
        assert!(normalize_phone(bad).is_none());
    }
    assert!(valid_code("001234"));
    for bad in ["12345", "1234567", "123 45", "12abcd"] {
        assert!(!valid_code(bad));
    }
}

#[derive(Clone)]
struct Form {
    telegram: Signal<bool>,
    reset: Signal<bool>,
    reset_code: Signal<String>,
    repeat: Signal<String>,
    second: Signal<bool>,
    user: Signal<String>,
    secret: Signal<String>,
    confirmation: Signal<Option<(String, String)>>,
    cooldown: Signal<u64>,
}

impl Form {
    fn wait_to_resend(&self, a: &App) {
        let delay = self.cooldown.clone();
        let start = Instant::now();
        delay.set(60);
        a.tasks.spawn(async move {
            loop {
                zgx::timer::sleep(Duration::from_secs(1)).await;
                let seconds = 60u64.saturating_sub(start.elapsed().as_secs());
                delay.set(seconds);
                if seconds == 0 {
                    break;
                }
            }
        });
    }

    fn send_code(&self, a: &App) {
        if a.loading.get().is_some() {
            return;
        }
        let Some(phone) = normalize_phone(&self.user.get()) else {
            a.note.set("login.invalid_phone".into());
            return;
        };
        if !self.second.get()
            && self.confirmation.with(|challenge| {
                challenge
                    .as_ref()
                    .is_some_and(|(number, _)| number == &phone)
            })
        {
            a.note.set(String::new());
            self.second.set(true);
            return;
        }
        if self.cooldown.get() > 0 {
            a.note.set("api.rate_limited".into());
            return;
        }
        let api = a.settings.borrow().experimental.api.clone();
        let form = self.clone();
        a.transfer_task(
            Activity::Login,
            async move {
                let session = Session::new(crate::network::experimental::endpoint(&api)?)?;
                session.request_code(&phone).await.map(|id| (phone, id))
            },
            move |app, result| match result {
                Ok(id) => {
                    form.secret.set(String::new());
                    form.confirmation.set(Some(id));
                    form.second.set(true);
                    form.wait_to_resend(app);
                }
                Err(reason) => {
                    if matches!(reason, "api.rate_limited" | "api.unavailable") {
                        form.wait_to_resend(app);
                    }
                    app.note.set(reason.into());
                }
            },
        );
    }

    fn advance(&self, a: &App) {
        if a.loading.get().is_some() {
            return;
        }
        if !self.second.get() {
            if self.telegram.get() {
                self.send_code(a);
            } else if self.user.get().trim().is_empty() {
                a.note.set("login.identifier_required".into());
            } else {
                a.note.set(String::new());
                self.second.set(true);
            }
            return;
        }
        let secret = self.secret.get();
        let login = if !self.reset_code.get().is_empty() {
            if !(8..=256).contains(&secret.chars().count()) {
                a.note.set("password.length_error".into());
                return;
            }
            if self.repeat.get() != secret {
                a.note.set("password.mismatch".into());
                return;
            }
            let Some((_, confirmation_id)) = self.confirmation.get() else {
                self.back(a);
                return;
            };
            let code = self.reset_code.get();
            self.repeat.set(String::new());
            self.reset_code.set(String::new());
            Credentials::Reset {
                confirmation_id,
                code,
                new_password: secret,
            }
        } else if self.telegram.get() {
            if !valid_code(secret.trim()) {
                a.note.set("login.code_length".into());
                return;
            }
            let Some((_, confirmation_id)) = self.confirmation.get() else {
                self.back(a);
                return;
            };
            if self.reset.get() {
                a.note.set(String::new());
                self.secret.set(String::new());
                self.reset_code.set(secret.trim().to_owned());
                return;
            }
            Credentials::Telegram {
                confirmation_id,
                code: secret.trim().to_owned(),
            }
        } else {
            if secret.is_empty() {
                a.note.set("login.password_required".into());
                return;
            }
            Credentials::Password {
                user: self.user.get(),
                password: secret,
            }
        };
        self.secret.set(String::new());
        let api = a.settings.borrow().experimental.api.clone();
        a.load(Load::Login(api, login));
    }

    fn back(&self, a: &App) {
        a.note.set(String::new());
        self.secret.set(String::new());
        if !self.reset_code.get().is_empty() {
            self.reset_code.set(String::new());
            self.repeat.set(String::new());
        } else if self.second.get() {
            self.second.set(false);
        } else {
            self.reset.set(false);
        }
    }
}
pub(crate) fn account_form(d: &App, loaded: bool, cx: &mut Context) -> (View, View, View) {
    let form = Form {
        telegram: cx.state(true),
        reset: cx.state(false),
        reset_code: cx.state(String::new()),
        repeat: cx.state(String::new()),
        second: cx.state(false),
        user: cx.state(String::new()),
        secret: cx.state(String::new()),
        confirmation: cx.state(None),
        cooldown: cx.state(0),
    };
    let ui = d.clone();
    let input = form.clone();
    let mode = form.telegram.clone();
    let content = morph(
        {
            let form = form.clone();
            move || {
                (
                    mode.get(),
                    form.reset.get(),
                    !form.reset_code.get().is_empty(),
                )
            }
        },
        move |(phone, _, setting), cx| {
            if setting {
                let form = input.clone();
                let a = ui.clone();
                return column()
                    .w_full()
                    .px(18.)
                    .pb(10.)
                    .gap(10.)
                    .child(intro("password", "password.reset", "password.hint"))
                    .child(secret_field(
                        &ui,
                        Some(Activity::Login),
                        "password.new",
                        input.secret.clone(),
                        None,
                    ))
                    .child(
                        secret_field(
                            &ui,
                            Some(Activity::Login),
                            "password.confirm",
                            input.repeat.clone(),
                            None,
                        )
                        .on_event(move |e| {
                            if matches!(
                                e.event,
                                InputEvent::KeyDown {
                                    key: Key::Enter,
                                    ..
                                }
                            ) {
                                e.prevent_default();
                                e.stop_propagation();
                                form.advance(&a);
                            }
                        }),
                    );
            }
            pages(&ui, &input, loaded, phone, cx)
        },
    );

    let show = form.clone();
    let state = form.clone();
    let ui = d.clone();
    let alternative = morph(
        move || {
            (
                show.telegram.get(),
                show.second.get(),
                show.reset.get(),
                !show.reset_code.get().is_empty(),
            )
        },
        move |(phone, second, reset, setting), _| {
            if setting || (reset && !second) {
                return div().h(0.);
            }
            let form = state.clone();
            let a = ui.clone();
            let busy = a.loading.clone();
            if phone && second {
                let time = form.cooldown.clone();
                let disabled = time.clone();
                return hit()
                    .veil()
                    .w_full()
                    .h(42.)
                    .disabled_when(move || busy.get().is_some() || disabled.get() > 0)
                    .child(resend_label(time))
                    .on_click(move || form.send_code(&a));
            }
            if !phone && second {
                return action("password.forgot", "password", false)
                    .w_full()
                    .disabled_when(move || busy.get().is_some())
                    .on_click(move || {
                        form.back(&a);
                        if normalize_phone(&form.user.get()).is_none() {
                            form.user.set(String::new());
                        }
                        form.reset.set(true);
                        form.telegram.set(true);
                    });
            }
            let label = if phone {
                "login.by_password"
            } else {
                "login.by_telegram"
            };
            action(label, if phone { "password" } else { "account" }, false)
                .w_full()
                .disabled_when(move || busy.get().is_some())
                .on_click(move || {
                    if a.loading.get().is_none() {
                        form.back(&a);
                        form.user.set(String::new());
                        form.telegram.set(!phone);
                    }
                })
        },
    );
    let ui = d.clone();
    let back = form.clone();
    let second = form.second.clone();
    let reset = form.reset.clone();
    let control = morph(
        move || second.get() || reset.get(),
        move |visible, _| {
            let a = ui.clone();
            let form = back.clone();
            if visible {
                tool("common.back", "left").on_click(move || {
                    if a.loading.get().is_none() {
                        form.back(&a);
                    }
                })
            } else {
                div().size(38., 38.)
            }
        },
    );
    let ui = d.clone();
    let panel = column()
        .w_full()
        .child(content)
        .child(column().px(18.).pb(8.).child(alternative));
    (
        panel,
        proceed().on_click(move || form.advance(&ui)),
        control,
    )
}

fn pages(d: &App, form: &Form, loaded: bool, phone: bool, cx: &mut Context) -> View {
    let destination = d.settings.borrow().experimental.api.clone();
    let warning = if destination.is_empty() {
        crate::i18n::t(if phone {
            "login.phone_hint"
        } else {
            "login.identifier_hint"
        })
    } else {
        format!("API · {destination}")
    };
    let progress = switch_position(cx, form.second.clone());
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

    let first = if form.reset.get() {
        intro("password", "password.reset", &warning)
    } else {
        intro("account", "account.sign_in", &warning)
    };
    let second = if phone {
        intro("password", "login.code_title", "login.code_hint")
    } else {
        intro(
            "password",
            "login.password_title",
            if loaded {
                "login.profile_hint"
            } else {
                "login.hint"
            },
        )
    };
    let busy = d.loading.clone();
    let field = input(
        if phone {
            "account.phone"
        } else {
            "login.title"
        },
        if phone {
            "login.phone_placeholder"
        } else {
            "login.identifier"
        },
        form.user.clone(),
        false,
    )
    .h(46.)
    .rounded(23.);
    let field = overlay()
        .w_full()
        .h(46.)
        .child(
            field
                .w_full()
                .disabled_when(move || busy.get() == Some(Activity::Login)),
        )
        .child(crate::ui::progress::field(
            d.loading.clone(),
            Activity::Login,
        ));
    for (second_page, intro, field) in [
        (false, first, field),
        (
            true,
            second,
            secret_field(
                d,
                Some(Activity::Login),
                if phone {
                    "login.code_label"
                } else {
                    "common.password"
                },
                form.secret.clone(),
                None,
            ),
        ),
    ] {
        let (position, w, active, disabled) = (
            progress.clone(),
            width.clone(),
            form.second.clone(),
            form.second.clone(),
        );
        let target = if second_page { 1. } else { 0. };
        let a = d.clone();
        let on_enter = form.clone();
        let ready = progress.clone();
        let runtime = cx.runtime();
        let enabled = form.second.clone();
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
                    on_enter.advance(&a);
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
    pages
}

fn resend_label(time: Signal<u64>) -> View {
    let countdown = time.clone();
    morph(
        move || time.get() > 0,
        move |waiting, _| {
            if !waiting {
                return caption("login.resend", 14., INK);
            }
            let template = crate::i18n::t("login.resend_in");
            let (prefix, suffix) = template.split_once("{seconds}").unwrap_or((&template, ""));
            let seconds = countdown.clone();
            row()
                .items_center()
                .child(caption(prefix, 14., INK))
                .child(crate::ui::motion::counter(
                    move || seconds.get().to_string(),
                    14.,
                    INK,
                ))
                .child(caption(suffix, 14., INK))
        },
    )
}
