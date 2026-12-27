mod traffic;
use super::{
    api::{Change, EXPIRED},
    details::*,
};
use crate::{
    app::{Activity, App, Sheet},
    i18n::t,
    ui::{prelude::*, sheet::copy},
};
use std::rc::Rc;

#[derive(Clone, PartialEq)]
enum Step {
    List,
    Choose(usize, usize),
    Day(usize),
    EnterCode,
    Confirm(Operation, String),
}

#[derive(Clone, PartialEq)]
struct Page {
    section: Section,
    offset: usize,
    data: Option<Rc<Data>>,
    step: Step,
}
#[derive(Clone)]
struct Panel {
    app: App,
    page: Signal<Page>,
    code: Signal<String>,
}

impl Panel {
    fn fetch(&self, section: Section, offset: usize) {
        let Some(s) = self.app.member.borrow().as_ref().map(|m| m.session.clone()) else {
            return;
        };
        if self.app.loading.get().is_some()
            || !matches!(self.app.sheet.get(), Some(Sheet::Details(_)))
        {
            return;
        }
        let page = self.page.clone();
        self.app.transfer_task(
            Activity::Account,
            async move { s.details(section, offset).await },
            move |a, result| match result {
                Ok(data) => {
                    page.set(Page {
                        section,
                        offset,
                        data: Some(Rc::new(data)),
                        step: Step::List,
                    });
                }
                Err(err) => report(a, err),
            },
        );
    }

    fn submit(&self, op: Operation) {
        let Some(s) = self.app.member.borrow().as_ref().map(|m| m.session.clone()) else {
            return;
        };
        // A fading-out confirmation must not submit an old selection.
        if self.app.loading.get().is_some()
            || !matches!(self.app.sheet.get(), Some(Sheet::Details(_)))
            || !self
                .page
                .with(|p| matches!(&p.step,Step::Confirm(active,_) if active==&op))
        {
            return;
        }
        let plan = matches!(op, Operation::Plan(..));
        self.app.transfer_task(
            Activity::Account,
            async move { s.apply(&op).await },
            move |a, result| match result {
                Ok(true) => a.logout(),
                Ok(false) => {
                    a.sheet.set(None);
                    if plan {
                        a.account_change(Change::Read);
                    }
                    a.note.set("common.done".into());
                }
                Err(err) => report(a, err),
            },
        );
    }
    fn step(&self, step: Step) {
        if self.app.loading.get().is_some() {
            return;
        }
        self.app.note.set(String::new());
        self.page.update(|p| p.step = step);
    }

    fn bottom(&self, p: Page) -> View {
        let this = self.clone();
        let button = |key: &str| action(key, "", true).h(46.).w_full();
        if p.data.is_none() {
            return button("account.retry").on_click(move || this.fetch(p.section, 0));
        }
        let danger = |key: &str| {
            hit()
                .veil()
                .bg(rgb(0xc73535))
                .w_full()
                .h(46.)
                .child(caption(key, 14., 0xffffff).font_weight(600))
        };
        match p.step {
            Step::Confirm(op, _) => {
                let control = if matches!(
                    op,
                    Operation::Others | Operation::Revoke(..) | Operation::Device(_)
                ) {
                    danger(op.label())
                } else {
                    button(op.label())
                };
                control.on_click(move || this.submit(op.clone()))
            }
            Step::List if matches!(p.section, Section::Sessions | Section::Devices) => {
                danger("session.others").on_click(move || {
                    this.step(Step::Confirm(Operation::Others, t("session.others")))
                })
            }
            Step::List if matches!(p.data.as_deref(),Some(Data::Invites(inv)) if !inv.accepted) => {
                action("invite.have", "", false)
                    .w_full()
                    .h(46.)
                    .on_click(move || this.step(Step::EnterCode))
            }
            Step::EnterCode => button("common.continue").on_click(move || {
                let code = this.code.get().trim().to_owned();
                if !valid_invite(&code)
                    || this.page.with(
                        |p| matches!(p.data.as_deref(),Some(Data::Invites(inv)) if inv.code==code),
                    )
                {
                    this.app.note.set("invite.invalid".into());
                    return;
                }
                this.step(Step::Confirm(Operation::Invite(code.clone()), code));
            }),
            Step::Choose(..) | Step::Day(_) => {
                button("common.back").on_click(move || this.step(Step::List))
            }
            Step::List => div().h(0.),
        }
    }

