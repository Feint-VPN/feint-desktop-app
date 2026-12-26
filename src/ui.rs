//! Shared controls and the application shell.
pub(crate) mod art;
mod controls;
mod dropdown;
mod fields;
pub(crate) mod motion;
mod navigation;
pub(crate) mod notice;
pub(crate) mod progress;
pub(crate) mod sheet;
mod veil;
pub(crate) mod prelude {
    pub(crate) use super::{
        art::{self, icon},
        controls::*,
        dropdown::{Flyout, choice},
        fields::{input, secret_field},
        motion::{changing, morph},
        veil::{Veil, menu_control, soft_control, spring},
    };
    pub(crate) use zgx::{compose::prelude::*, input::InputEvent, reactive::Signal};
}
use crate::app::{App, Scene};
use prelude::*;

const CANVAS: u32 = 0xededed;
fn header(a: &App, window: zgx_desktop::WindowHandle) -> View {
    let mut bar = row()
        .window_drag()
        .on_event(|e| {
            // zgx interprets the second press on a draggable title as a zoom.
            if e.click_count() == 2 && matches!(e.event, InputEvent::PointerDown { .. }) {
                e.prevent_default();
            }
        })
        .items_center()
        .h(52.)
        .shrink_0()
        .px(13.)
        .pt(3.)
        .gap(7.);
    let app = a.clone();
    let ui = a.clone();
    let left = morph(
        move || (app.scene.get(), app.revision.get()),
        move |(page, _), _| {
            let a = &ui;
            let mut bar = row().gap(7.).items_center().h(38.);
            if page == Scene::Overview {
                bar = bar.child(
                    row()
                        .pl(4.)
                        .items_center()
                        .child(caption("feint", 29., INK).font_family("Bitcount Prop Single")),
                );
            } else {
                let name = match page {
                    Scene::Member => "account.title",
                    Scene::Locations => "servers.title",
                    Scene::Updates => "app_update.title",
                    Scene::Components => "components.title",
                    Scene::Experiments => "experiments.title",
                    Scene::Speed => "speed.title",
                    Scene::Logs => "logs.title",
                    Scene::Connection => "connection.title",
                    Scene::Network => "settings.title",
                    Scene::Application => "settings.application",
                    Scene::Routing => "routing.title",
                    Scene::Overview => unreachable!(),
                };
                let d = a.clone();
                bar = bar.child(tool("common.back", "left").on_click(move || {
                    d.goto(
                        if matches!(
                            page,
                            Scene::Routing
                                | Scene::Application
                                | Scene::Connection
                                | Scene::Updates
                                | Scene::Components
                                | Scene::Experiments
                                | Scene::Speed
                                | Scene::Logs
                        ) {
                            Scene::Network
                        } else {
                            Scene::Overview
                        },
                    )
                }));
                if page == Scene::Locations {
                    bar = bar.child(crate::profiles::picker(a));
                } else {
                    bar = bar.child(title(name, 17.).truncate());
                }
            }
            bar
        },
    );
    bar = bar.child(left);
    let close = a.clone();
    let watch = a.clone();
    let owner = a.clone();
    let loading = morph(
        move || {
            watch.loading.get().filter(|v| {
                (*v != crate::app::Activity::Refresh || watch.scene.get() != Scene::Locations)
                    && watch.sheet.get().is_none()
            })
        },
        move |kind, _| {
            let desk = owner.clone();
            kind.map_or_else(
                || div().size(0., 38.),
                |v| {
                    hit()
                        .veil()
                        .h(38.)
                        .rounded(19.)
                        .px(8.)
                        .gap(2.)
                        .label(crate::i18n::t("download.cancel"))
                        .child(progress::dots(v.label(), false).w(26.))
                        .child(icon("close", INK, 15.))
                        .on_click(move || desk.cancel_load())
                },
            )
        },
    );
    #[cfg(windows)]
    let minimize = crate::app::window::minimize;
    #[cfg(unix)]
    let minimize = {
        let handle = window.clone();
        move || handle.set_minimized(true)
    };
    bar.child(space())
        .child(loading)
        .child(tool("window.minimize", "minus").on_click(minimize))
        .child(tool("common.close", "close").on_click(move || {
            if crate::desktop::tray::hide_on_close(&close) {
                return;
            }
            window.close()
        }))
}

// The title bar and window buttons stay in place while the page stack moves.
pub fn root(a: App, window: zgx_desktop::WindowHandle, viewport: Signal<(f32, f32)>) -> View {
    let chrome = header(&a, window);
    let body = navigation::pages(&a, viewport.clone());
    overlay()
        .w_full()
        .h_full()
        .bg(rgb(CANVAS))
        .font_family("Segoe UI")
        .text_color(rgb(INK))
        .text_size(14.)
        .child(veil::ground())
        .child(column().w_full().h_full().child(chrome).child(body))
        .child(notice::bubbles(&a, false))
        .child(sheet::sheets(&a, viewport))
}
