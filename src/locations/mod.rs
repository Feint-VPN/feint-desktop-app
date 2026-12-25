pub(crate) mod flags;
mod list;
mod probes;
use crate::{
    app::{Activity, App, Scene, Sheet},
    ui::prelude::*,
};
pub(crate) use list::PAGE;
use list::visible;
pub(crate) fn view(a: &App) -> View {
    let refresh = a.clone();
    let owner = a.clone();
    let mut bar = row()
        .gap(8.)
        .items_center()
        .child(column().grow().w(0.).child(component(move |cx| {
            let reset = owner.search.clone();
            let typed = owner.search.clone();
            let query = owner.search.clone();
            let page = owner.page.clone();
            let focus = cx.state(false);
            let on = focus.clone();
            let glow = spring(cx, 0., 18., move || if on.get() { 1. } else { 0. });
            let show = spring(
                cx,
                if typed.get().is_empty() { 0. } else { 1. },
                20.,
                move || if typed.get().is_empty() { 0. } else { 1. },
            );
            let old = std::cell::RefCell::new(query.get());
            cx.retain(cx.runtime().effect(move || {
                let s = query.get();
                if *old.borrow() != s {
                    old.replace(s);
                    page.set(0);
                }
            }));
            let enabled = reset.clone();
            overlay()
                .h(42.)
                .w_full()
                .child(
                    input(
                        "common.search",
                        "common.search",
                        owner.search.clone(),
                        false,
                    )
                    .h(42.)
                    .pl(37.)
                    .pr(35.)
                    .on_event(move |e| match e.event {
                        InputEvent::Focus => {
                            focus.set(true);
                        }
                        InputEvent::Blur => {
                            focus.set(false);
                        }
                        _ => {}
                    }),
                )
                .child(
                    icon("search", DIM, 18.)
                        .absolute()
                        .left(12.)
                        .top(12.)
                        .pointer_events(false)
                        .reactive_style(move || {
                            Styles::new()
                                .scale(1. + 0.10 * glow.get())
                                .rotate(-0.15 * glow.get())
                        }),
                )
                .child(
                    base_button()
                        .absolute()
                        .top(6.)
                        .right(5.)
                        .size(30., 30.)
                        .rounded(15.)
                        .bg(rgba(0x0000000c))
                        .label(crate::i18n::t("common.clear_search"))
                        .child(icon("close", INK, 15.))
                        .pointer_events_when(move || !enabled.get().is_empty())
                        .on_click(move || {
                            reset.set(String::new());
                        })
                        .reactive_style(move || {
                            let k = show.get();
                            Styles::new()
                                .opacity(k)
                                .scale(0.7 + 0.3 * k)
                                .filter_blur(3. * (1. - k))
                        }),
                )
        })));
    let fav = a.favorites.clone();
    let toggle = fav.clone();
    let reset_page = a.page.clone();
    bar = bar.child(
        hit()
            .label(crate::i18n::t("servers.favorites_only"))
            .size(42., 42.)
            .rounded(21.)
            .veil()
            .child(morph(
                move || fav.get(),
                |on, _| icon(if on { "favorite" } else { "star" }, INK, 19.),
            ))
            .on_click(move || {
                toggle.set(!toggle.get());
                reset_page.set(0);
            }),
    );
    if !a.settings.borrow().profile.urls.is_empty() {
        let busy = a.loading.clone();
        let refresh_icon = morph(
            move || busy.get() == Some(Activity::Refresh),
            |running, _| {
                if running {
                    icon("close", INK, 19.)
                } else {
                    icon("sync", INK, 20.)
                }
            },
        );
        bar = bar.child(
            hit()
                .label(crate::i18n::t("profiles.refresh_or_cancel"))
                .size(42., 42.)
                .rounded(21.)
                .veil()
                .child(refresh_icon)
                .on_click(move || {
                    let urls = refresh.settings.borrow().profile.urls.clone();
                    if refresh.loading.get() == Some(Activity::Refresh) {
                        refresh.cancel_load()
                    } else {
                        refresh.load(crate::profiles::load::Load::Refresh(urls))
                    }
                }),
        );
    }
    let add = a.clone();
    bar = bar.child(
        tool("profiles.add", "plus")
            .size(42., 42.)
            .rounded(21.)
            .on_click(move || add.open(Sheet::Import)),
    );
    let watch = a.clone();
    let d = a.clone();
    let results = morph(
        move || (watch.search.get(), watch.page.get(), watch.favorites.get()),
        move |(q, requested, favorites), _| {
            let p = &d.settings.borrow().profile;
            let (count, indices) = visible(&p.routes, &q, requested, favorites);

            let mut list = column().gap(6.).grow();
            if count == 0 {
                list = list.child(
                    caption(
                        if favorites && q.is_empty() {
                            "servers.no_favorites"
                        } else {
                            "common.no_results"
                        },
                        15.,
                        DIM,
                    )
                    .py(10.),
                )
            }
            for i in indices {
                let r = &p.routes[i];
                let checked = i == p.selected;
                let name = r.name().to_owned();
                let latency = d.latency.clone();
                let current = d.diagnostics.ping.clone();
                let a = d.clone();
                let mut label = row().items_center().gap(4.);
                if let Some(flag) = flags::flag(r, 19.) {
                    label = label.child(flag);
                }
                if r.favorite {
                    label = label.child(icon("favorite", INK, 13.));
                }
                label = label.child(
                    raw_text(name, 15., INK)
                        .font_weight(600)
                        .w(0.)
                        .grow()
                        .truncate(),
                );
                let tap = hit()
                    .w_full()
                    .h(60.)
                    .veil()
                    .px(14.)
                    .pr(52.)
                    .gap(11.)
                    .bg(rgba(if checked { 0xffffffce } else { 0xffffff70 }))
                    .hover(|s| s.bg(rgba(0xfffffffa)))
                    .active(|s| s.bg(rgba(0xffffffaa)))
                    .child(mark(checked))
                    .child(
                        column().grow().w(0.).gap(1.).child(label).child(
                            caption(
                                format!(
                                    "{}  ·  {}",
                                    r.protocol,
                                    if r.xray() { "Xray" } else { "sing-box" }
                                ),
                                12.,
                                DIM,
                            )
                            .truncate(),
                        ),
                    )
                    .child(crate::ui::motion::counter(
                        move || {
                            if checked && let Some(ms) = current.get() {
                                return crate::network::speed::delay(ms);
                            }
                            latency.with(|v| match v.iter().find(|(idx, _)| *idx == i) {
                                Some((_, Some(ms))) => crate::network::speed::delay(*ms),
                                Some((_, None)) => crate::i18n::t("servers.no_response"),
                                None => String::new(),
                            })
                        },
                        12.,
                        DIM,
                    ))
                    .on_click(move || {
                        if a.save(|s| s.profile.selected = i) {
                            a.goto(Scene::Overview)
                        }
                    });
                let menu = actions(&d, i, r.favorite, p.urls.is_empty(), !r.source.is_empty());
                list = list.child(
                    overlay().w_full().h(60.).child(tap).child(
                        row()
                            .absolute()
                            .right(9.)
                            .top(11.)
                            .size(38., 38.)
                            .child(menu),
                    ),
                );
            }
            list
        },
    );
    let batch_app = a.clone();
    let batch_state = a.tests.clone();
    let pager = a.clone();
    let view = a.clone();
    let pages = morph(
        move || {
            let q = pager.search.get();
            let requested = pager.page.get();
            let favorites = pager.favorites.get();
            let (count, _) = visible(
                &pager.settings.borrow().profile.routes,
                &q,
                requested,
                favorites,
            );
            let last = count.saturating_sub(1) / PAGE;
            (requested.min(last), last)
        },
        move |(page, last), _| {
            let prev = view.page.clone();
            let next = view.page.clone();
            if last == 0 {
                div().size(0., 42.)
            } else {
                row()
                    .gap(6.)
                    .items_center()
                    .child(
                        tool("common.previous_page", "left")
                            .disabled(page == 0)
                            .on_click(move || {
                                prev.set(page.saturating_sub(1));
                            }),
                    )
                    .child(caption(format!("{} / {}", page + 1, last + 1), 13., DIM))
                    .child(
                        tool("common.next_page", "arrow")
                            .disabled(page == last)
                            .on_click(move || {
                                next.set(page + 1);
                            }),
                    )
            }
        },
    );
    let controls = row()
        .gap(6.)
        .items_center()
        .child(
            hit()
                .w(160.)
                .h(42.)
                .veil()
                .child(morph(
                    move || batch_state.get(),
                    |state, _| {
                        let name = state.map_or_else(
                            || "servers.test_all".to_string(),
                            |(n, total)| format!("{n} / {total}"),
                        );
                        row()
                            .items_center()
                            .gap(8.)
                            .pointer_events(false)
                            .child(icon(
                                if state.is_some() { "close" } else { "pulse" },
                                INK,
                                17.,
                            ))
                            .child(caption(name, 14., INK))
                    },
                ))
                .disabled(a.settings.borrow().profile.routes.is_empty())
                .on_click(move || batch_app.measure()),
        )
        .child(space())
        .child(pages);
    column()
        .grow()
        .gap(8.)
        .px(14.)
        .pt(6.)
        .child(bar)
        .child(results)
        .child(controls)
}

