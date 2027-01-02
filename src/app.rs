//! App navigation, shared state and persistence. Workflows live with their features.
mod reload;
#[cfg(windows)]
pub mod window;
mod worker;
use crate::{connection, settings::Settings};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc::SyncSender,
};
pub(crate) use worker::{Command, Reply};
use zgx::reactive::Signal;
use zgx_desktop::{TaskSpawner, WindowContext};
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    Overview,
    Member,
    Locations,
    Application,
    Connection,
    Components,
    Updates,
    Logs,
    Experiments,
    Speed,
    Routing,
    Network,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sheet {
    Import,
    RuleSets,
    Account,
    Details(crate::account::Section),
    Wallet,
    Identity,
    Picture,
    Password,
    Pause,
    Profile(usize),
    Remove(usize),
    Server(Option<usize>),
    DeleteServer(usize),
    Share(usize),
    Tail,
    Zapret,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Login,
    Account,
    Import,
    Refresh,
    Connect,
    Disconnect,
}
impl Activity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Connect => "connection.title",
            Self::Disconnect => "connection.disconnecting",
            Self::Refresh => "subscription.updating",
            Self::Account => "account.title",
            Self::Login => "account.sign_in",
            Self::Import => "profiles.import",
        }
    }
}

pub type App = Rc<Desk>;

pub struct Desk {
    #[cfg(windows)]
    pub hwnd: Cell<windows_sys::Win32::Foundation::HWND>,
    pub tray: Cell<bool>,
    pub window: zgx_desktop::WindowHandle,
    pub viewport: Signal<(f32, f32)>,
    pub incoming: RefCell<Option<String>>,
    pub scene: Signal<Scene>,
    pub member: RefCell<Option<Box<crate::account::api::Member>>>,
    pub member_revision: Signal<u64>,
    pub revision: Signal<u64>,
    pub sheet: Signal<Option<Sheet>>,
    pub loading: Signal<Option<Activity>>,
    pub transfer: RefCell<Option<futures_util::future::AbortHandle>>,
    pub tests: Signal<Option<(usize, usize)>>,
    pub test_id: Cell<u64>,
    pub probes: RefCell<Vec<(usize, futures_util::future::AbortHandle)>>,
    pub busy: Signal<Option<Activity>>,
    pub note: crate::ui::notice::Notice,
    pub online: Signal<bool>,
    pub blocked: Signal<bool>,
    pub tail_login: Signal<Option<String>>,
    pub ip: connection::ip::Spoiler,
    pub active_server: Signal<Option<String>>,
    pub stats: Signal<[String; 3]>,
    pub latency: Signal<Vec<(usize, Option<u64>)>>,
    pub logs: Signal<Vec<String>>,
    pub versions: Signal<[String; 3]>,
    pub update_cancel: RefCell<Option<futures_util::future::AbortHandle>>,
    pub updating: Signal<Option<usize>>,
    pub updates: crate::updater::Updates,
    pub page: Signal<usize>,
    pub favorites: Signal<bool>,
    pub search: Signal<String>,
    pub settings: RefCell<Settings>,
    pub tasks: TaskSpawner,
    worker: SyncSender<worker::Request>,
    pub(crate) epoch: Cell<u64>,
    pub storage_ok: bool,
    pub domains: crate::routing::Tokens,
    pub apps: crate::routing::Tokens,
    pub rule_sets: Signal<Vec<crate::routing::Set>>,
    pub diagnostics: crate::network::speed::Measurements,
    pub only: Signal<bool>,
    pub lan: Signal<bool>,
}

