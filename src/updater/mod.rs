//! Application releases are independent of core updates and profile transfers.
mod release;
use crate::{
    app::{App, Scene},
    profiles::feed::Result,
    ui::prelude::*,
};
use futures_util::future::{AbortHandle, Abortable};
use release::{CURRENT, Package};
use std::{
    cell::RefCell,
    path::Path,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::Duration,
};

#[derive(Clone, PartialEq)]
enum State {
    Idle,
    Checking,
    Current,
    Downloading(Package),
    Ready(Package),
    Verifying(Package),
    Failed(&'static str),
}
pub(crate) struct Updates {
    state: Signal<State>,
    percent: Signal<u8>,
    cancel: RefCell<Option<AbortHandle>>,
}
impl Updates {
    pub fn new(cx: &zgx_desktop::WindowContext) -> Self {
        Self {
            state: cx.ui.signal(State::Idle),
            percent: cx.ui.signal(0),
            cancel: RefCell::new(None),
        }
    }
    fn stop(&self) {
        if let Some(task) = self.cancel.take() {
            task.abort();
            self.state.set(State::Idle);
        }
    }
}
pub fn schedule(a: &App) {
    if option_env!("FEINT_RELEASE_TAG").is_none() {
        return;
    }
    let weak = std::rc::Rc::downgrade(a);
    a.tasks.spawn(async move {
        zgx::timer::sleep(Duration::from_secs(12)).await;
        loop {
            {
                let Some(a) = weak.upgrade() else { break };
                if a.storage_ok
                    && a.settings.borrow().desktop.auto_update
                    && !a.blocked.get()
                    && matches!(
                        a.updates.state.get(),
                        State::Idle | State::Current | State::Failed(_)
                    )
                {
                    start(&a);
                }
            }
            zgx::timer::sleep(Duration::from_secs(6 * 3600)).await;
        }
    });
}
fn start(a: &App) {
    let u = &a.updates;
    if u.cancel.borrow().is_some() || matches!(u.state.get(), State::Verifying(_)) {
        return;
    }
    let (handle, registration) = AbortHandle::new_pair();
    let (tx, rx) = futures_channel::oneshot::channel();
    let (found, mut candidate) = futures_channel::oneshot::channel();
    let progress = Arc::new(AtomicU8::new(0));
    let bytes = progress.clone();
    if std::thread::Builder::new()
        .name("feint-update".into())
        .spawn(move || {
            let result = crate::profiles::load::run(async {
                Abortable::new(
                    async {
                        let Some(pkg) = release::check().await? else {
                            return Ok(None);
                        };
                        let _ = found.send(pkg.clone());
                        pkg.download(|p| bytes.store(p, Ordering::Relaxed)).await?;
                        Ok(Some(pkg))
                    },
                    registration,
                )
                .await
                .unwrap_or(Err("update.cancel_error"))
            });
            let _ = tx.send(result);
        })
        .is_err()
    {
        u.state.set(State::Failed("update.start_failed"));
        return;
    }
    u.cancel.replace(Some(handle.clone()));
    u.percent.set(0);
    u.state.set(State::Checking);
    let desk = a.clone();
    let mut result = rx;
    a.tasks.spawn(async move {
        let u = &desk.updates;
        loop {
            zgx::timer::sleep(Duration::from_millis(150)).await;
            if handle.is_aborted() {
                return;
            }
            if let Ok(Some(pkg)) = candidate.try_recv() {
                u.state.set(State::Downloading(pkg));
            }
            let pct = progress.load(Ordering::Relaxed);
            if u.percent.get() != pct {
                u.percent.set(pct);
            }
            let response = match result.try_recv() {
                Ok(None) => continue,
                Ok(Some(v)) => v,
                Err(_) => Err("update.unavailable"),
            };
            u.cancel.take();
            u.state.set(match response {
                Ok(None) => State::Current,
                Ok(Some(pkg)) => {
                    if desk.note.is_empty()
                        && desk.sheet.get().is_none()
                        && desk.scene.get() != Scene::Updates
                    {
                        desk.note.set("app_update.notice".into());
                    }
                    State::Ready(pkg)
                }
                Err(e) => State::Failed(e),
            });
            return;
        }
    });
}
fn launch(path: &Path) -> Result<()> {
    #[cfg(windows)]
    let mut cmd = {
        let mut dir = [0u16; 512];
        // SAFETY: the OS writes at most dir.len() UTF-16 code units.
        let n = unsafe {
            windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
                dir.as_mut_ptr(),
                dir.len() as u32,
            )
        } as usize;
        if n == 0 || n >= dir.len() {
            return Err("app_update.launch_error");
        }
        let mut cmd =
            Command::new(Path::new(&String::from_utf16_lossy(&dir[..n])).join("msiexec.exe"));
        cmd.arg("/i");
        cmd
    };
    #[cfg(target_os = "linux")]
    let mut cmd = Command::new("/usr/bin/xdg-open");
    #[cfg(target_os = "macos")]
    let mut cmd = Command::new("/usr/bin/open");
    let mut child = cmd
        .arg(path)
        .spawn()
        .map_err(|_| "app_update.launch_error")?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
fn busy(a: &App) -> bool {
    a.online.get()
        || a.blocked.get()
        || a.busy.get().is_some()
        || a.proxy_active.get()
        || a.loading.get().is_some()
        || a.updating.get().is_some()
        || a.tests.get().is_some()
}
fn install(a: &App, pkg: Package) {
    if busy(a) {
        a.note.set("app_update.busy".into());
        return;
    }
    let (tx, rx) = futures_channel::oneshot::channel();
    let check = pkg.clone();
    if std::thread::Builder::new()
        .name("verify-update".into())
        .spawn(move || {
            let path = check.path().ok().filter(|p| check.verified(p));
            let _ = tx.send(path);
        })
        .is_err()
    {
        a.note.set("update.start_failed".into());
        return;
    }
    a.updates.state.set(State::Verifying(pkg.clone()));
    let app = a.clone();
    a.tasks.spawn(async move {
        let Ok(Some(path)) = rx.await else {
            app.updates.state.set(State::Failed("update.checksum"));
            return;
        };
        app.updates.state.set(State::Ready(pkg));
        if app.scene.get() != Scene::Updates || app.sheet.get().is_some() {
            return;
        }
        if busy(&app) {
            app.note.set("app_update.busy".into());
            return;
        }
        if let Err(e) = launch(&path) {
            app.note.set(e.into());
            return;
        }
        if !path.ends_with("Feint-Linux-x64.tar.gz") {
            app.window.close()
        }
    })
}
pub fn view(a: &App, cx: &mut Context) -> View {
    let auto = cx.state(a.settings.borrow().desktop.auto_update);
    let owner = a.clone();
    let read = auto.clone();
    let switch = hit()
        .veil()
        .h(60.)
        .px(14.)
        .gap(8.)
        .child(
            column()
                .grow()
                .w(0.)
                .child(title("app_update.auto", 15.).truncate())
                .child(caption("app_update.interval", 12., DIM).truncate()),
        )
        .child(toggle(auto.clone()).pointer_events(false))
        .pressed_when(move || read.get())
        .on_click(move || {
            let next = !auto.get();
            if owner.save(|cfg| cfg.desktop.auto_update = next) {
                auto.set(next);
                if !next {
                    owner.updates.stop()
                } else if !matches!(owner.updates.state.get(), State::Ready(_)) {
                    start(&owner)
                }
            }
        });
    let state = a.updates.state.clone();
    let d = a.clone();
    column()
        .grow()
        .px(14.)
        .gap(10.)
        .pt(6.)
        .child(
            tile()
                .p(16.)
                .gap(7.)
                .child(title("Feint Desktop", 19.))
                .child(raw_text(CURRENT, 15., DIM)),
        )
        .child(switch)
        .child(caption("app_update.help", 13., DIM).text_wrap(true).px(7.))
        .child(space())
        .child(morph(
            move || state.get(),
            move |state, _| {
                let mut list = column().gap(10.).w_full();
                let (msg, label, glyph) = match &state {
                    State::Checking => ("update.checking", "common.cancel", "close"),
                    State::Downloading(_) => ("app_update.downloading", "common.cancel", "close"),
                    State::Current => ("app_update.current", "update.check", "sync"),
                    State::Idle => ("", "update.check", "sync"),
                    State::Failed(e) => (*e, "update.check", "sync"),
                    State::Ready(pkg) if pkg.name.ends_with(".gz") => {
                        ("app_update.archive", "app_update.open", "external")
                    }
                    State::Ready(_) => ("app_update.ready", "app_update.install", "external"),
                    State::Verifying(_) => {
                        ("app_update.verifying", "app_update.verifying", "shield")
                    }
                };
                if let State::Downloading(p) | State::Ready(p) | State::Verifying(p) = &state {
                    let mut header = row()
                        .items_center()
                        .child(title(p.tag.clone(), 16.))
                        .child(space());
                    if matches!(state, State::Downloading(_)) {
                        let progress = d.updates.percent.clone();
                        header = header.child(changing(
                            move || format!("{}%", progress.get()),
                            15.,
                            INK,
                        ));
                    }
                    list = list
                        .child(header)
                        .child(raw_text(p.name, 13., DIM).truncate());
                }
                if !msg.is_empty() {
                    list = list.child(caption(msg, 13., DIM).text_wrap(true));
                }
                let ui = d.clone();
                list.child(
                    action(label, glyph, true)
                        .w_full()
                        .h(44.)
                        .disabled(matches!(state, State::Verifying(_)))
                        .on_click(move || match ui.updates.state.get() {
                            State::Checking | State::Downloading(_) => ui.updates.stop(),
                            State::Ready(p) => install(&ui, p),
                            State::Verifying(_) => (),
                            _ => start(&ui),
                        }),
                )
            },
        ))
}
