//! Six rapid clicks consume the whole gesture before a connection is started.
use crate::{
    app::{App, Scene},
    settings::Mode,
    ui::prelude::*,
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

const GAP_LIMIT: Duration = Duration::from_millis(280);
const DISPLAY: Duration = Duration::from_secs(3);
const CLICKS: u8 = 6;

#[derive(Clone, Copy, PartialEq)]
struct Burst {
    last: Instant,
    count: u8,
}

impl Burst {
    fn press(previous: Option<Self>, now: Instant) -> Self {
        let count = previous
            .filter(|b| now.duration_since(b.last) < GAP_LIMIT)
            .map_or(1, |b| b.count + 1);
        Self { last: now, count }
    }
}

fn idle(a: &App) -> bool {
    a.scene.get() == Scene::Overview
        && a.sheet.get().is_none()
        && !a.online.get()
        && !a.blocked.get()
        && a.busy.get().is_none()
        && a.settings.borrow().mode != Mode::Zapret
}

pub(super) fn on_click(a: App, cx: &mut Context, shown: Signal<bool>) -> impl Fn() + 'static {
    let tasks = cx.tasks();
    let pending = Rc::new(Cell::new(None));
    move || {
        if !idle(&a) {
            pending.set(None);
            a.toggle_connection();
            return;
        }
        if shown.get() {
            return;
        }
        let burst = Burst::press(pending.get(), Instant::now());
        if burst.count == CLICKS {
            pending.set(None);
            shown.set(true);
            let visible = shown.clone();
            tasks.spawn(async move {
                zgx::timer::sleep(DISPLAY).await;
                visible.set(false);
            });
            return;
        }

        // Only the last click may act, and only on the same idle home screen.
        pending.set(Some(burst));
        let current = Rc::downgrade(&pending);
        let app = a.clone();
        let epoch = app.epoch.get();
        let revision = app.revision.get();
        tasks.spawn(async move {
            zgx::timer::sleep(GAP_LIMIT).await;
            let Some(current) = current.upgrade() else {
                return;
            };
            if current.get() != Some(burst) {
                return;
            }
            current.set(None);
            if idle(&app) && epoch == app.epoch.get() && revision == app.revision.get() {
                app.toggle_connection();
            }
        });
    }
}

pub(super) fn mark() -> View {
    let dots: &[u8] = include_bytes!("../../assets/smile.svg");
    let bubble: &[u8] = include_bytes!("../../assets/verity-bubble.svg");
    let speech = overlay()
        .size(180., 42.)
        .translate(0., -127.)
        .items_center()
        .justify_center()
        .child(svg("", Arc::new(SvgData::new(bubble).expect("Verity bubble"))).size(180., 42.))
        .child(
            caption("ITS ME, ITS VERITY", 16., 0xffffff)
                .font_family("Bitcount Prop Single")
                .translate(1., -3.),
        );
    overlay()
        .size(200., 200.)
        .items_center()
        .justify_center()
        .pointer_events(false)
        .child(svg("=)", Arc::new(SvgData::new(dots).expect("Feint smile"))).size(96., 96.))
        .child(speech)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_quick_presses() {
        let start = Instant::now();
        let mut previous = None;
        for i in 0..6 {
            let press = Burst::press(previous, start + Duration::from_millis(170 * i));
            assert_eq!(press.count == CLICKS, i == 5);
            previous = Some(press);
        }
    }

    #[test]
    fn pause_starts_a_new_burst() {
        let now = Instant::now();
        let five = Burst {
            last: now,
            count: 5,
        };
        assert_eq!(Burst::press(Some(five), now + GAP_LIMIT).count, 1);
    }
}
