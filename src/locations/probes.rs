use crate::{
    app::{App, Desk},
    connection::engine::Session,
};
use futures_util::future::AbortHandle;
use std::{cell::Cell, rc::Rc};
const PARALLEL: usize = 4;
impl Desk {
    pub fn cancel_tests(&self) {
        self.test_id.set(self.test_id.get().wrapping_add(1));
        for (_, h) in self.probes.take() {
            h.abort();
        }
        self.tests.set(None);
    }
    pub fn measure(self: &App) {
        if self.tests.get().is_some() {
            self.cancel_tests();
            self.log("Проверка отменена");
            return;
        }
        if self.online.get() {
            self.note
                .set("Проверка всех серверов доступна без подключения.".into());
            return;
        }
        if !self.editable() {
            return;
        }
        let total = self.settings.borrow().profile.routes.len();
        if total == 0 {
            return;
        }
        self.latency.set(Vec::new());
        self.note.set(String::new());
        self.log("Проверка серверов");
        self.tests.set(Some((0, total)));
        let id = self.test_id.get();
        let cursor = Rc::new(Cell::new(0));
        for _ in 0..total.min(PARALLEL) {
            let next = cursor.clone();
            let a = self.clone();

            self.tasks.spawn(async move {
                loop {
                    let i = next.get();
                    if a.test_id.get() != id || i >= total || a.tests.get().is_none() {
                        break;
                    }
                    next.set(i + 1);
                    let route = a.settings.borrow().profile.routes[i].clone();
                    let (tx, rx) = futures_channel::oneshot::channel();
                    let (handle, registration) = AbortHandle::new_pair();
                    a.probes.borrow_mut().push((i, handle.clone()));
                    let _ = std::thread::Builder::new()
                        .name("proxy-probe".into())
                        .spawn(move || {
                            let _ = tx.send(Session::probe(route, registration).ok());
                        });
                    let delay = rx.await.unwrap_or(None);
                    if handle.is_aborted() {
                        break;
                    }
                    a.probes.borrow_mut().retain(|(n, _)| *n != i);
                    a.latency.update(|v| v.push((i, delay)));
                    let finished = a.latency.with_untracked(|v| v.len());
                    if finished >= total {
                        a.probes.take();
                        a.tests.set(None);
                        a.log("Проверка завершена");
                        break;
                    }
                    a.tests.set(Some((finished, total)));
                }
            });
        }
    }
}
