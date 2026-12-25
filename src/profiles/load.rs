//! A transfer owns its network future. Dropping it stops outstanding requests.
use super::feed::{self, Profile, Result};
use crate::account::api::{Change, EXPIRED, Member, Session};
use crate::app::{Activity, App, Desk};
use futures_util::future::{AbortHandle, Abortable};
use std::path::PathBuf;
enum Transfer {
    Profile(Profile),
    Member(Box<Member>),
}
pub enum Load {
    Import(String),
    File(PathBuf),
    Login(String, String, String),
    Refresh(Vec<String>),
    Account(Session, Change),
    Sync(Vec<String>),
}
pub fn run<T>(future: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "Не удалось начать загрузку.")?
        .block_on(future)
}
impl Desk {
    pub fn cancel_load(&self) {
        if let Some(task) = self.transfer.take() {
            task.abort();
            self.loading.set(None);
            self.log("Загрузка отменена");
        }
    }
    pub fn load(self: &App, c: Load) {
        if !self.editable() {
            return;
        }
        self.cancel_load();
        let kind = match &c {
            Load::Login(..) => Activity::Login,
            Load::Refresh(_) | Load::Sync(_) => Activity::Refresh,
            Load::Account(..) => Activity::Account,
            _ => Activity::Import,
        };
        let sync = matches!(c, Load::Sync(_));
        let import = matches!(c, Load::Login(..) | Load::Account(_, Change::Sync));
        let (handle, registration) = AbortHandle::new_pair();
        let (tx, rx) = futures_channel::oneshot::channel();
        if std::thread::Builder::new()
            .name("profile-transfer".into())
            .spawn(move || {
                let result = run(async {
                    Abortable::new(fetch(c), registration)
                        .await
                        .unwrap_or(Err("Загрузка отменена."))
                });
                let _ = tx.send(result);
            })
            .is_err()
        {
            self.note.set("Не удалось создать задачу.".into());
            return;
        }
        self.note.set(String::new());
        self.log(kind.label());
        self.transfer.replace(Some(handle.clone()));
        self.loading.set(Some(kind));
        let a = self.clone();
        self.tasks.spawn(async move {
            let response = rx.await.unwrap_or(Err("Загрузка прервалась."));
            if handle.is_aborted() {
                return;
            }
            a.transfer.take();
            a.loading.set(None);
            match response {
                Err(msg) => {
                    if msg == EXPIRED {
                        a.logout();
                    }
                    a.log(msg);
                    a.note.set(msg.into());
                }
                Ok(Transfer::Member(member)) => a.accept_member(member, import),
                Ok(Transfer::Profile(profile)) => {
                    if a.sheet.get().is_none() {
                        let index = a.settings.borrow().existing(&profile);
                        if !sync && kind == Activity::Refresh && index.is_none() {
                            return;
                        }
                        let capacity = a
                            .settings
                            .borrow()
                            .check_capacity(profile.routes.len(), index);
                        if let Err(e) = capacity {
                            a.log(e);
                            a.note.set(e.into());
                            return;
                        }
                        let active =
                            index == Some(0) || a.settings.borrow().profile.current().is_none();
                        if a.save_background(|s| {
                            if !active && index.is_none() {
                                s.others.push(profile);
                            } else {
                                s.put(profile, index, false);
                            }
                        }) {
                            if active {
                                a.reset_list();
                            }
                            a.log(if kind == Activity::Refresh {
                                "Подписка обновлена"
                            } else {
                                "Профиль добавлен"
                            });
                        }
                    } else {
                        a.install(profile);
                    }
                }
            }
        });
    }
}
async fn fetch(c: Load) -> Result<Transfer> {
    let member = match c {
        Load::Login(api, u, p) => {
            let s = Session::new(crate::network::experimental::endpoint(&api)?)?;
            s.login(u, p).await?;
            match s.update(Change::Read).await {
                Ok(member) => member,
                Err(err) => {
                    s.revoke().await;
                    return Err(err);
                }
            }
        }
        Load::Account(session, change) => session.update(change).await?,
        Load::File(path) => {
            return feed::parse_input(super::transfer::read_file(path)?)
                .await
                .map(Transfer::Profile);
        }
        Load::Import(s) => return feed::parse_input(s).await.map(Transfer::Profile),
        Load::Refresh(urls) | Load::Sync(urls) => {
            return feed::download(urls).await.map(Transfer::Profile);
        }
    };
    Ok(Transfer::Member(Box::new(member)))
}