    fn body(&self, p: Page) -> View {
        let view = column().w_full().gap(7.);
        if p.step == Step::EnterCode {
            let this = self.clone();
            return view
                .child(copy("invite.hint"))
                .child(input("invite.enter", "invite.enter", self.code.clone(), false).w_full())
                .child(
                    action("common.back", "left", false)
                        .w_full()
                        .on_click(move || this.step(Step::List)),
                );
        }
        let Some(data) = p.data.as_deref() else {
            let busy = self.app.loading.clone();
            return view.child(row().h(74.).items_center().justify_center().child(morph(
                move || busy.get() == Some(Activity::Account),
                move |waiting, _| {
                    if waiting {
                        crate::ui::progress::dots(p.section.title(), false)
                    } else {
                        icon("sync", INK, 30.)
                    }
                },
            )));
        };
        if let Step::Confirm(op, summary) = p.step {
            let this = self.clone();
            return view.child(copy(&summary)).child(copy(op.hint())).child(
                action("common.back", "left", false)
                    .w_full()
                    .on_click(move || this.step(Step::List)),
            );
        }
        match data {
            Data::Sessions(entries) => self.sessions(view, &p, entries),
            Data::History(entries, end) => self.history(view, &p, entries, *end),
            Data::Invites(inv) => self.invites(view, &p, inv),
            Data::Plans(subs, plans) => self.plans(view, &p, subs, plans),
        }
    }

    fn sessions(&self, mut view: View, p: &Page, entries: &[Login]) -> View {
        let section = p.section;
        let devices = section == Section::Devices;
        let mut seen = Vec::new();
        for s in entries.iter().take(PAGE) {
            if devices && seen.contains(&s.device_id) {
                continue;
            }
            seen.push(s.device_id.clone());
            let current = if devices {
                entries
                    .iter()
                    .any(|e| e.device_id == s.device_id && e.current)
            } else {
                s.current
            };
            let agent = s
                .user_agent
                .as_deref()
                .unwrap_or("—")
                .chars()
                .filter(|c| !c.is_control())
                .take(56)
                .collect::<String>();
            let agent = if agent.starts_with("Feint Desktop/") {
                let os = agent
                    .split_once('(')
                    .and_then(|(_, platform)| platform.split_whitespace().next());
                match os {
                    Some("windows") => "Feint · Windows".to_string(),
                    Some("macos") => "Feint · macOS".to_string(),
                    Some("linux") => "Feint · Linux".to_string(),
                    _ => agent,
                }
            } else {
                agent
            };
            let agent = if current {
                format!("{} · {agent}", t("session.current"))
            } else {
                agent
            };
            let when = s.last_refreshed_at.as_ref().or(s.created_at.as_ref());
            let time = when.map(|s| stamp(s)).unwrap_or_else(|| "—".into());
            let id = if devices { &s.device_id } else { &s.id };
            let info = format!("{time} UTC");
            let op = if devices {
                Operation::Device(id.clone())
            } else {
                Operation::Revoke(id.clone(), current)
            };
            let summary = if devices {
                format!("{agent}\n{info}")
            } else {
                format!(
                    "{agent}\n{info}\n{} {} UTC",
                    t("session.expires"),
                    stamp(&s.expires_at)
                )
            };
            let this = self.clone();
            view = view.child(
                item(&agent, &info)
                    .on_click(move || this.step(Step::Confirm(op.clone(), summary.clone()))),
            );
        }
        self.pages(view, p, entries.len() > PAGE)
    }