impl Desk {
    pub fn new(cx: &mut WindowContext) -> App {
        let loaded = Settings::load();
        let storage_ok = loaded.is_ok();
        let initial = loaded
            .as_ref()
            .map(|s| (s.rules.clone(), s.bypass_lan))
            .unwrap_or_default();
        let worker = worker::spawn();
        let app = Rc::new(Self {
            #[cfg(windows)]
            hwnd: Cell::new(std::ptr::null_mut()),
            tray: Cell::new(false),
            window: cx.window.clone(),
            viewport: cx.viewport.clone(),
            domains: crate::routing::Tokens::new(cx, initial.0.domains),
            apps: crate::routing::Tokens::new(cx, initial.0.apps),
            rule_sets: cx.ui.signal(initial.0.sets),
            diagnostics: crate::network::speed::Measurements::new(cx),
            only: cx.ui.signal(initial.0.only),
            lan: cx.ui.signal(initial.1),
            incoming: RefCell::new(crate::profiles::incoming()),
            scene: cx.ui.signal(Scene::Overview),
            member: RefCell::new(None),
            member_revision: cx.ui.signal(0),
            revision: cx.ui.signal(0),
            sheet: cx.ui.signal(None),
            loading: cx.ui.signal(None),
            transfer: RefCell::new(None),
            tests: cx.ui.signal(None),
            probes: RefCell::new(vec![]),
            test_id: Cell::new(0),
            busy: cx.ui.signal(None),
            online: cx.ui.signal(false),
            blocked: cx.ui.signal(false),
            tail_login: cx.ui.signal(None),
            ip: connection::ip::Spoiler::new(cx),
            active_server: cx.ui.signal(None),
            stats: cx.ui.signal(connection::empty()),
            note: crate::ui::notice::Notice::new(cx, loaded.as_ref().err().copied()),
            latency: cx.ui.signal(Vec::new()),
            logs: cx.ui.signal(Vec::new()),
            versions: cx.ui.signal(Default::default()),
            update_cancel: RefCell::new(None),
            updating: cx.ui.signal(None),
            updates: crate::updater::Updates::new(cx),
            page: cx.ui.signal(0),
            favorites: cx.ui.signal(false),
            search: cx.ui.signal(String::new()),
            settings: RefCell::new(loaded.unwrap_or_default()),
            storage_ok,
            tasks: cx.tasks.clone(),
            worker,
            epoch: Cell::new(0),
        });
        crate::i18n::select(app.settings.borrow().locale);
        crate::network::speed::watch(&app);
        app.log("app.started");
        app
    }
    pub fn goto(&self, s: Scene) {
        self.note.set(String::new());
        if s != Scene::Speed {
            self.diagnostics.cancel();
        }
        self.scene.set(s);
    }
    pub fn open(&self, d: Sheet) {
        if d != Sheet::Zapret && !self.editable() {
            return;
        }
        self.note.set(String::new());
        if self.sheet.get() != Some(d) {
            self.cancel_load();
        }
        self.sheet.set(Some(d));
    }
    pub fn editable(&self) -> bool {
        self.busy.get().is_none()
    }
    pub fn save(self: &App, update: impl FnOnce(&mut Settings)) -> bool {
        if !self.editable() {
            return false;
        }
        self.persist(update, false)
    }
    pub fn save_background(self: &App, update: impl FnOnce(&mut Settings)) -> bool {
        if self.busy.get().is_some() || self.sheet.get().is_some() {
            return false;
        }
        self.persist(update, true)
    }
    fn persist(self: &App, update: impl FnOnce(&mut Settings), background: bool) -> bool {
        if !self.storage_ok {
            self.note.set("profiles.read_failed".into());
            return false;
        }
        let mut next = self.settings.borrow().clone();
        update(&mut next);
        let reconnect = self.online.get() && reload::changed(&self.settings.borrow(), &next);
        if reconnect && let Err(message) = self.can_reload(&next) {
            self.note.set(message.into());
            return false;
        }
        if let Err(e) = next.save() {
            self.note.set(e.into());
            return false;
        }
        let editing = matches!(
            self.scene.get(),
            Scene::Application | Scene::Routing | Scene::Connection
        );
        if reconnect || background || !editing {
            self.cancel_tests();
        }
        if !background && !editing {
            self.cancel_load();
        }
        crate::i18n::select(next.locale);
        self.diagnostics.ping.set(None);
        let previous = self.settings.replace(next);
        if self.settings.borrow().experimental.api != previous.experimental.api {
            self.logout();
        }
        if reconnect {
            self.reload(previous);
        }
        if background && editing && !reconnect {
            return true;
        }
        self.note.set(String::new());
        self.sheet.set(None);
        self.revision.update(|v| *v += 1);
        true
    }

    pub fn send(self: &App, c: Command) {
        if self.busy.get().is_some() {
            return;
        }
        if !matches!(c, Command::Stop) && self.online.get() {
            return;
        }

        let activity = match &c {
            Command::Start(_) => Activity::Connect,
            Command::Stop => Activity::Disconnect,
            Command::Tick => return,
        };
        self.note.set(String::new());
        self.cancel_tests();
        self.cancel_load();
        if matches!(c, Command::Start(_)) {
            self.diagnostics.reset();
        } else {
            self.diagnostics.cancel();
        }
        self.log(activity.label());
        self.busy.set(Some(activity));
        let a = self.clone();
        let epoch = self.epoch.get() + 1;
        self.epoch.set(epoch);
        self.tasks.spawn(async move {
            if matches!(c, Command::Stop) {
                a.stop_session(epoch).await;
                return;
            }
            let result = a.request(c).await;
            if !matches!(result, Ok(Reply::Started(..))) {
                a.busy.set(None);
            }
            match result {
                Err(e) => {
                    a.log(e);
                    a.note.set(e.into());
                    if activity == Activity::Connect {
                        crate::desktop::tray::show(&a);
                    }
                }

                Ok(Reply::Started(port, speed)) => {
                    a.diagnostics.port.set(speed);
                    a.ip.port.set(port);
                    a.connected(epoch).await;
                }
                _ => (),
            }
        })
    }
}