fn actions(a: &App, i: usize, starred: bool, local: bool, export: bool) -> View {
    let d = a.clone();
    component(move |cx| {
        let trigger = menu_control(cx, base_button())
            .size(38., 38.)
            .rounded(19.)
            .label(crate::i18n::t("servers.actions"))
            .child(icon("more", INK, 22.).pointer_events(false));
        let fav = d.clone();
        let edit = d.clone();
        let send = d.clone();
        let flyout = Flyout::new(cx);
        let holder = d.clone();
        let mut menu = column()
            .w_full()
            .gap(2.)
            .child(flyout.command(
                if starred {
                    "servers.unfavorite"
                } else {
                    "servers.favorite"
                },
                if starred { "favorite" } else { "star" },
                move || {
                    fav.save(|s| s.profile.routes[i].favorite = !starred);
                },
            ))
            .child(flyout.command(
                if local {
                    "common.edit"
                } else {
                    "common.rename"
                },
                "pencil",
                move || edit.open(Sheet::Server(Some(i))),
            ))
            .child(
                flyout
                    .command("common.export", "share", move || send.open(Sheet::Share(i)))
                    .disabled(!export),
            );
        if local {
            menu = menu.child(flyout.command("common.delete", "trash", move || {
                d.open(Sheet::DeleteServer(i))
            }));
        }
        flyout.render(cx, &holder, "servers.server", trigger, 224., menu)
    })
}