    fn invites(&self, mut view: View, p: &Page, inv: &Invites) -> View {
        let code = inv.code.clone();
        let a = self.app.clone();
        view = view
            .child(copy("invite.share_hint"))
            .child(
                hit()
                    .veil()
                    .h(43.)
                    .w_full()
                    .child(raw_text(code.clone(), 16., INK))
                    .child(icon("copy", INK, 17.))
                    .on_click(move || {
                        a.note.set(
                            if crate::desktop::clipboard::set_clipboard_string(&code).is_ok() {
                                "export.copied"
                            } else {
                                "clipboard.unavailable"
                            }
                            .into(),
                        );
                    }),
            )
            .child(copy(
                &t("invite.stats")
                    .replace("{total}", &inv.total.to_string())
                    .replace("{month}", &inv.last_30_days.to_string()),
            ));
        if !inv.joined_at.is_empty() {
            let mut list = tile().w_full().p(9.);
            for date in inv.joined_at.iter().take(PAGE) {
                list = list.child(
                    row()
                        .px(5.)
                        .child(caption("invite.joined", 12., DIM))
                        .child(space())
                        .child(raw_text(format!("{} UTC", stamp(date)), 12., INK)),
                );
            }
            view = view.child(list);
        }
        self.pages(view, p, inv.joined_at.len() > PAGE)
    }

    fn plans(
        &self,
        mut view: View,
        p: &Page,
        subs: &[Subscription],
        plans: &std::collections::BTreeMap<String, Plan>,
    ) -> View {
        let offset = p.offset;
        if let Step::Choose(i, start) = p.step {
            let sub = &subs[i];
            view = view.child(copy(&format!("#{} · {}", i + 1, sub.plan.label())));
            for (id, plan) in plans.iter().skip(start).take(PAGE) {
                let this = self.clone();
                let op = Operation::Plan(sub.id.clone(), id.clone());
                let label = plan.label();
                let summary = format!(
                    "#{} · {} · {}\n→ {id} · {label}",
                    i + 1,
                    sub.id.chars().take(8).collect::<String>(),
                    sub.plan.label()
                );
                let same = plan == &sub.plan;
                view = view.child(
                    item(id, &label)
                        .disabled_when(move || same)
                        .on_click(move || this.step(Step::Confirm(op.clone(), summary.clone()))),
                );
            }
            return self.pages(view, p, plans.len() > start + PAGE);
        }
        if subs.is_empty() {
            view = view.child(copy("account.no_subscriptions"));
        } else if plans.is_empty() {
            view = view.child(copy("plan.empty"));
        }
        for (i, s) in subs.iter().enumerate().skip(offset).take(PAGE) {
            let this = self.clone();
            let disabled = plans.is_empty();
            let info = format!("{} {} UTC", t("plan.charged"), stamp(&s.charged_at));
            view = view.child(
                item(
                    &format!(
                        "#{} · {} · {}",
                        i + 1,
                        s.id.chars().take(8).collect::<String>(),
                        s.plan.label()
                    ),
                    &info,
                )
                .disabled_when(move || disabled)
                .on_click(move || this.step(Step::Choose(i, 0))),
            );
        }
        view = self.pages(view, p, subs.len() > offset + PAGE);
        view
    }

    fn pages(&self, view: View, p: &Page, more: bool) -> View {
        let section = p.section;
        let offset = if let Step::Choose(_, start) = p.step {
            start
        } else {
            p.offset
        };
        if offset == 0 && !more {
            return view;
        }
        let nav = |label: &str, glyph: &str, to: usize, enabled: bool| {
            let this = self.clone();
            let step = p.step.clone();
            tool(label, glyph)
                .disabled_when(move || !enabled)
                .on_click(move || {
                    if let Step::Choose(i, _) = step {
                        this.step(Step::Choose(i, to));
                    } else if matches!(section, Section::History(_) | Section::Plans) {
                        this.page.update(|p| p.offset = to);
                    } else {
                        this.fetch(section, to);
                    }
                })
        };
        view.child(
            row()
                .w_full()
                .items_center()
                .justify_center()
                .gap(15.)
                .child(nav(
                    "common.previous_page",
                    "left",
                    offset.saturating_sub(PAGE),
                    offset > 0,
                ))
                .child(raw_text((offset / PAGE + 1).to_string(), 13., DIM))
                .child(nav("common.next_page", "arrow", offset + PAGE, more)),
        )
    }
}

