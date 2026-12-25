//! Signed-in state exists only while this client is running.
use super::api::{Change, Member};
use crate::{
    app::{App, Desk, Scene, Sheet},
    network::experimental::endpoint,
    profiles::load::Load,
};

impl Desk {
    pub fn account_change(self: &App, change: Change) {
        let Some(session) = self.member.borrow().as_ref().map(|m| m.session.clone()) else {
            return;
        };
        if self.loading.get().is_none() {
            self.load(Load::Account(session, change));
        }
    }
    pub fn accept_member(self: &App, member: Box<Member>, import: bool) {
        if endpoint(&self.settings.borrow().experimental.api).as_ref() != Ok(&member.session.base) {
            return;
        }
        let urls = member.urls.clone();
        self.member.replace(Some(member));
        self.member_revision.update(|v| *v += 1);
        let sheet = self.sheet.get();
        if matches!(
            sheet,
            Some(
                Sheet::Account | Sheet::Identity | Sheet::Picture | Sheet::Password | Sheet::Pause
            )
        ) {
            self.sheet.set(None);
        }
        if import {
            if sheet == Some(Sheet::Account) {
                self.goto(Scene::Member);
            }
            match urls {
                Some(links) if !links.is_empty() => self.load(Load::Sync(links)),
                Some(_) => self.note.set("У этого аккаунта нет подписок.".into()),
                None => self.note.set("Не удалось загрузить подписки.".into()),
            }
        }
    }
    pub fn logout(&self) {
        self.cancel_load();
        if let Some(member) = self.member.take() {
            let _ = std::thread::Builder::new()
                .name("feint-logout".into())
                .spawn(move || {
                    let _ = crate::profiles::load::run(async {
                        member.session.revoke().await;
                        Ok(())
                    });
                });
        }
        self.member_revision.update(|v| *v += 1);
        if self.scene.get() == Scene::Member {
            self.goto(Scene::Overview);
        }
        self.sheet.set(None);
    }
}
