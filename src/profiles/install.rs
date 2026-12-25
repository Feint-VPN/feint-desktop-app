use super::feed::Profile;
use crate::{
    app::{App, Desk, Scene},
    locations::PAGE,
};
use std::{rc::Rc, time::Duration};
impl Desk {
    pub fn reset_list(&self) {
        self.latency.set(Vec::new());
        self.search.set(String::new());
        self.favorites.set(false);
        self.page
            .set(self.settings.borrow().profile.selected / PAGE);
    }
    pub(crate) fn install(self: &App, p: Profile) {
        let index = self.settings.borrow().existing(&p);
        let skipped = p.skipped;
        if let Err(e) = self.settings.borrow().check_capacity(p.routes.len(), index) {
            self.note.set(e.into());
            return;
        }
        if self.save(move |s| s.put(p, index, true)) {
            self.log("Профиль добавлен");
            self.reset_list();
            self.goto(Scene::Locations);
            if skipped > 0 {
                self.note.set(
                    crate::i18n::t("Пропущено серверов · {skipped}")
                        .replace("{skipped}", &skipped.to_string()),
                );
            }
        }
    }

    // One background fetch at a time. Discard stale responses if the user
    // edited settings, started a session or opened a sheet in the meantime.
    pub fn schedule(desk: &App) {
        let weak = Rc::downgrade(desk);
        desk.tasks.spawn(async move {
            let mut cursor = 0;
            loop {
                zgx::timer::sleep(Duration::from_secs(60)).await;
                let Some(a) = weak.upgrade() else { break };
                let idle = || {
                    a.storage_ok
                        && a.settings.borrow().mode != crate::settings::Mode::Zapret
                        && a.busy.get().is_none()
                        && a.loading.get().is_none()
                        && a.tests.get().is_none()
                        && !a.online.get()
                        && a.sheet.get().is_none()
                        && a.scene.get() == Scene::Overview
                };
                if !idle() {
                    continue;
                }
                let pending = {
                    let cfg = a.settings.borrow();
                    let n = cfg.profiles().count();
                    let now = super::library::now();
                    (0..n).find_map(|offset| {
                        let i = (cursor + offset) % n;
                        let p = cfg.profiles().nth(i)?;
                        p.due(now).then(|| (i, p.urls.clone()))
                    })
                };
                let Some((index, urls)) = pending else {
                    continue;
                };
                cursor = index + 1;
                let revision = a.revision.get();
                let (tx, rx) = futures_channel::oneshot::channel();
                if std::thread::Builder::new()
                    .name("subscription-refresh".into())
                    .spawn(move || {
                        let _ = tx.send(super::load::run(super::feed::download(urls)));
                    })
                    .is_err()
                {
                    continue;
                }
                let Ok(Ok(p)) = rx.await else {
                    zgx::timer::sleep(Duration::from_secs(240)).await;
                    continue;
                };
                if !idle()
                    || a.revision.get() != revision
                    || a.settings
                        .borrow()
                        .check_capacity(p.routes.len(), Some(index))
                        .is_err()
                {
                    continue;
                }
                if a.save(|s| s.put(p, Some(index), false)) && index == 0 {
                    a.reset_list();
                }
            }
        });
    }
}
