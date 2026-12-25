//! A transfer owns its network future. Dropping it stops outstanding requests.
use super::feed::{self, Profile, Result};
use crate::account::api::{Change, Credentials, EXPIRED, Member, Session};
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
    Login(String, Credentials),
    Refresh(Vec<String>),
    Account(Session, Change),
    Sync(Vec<String>),
}
pub fn run<T>(future: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "download.start_failed")?
        .block_on(future)
}
impl Desk {
    pub fn cancel_load(&self) {
        if let Some(task) = self.transfer.take() {
            task.abort();
            self.loading.set(None);
            self.log("download.cancelled");
        }
    }
    pub fn load(self: &App, c: Load) {
        let kind = match &c {
            Load::Login(..) => Activity::Login,
            Load::Refresh(_) | Load::Sync(_) => Activity::Refresh,
            Load::Account(..) => Activity::Account,
            _ => Activity::Import,
        };
        let sync = matches!(c, Load::Sync(_));
        let import = matches!(c, Load::Login(..) | Load::Account(_, Change::Sync));
        self.transfer_task(kind, fetch(c), move |a, response| match response {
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
                            "subscription.updated"
                        } else {
                            "profiles.added"
                        });
                    }
                } else {
                    a.install(profile);
                }
            }
        });
    }

    pub(crate) fn transfer_task<T: Send + 'static>(
        self: &App,
        kind: Activity,
        future: impl Future<Output = Result<T>> + Send + 'static,
        finish: impl FnOnce(&App, Result<T>) + 'static,
    ) {
        if !self.editable() {
            return;
        }
        self.cancel_load();
        let (handle, registration) = AbortHandle::new_pair();
        let (tx, rx) = futures_channel::oneshot::channel();
        if std::thread::Builder::new()
            .name("profile-transfer".into())
            .spawn(move || {
                let result = run(async {
                    Abortable::new(future, registration)
                        .await
                        .unwrap_or(Err("download.cancel_error"))
                });
                let _ = tx.send(result);
            })
            .is_err()
        {
            self.note.set("task.start_failed".into());
            return;
        }
        self.note.set(String::new());
        self.log(kind.label());
        self.transfer.replace(Some(handle.clone()));
        self.loading.set(Some(kind));
        let a = self.clone();
        self.tasks.spawn(async move {
            let response = rx.await.unwrap_or(Err("download.interrupted"));
            if handle.is_aborted() {
                return;
            }
            a.transfer.take();
            a.loading.set(None);
            finish(&a, response);
        });
    }
}
async fn fetch(c: Load) -> Result<Transfer> {
    let member = match c {
        Load::Login(api, credentials) => {
            let s = Session::new(crate::network::experimental::endpoint(&api)?)?;
            s.login(credentials).await?;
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
