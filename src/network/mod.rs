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
            "Приложение",
            if cfg!(windows) {
                "Запуск, трей и автоподключение"
            } else {
                "Язык и автоподключение"
            },
        ),
        (
            Scene::Connection,
            "sliders",
            "Подключение",
            if cfg!(windows) {
                "VPN, Kill Switch, Proxy и Zapret"
            } else {
                "VPN, Proxy и Tailscale"
            },
        ),
        (
            Scene::Routing,
            "route",
            "Маршрутизация",
            "Приложения, домены и LAN",
        ),
        (
            Scene::Components,
            "layers",
            "Компоненты",
            if cfg!(windows) {
                "Версии и обновления"
            } else {
                "Версии ядер"
            },
        ),
        (
            Scene::Speed,
            "pulse",
            "Тест скорости",
            "Задержка, загрузка и отдача",
        ),
        (
            Scene::Logs,
            "logs",
            "Журнал событий",
            "Подключения и ошибки",
        ),
        (
            Scene::Experiments,
            "settings",
            "Экспериментальные",
            "Перезапуск, пинг и адрес API",
        ),
    ] {
        let d = a.clone();
        list = list.child(setting(glyph, label, hint.into(), move || d.goto(scene)));
    }
    let d = a.clone();
    list.child(space()).child(
        row()
            .gap(8.)
            .child(action("Серверы", "folder", false).grow().on_click(move || {
                if d.settings.borrow().profile.current().is_some() {
                    d.goto(Scene::Locations)
                } else {
                    d.open(Sheet::Import)
                }
            }))
            .child(entry(a, "Импорт", "plus", Sheet::Import, false).grow()),
    )
}