fn report(a: &App, err: &str) {
    if err == EXPIRED {
        a.logout();
    }
    a.note.set(err.into());
}
fn stamp(value: &str) -> String {
    value.chars().take(16).collect::<String>().replace('T', " ")
}
fn item(name: &str, info: &str) -> View {
    hit()
        .veil()
        .w_full()
        .h(52.)
        .px(13.)
        .child(
            column()
                .grow()
                .w(0.)
                .child(raw_text(name, 14., INK).font_weight(600).truncate())
                .child(raw_text(info, 12., DIM).truncate()),
        )
        .child(icon("arrow", DIM, 14.))
}
impl Section {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::History(_) => "account.traffic",
            Self::Invites => "invite.title",
            Self::Sessions | Self::Devices => "session.access",
            Self::Plans => "account.subscriptions",
        }
    }
}
impl Operation {
    fn label(&self) -> &'static str {
        match self {
            Self::Revoke(..) => "session.revoke",
            Self::Device(_) => "session.device",
            Self::Others => "session.others",
            Self::Invite(_) => "invite.accept",
            Self::Plan(..) => "plan.change",
        }
    }
    fn hint(&self) -> &'static str {
        match self {
            Self::Device(_) => "session.device_hint",
            Self::Others => "session.others_hint",
            Self::Revoke(..) => "session.hint",
            Self::Invite(_) => "invite.hint",
            Self::Plan(..) => "plan.hint",
        }
    }
}
impl Plan {
    fn label(&self) -> String {
        let n = self.period_seconds;
        let (period, unit) = if n.is_multiple_of(86400) {
            (n / 86400, t("plan.days"))
        } else if n.is_multiple_of(3600) {
            (n / 3600, t("plan.hours"))
        } else {
            (n, t("plan.seconds"))
        };
        format!("{:.2} ₽ / {period} {unit}", self.price)
    }
}
pub(crate) fn form(a: &App, section: Section, cx: &mut Context) -> (View, View) {
    let page = cx.state(Page {
        section,
        offset: 0,
        data: None,
        step: Step::List,
    });
    let panel = Panel {
        app: a.clone(),
        page: page.clone(),
        code: cx.state(String::new()),
    };
    let body = panel.clone();
    let bottom = panel.clone();
    let state = page.clone();
    let busy = a.loading.clone();
    let mut content = column().w_full().px(18.).gap(7.).child(
        row()
            .h(38.)
            .items_center()
            .justify_center()
            .child(title(section.title(), 17.)),
    );
    let choices: &'static [(Section, &str)] = match section {
        Section::Sessions | Section::Devices => &[
            (Section::Sessions, "session.title"),
            (Section::Devices, "session.devices"),
        ],
        Section::History(_) => &[
            (Section::History(1), "history.day"),
            (Section::History(7), "history.week"),
            (Section::History(31), "history.month"),
        ],
        _ => &[],
    };
    if !choices.is_empty() {
        let watch = page.clone();
        let tabs = panel.clone();
        content = content.child(morph(
            move || watch.with(|p| p.step == Step::List),
            move |visible, _| {
                if !visible {
                    return div().h(0.);
                }
                let read = tabs.page.clone();
                let this = tabs.clone();
                super::tabs(
                    choices.iter().map(|x| x.1).collect(),
                    move || {
                        read.with(|p| {
                            choices
                                .iter()
                                .position(|v| v.0 == p.section)
                                .unwrap_or_default()
                        })
                    },
                    move |i| {
                        if this
                            .page
                            .with(|p| p.section != choices[i].0 && p.step == Step::List)
                        {
                            this.fetch(choices[i].0, 0);
                        }
                    },
                )
            },
        ));
    }
    (
        content.on_mount(move |_| panel.fetch(section, 0)).child(
            morph(move || state.get(), move |p, _| body.body(p))
                .pointer_events_when(move || busy.get().is_none()),
        ),
        morph(move || page.get(), move |p, _| bottom.bottom(p)),
    )
}
