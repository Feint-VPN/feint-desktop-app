//! Keep only the two pages involved in the current spring transition.
use super::prelude::*;
use crate::{
    app::{App, Scene},
    connection, locations, network, routing,
};

fn depth(page: Scene) -> usize {
    match page {
        Scene::Overview => 0,
        Scene::Member | Scene::Locations | Scene::Network => 1,
        Scene::Application
        | Scene::Routing
        | Scene::Connection
        | Scene::Updates
        | Scene::Components
        | Scene::Speed
        | Scene::Experiments
        | Scene::Logs => 2,
    }
}
fn page_view(a: &App, page: Scene, cx: &mut Context) -> View {
    let content = match page {
        Scene::Member => crate::account::view(a),
        Scene::Overview => connection::view(a, cx),
        Scene::Locations => locations::view(a),
        Scene::Updates => crate::updater::view(a, cx),
        Scene::Components => network::components::view(a),
        Scene::Speed => network::speed::view(a),
        Scene::Experiments => network::experimental::view(a, cx),
        Scene::Logs => network::logs::view(a, cx),
        Scene::Connection => crate::desktop::connection(a, cx),
        Scene::Routing => routing::view(a),
        Scene::Network => network::view(a),
        Scene::Application => crate::desktop::view(a, cx),
    };
    column()
        .w_full()
        .h_full()
        .pb(if page == Scene::Overview { 0. } else { 14. })
        .child(content)
}

// Offset is in viewport widths. Both edges share one spring, so their gap
// stays constant and reversing a navigation gesture preserves velocity.
fn pose(delta: f32, width: f32) -> (f32, f32) {
    let t = delta.abs().min(1.);
    (width * delta, 1. - 0.045 * t)
}
pub(super) fn pages(a: &App, viewport: Signal<(f32, f32)>) -> View {
    let desk = a.clone();
    component(move |cx| {
        let first = desk.scene.get();
        let pages = cx.state([Some(first), None]);
        let current = cx.state(0usize);
        let direction = cx.state(1f32);
        let goal = current.clone();
        let position = spring(cx, 0., 16., move || goal.get() as f32);
        let (slots, slot, way, travel, requested) = (
            pages.clone(),
            current.clone(),
            direction.clone(),
            position.clone(),
            desk.scene.clone(),
        );
        cx.retain(cx.runtime().effect(move || {
            let target = requested.get();
            let index = slot.get();
            let next = 1 - index;
            let mut shown = slots.get();
            let x = travel.get();
            if shown[index] != Some(target) {
                if shown[next] != Some(target) {
                    // Keep a quick reversal responsive. A third page waits for
                    // the departing slot to clear instead of replacing it mid-flight.
                    if shown[next].is_some() && (x - index as f32).abs() > 0.02 {
                        return;
                    }
                    let forward = depth(target) >= depth(shown[index].unwrap_or(Scene::Overview));
                    way.set(if forward == (next == 1) { 1. } else { -1. });
                    shown[next] = Some(target);
                    slots.set(shown);
                }
                slot.set(next);
            } else if x == index as f32 && shown[next].is_some() {
                shown[next] = None;
                slots.set(shown);
            }
        }));
        let mut stack = overlay().grow().h(0.).w_full().overflow_hidden();
        for index in 0..2 {
            let (slots, selected, travel, way, size) = (
                pages.clone(),
                current.clone(),
                position.clone(),
                direction.clone(),
                viewport.clone(),
            );
            let owner = desk.clone();
            let revision = desk.revision.clone();
            let page = switch_or_none(
                move || (slots.get()[index], revision.get()),
                move |(kind, _), cx| kind.map(|kind| page_view(&owner, kind, cx)),
            );
            stack = stack.child(
                column()
                    .w_full()
                    .h_full()
                    .pointer_events_when(move || selected.get() == index)
                    .child(page)
                    .reactive_style(move || {
                        let delta = (index as f32 - travel.get()) * way.get();
                        let (x, scale) = pose(delta, size.get().0);
                        Styles::new()
                            .transform_origin(0.5, 0.5)
                            .translate(x, 0.)
                            .scale(scale)
                    }),
            );
        }
        stack
    })
}
#[test]
fn resting_page_has_no_translation_or_scale() {
    for width in [348., 360., 440.] {
        assert_eq!(pose(0., width), (0., 1.));
        for n in 0..=100 {
            let t = n as f32 / 100.;
            let (left, _) = pose(-t, width);
            let (right, _) = pose(1. - t, width);
            assert!((right - left - width).abs() < 0.001);
        }
    }
}
