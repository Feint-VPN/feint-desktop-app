#[cfg(windows)]
pub mod components;
#[cfg(unix)]
#[path = "bundled.rs"]
pub mod components;
pub(crate) mod experimental;
pub mod logs;
pub(crate) mod speed;
pub(crate) mod tail;
use crate::{
    app::{App, Scene, Sheet},
    ui::prelude::*,
};
fn setting(
    glyph: &'static str,
    name: &'static str,
    sub: String,
    click: impl FnMut() + 'static,
) -> View {
    with_hover(move |motion| {
        hit()
            .h(51.)
            .px(13.)
            .gap(11.)
            .veil()
            .child(badge(glyph, motion))
            .child(
                column()
                    .grow()
                    .w(0.)
                    .gap(2.)
                    .child(title(name, 15.))
                    .child(caption(sub, 13., DIM).truncate()),
            )
            .child(icon("arrow", DIM, 16.))
            .on_click(click)
    })
}

pub(crate) fn view(a: &App) -> View {
    let mut list = column().grow().gap(8.).px(14.).pt(6.);
    for (scene, glyph, label, hint) in [
        (
            Scene::Application,
            "desktop",
            "settings.application",
            if cfg!(windows) {
                "settings.application_hint"
            } else {
                "settings.general_hint"
            },
        ),
        (
            Scene::Connection,
            "sliders",
            "connection.title",
            if cfg!(windows) {
                "settings.connection_hint"
            } else {
                "settings.network_hint"
            },
        ),
        (
            Scene::Routing,
            "route",
            "routing.title",
            "settings.routing_hint",
        ),
        (
            Scene::Components,
            "layers",
            "components.title",
            if cfg!(windows) {
                "settings.components_hint"
            } else {
                "components.bundled"
            },
        ),
        (Scene::Speed, "pulse", "speed.title", "settings.speed_hint"),
        (Scene::Logs, "logs", "logs.title", "settings.logs_hint"),
        (
            Scene::Experiments,
            "settings",
            "settings.experimental",
            "settings.experimental_hint",
        ),
    ] {
        let d = a.clone();
        list = list.child(setting(glyph, label, hint.into(), move || d.goto(scene)));
    }
    let d = a.clone();
    list.child(space()).child(
        row()
            .gap(8.)
            .child(
                action("servers.title", "folder", false)
                    .grow()
                    .on_click(move || {
                        if d.settings.borrow().profile.current().is_some() {
                            d.goto(Scene::Locations)
                        } else {
                            d.open(Sheet::Import)
                        }
                    }),
            )
            .child(entry(a, "common.import", "plus", Sheet::Import, false).grow()),
    )
}
