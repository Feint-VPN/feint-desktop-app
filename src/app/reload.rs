//! Compare the running session's inputs, excluding presentation and startup preferences.
use super::{Activity, App, Command, Desk, Reply};
use crate::{
    profiles::feed::Result,
    settings::{Mode, Settings},
};

pub(super) fn changed(old: &Settings, new: &Settings) -> bool {
    if old.mode != new.mode {
        return true;
    }
    if old.mode == Mode::Zapret {
        return old.zapret != new.zapret;
    }
    if old.profile.current().map(|r| (&r.protocol, &r.outbound))
        != new.profile.current().map(|r| (&r.protocol, &r.outbound))
    {
        return true;
    }
    if old.mode == Mode::Vpn {
        if old.kill_switch != new.kill_switch {
            return true;
        }
        if old.kill_switch {
            return false;
        }
    } else if old.desktop.system_proxy != new.desktop.system_proxy
        || old.desktop.address != new.desktop.address
    {
        return true;
    }
    old.bypass_lan != new.bypass_lan
        || old.rules != new.rules
        || old.tail_id != new.tail_id
        || old.tail_key != new.tail_key
        || old.browser_tail != new.browser_tail
}

impl Desk {
    pub(super) fn can_reload(&self, next: &Settings) -> Result<()> {
        let cfg = self.settings.borrow();
        if self.blocked.get() || (cfg.mode == Mode::Vpn && cfg.kill_switch) {
            return Err("reload.guard");
        }
        if !cfg.experimental.restart {
            return Err("reload.enable");
        }
        if next.mode != Mode::Zapret && next.profile.current().is_none() {
            return Err("servers.select_first");
        }
        Ok(())
    }
    async fn start_saved(&self) -> Result<()> {
        let settings = self.settings.borrow().session();
        let Reply::Started(ip, speed) = self.request(Command::Start(Box::new(settings))).await?
        else {
            return Err("core.failed");
        };
        if let Err(e) = self.activate_proxy() {
            let _ = self.request(Command::Stop).await;
            return Err(e);
        }
        self.ip.port.set(ip);
        self.diagnostics.port.set(speed);
        Ok(())
    }
    pub(super) fn reload(self: &App, previous: Settings) {
        let app = self.clone();
        let epoch = app.epoch.get().wrapping_add(1);
        app.epoch.set(epoch);
        app.busy.set(Some(Activity::Connect));
        app.diagnostics.cancel();
        app.log("reload.running");
        app.tasks.clone().spawn(async move {
            app.restore_proxy();
            if app.proxy_active.get()
                || !matches!(app.request(Command::Stop).await, Ok(Reply::Stopped))
            {
                app.rollback(previous);
                app.busy.set(None);
                app.note.set("reload.stop_failed".into());
                app.monitor(epoch).await;
                return;
            }
            app.reset_connection();
            if let Err(error) = app.start_saved().await {
                app.log(error);
                let saved = app.rollback(previous);
                if let Err(retry) = app.start_saved().await {
                    app.busy.set(None);
                    app.log(retry);
                    app.note.set("reload.failed".into());
                    return;
                }
                app.note.set(
                    if saved {
                        "reload.restored"
                    } else {
                        "reload.rollback_failed"
                    }
                    .into(),
                );
            } else {
                app.log("reload.updated");
            }
            app.busy.set(None);
            app.monitor(epoch).await;
        });
    }
    fn rollback(&self, mut previous: Settings) -> bool {
        previous.modified = self.settings.borrow().modified;
        let saved = previous.save().is_ok();
        let reset_rules = self.settings.borrow().rules != previous.rules
            || self.settings.borrow().bypass_lan != previous.bypass_lan;
        if reset_rules {
            self.domains.reset(previous.rules.domains.clone());
            self.apps.reset(previous.rules.apps.clone());
            self.rule_sets.set(previous.rules.sets.clone());
            self.only.set(previous.rules.only);
            self.lan.set(previous.bypass_lan);
        }
        crate::i18n::select(previous.locale);
        self.settings.replace(previous);
        self.reset_list();
        self.revision.update(|v| *v += 1);
        saved
    }
}
#[test]
fn reconnect_only_for_effective_changes() {
    let a = Settings::default();
    let mut b = a.clone();
    b.desktop.resume = !a.desktop.resume;
    b.locale = crate::i18n::Locale::from_code("ru");
    b.experimental.restart = true;
    assert!(!changed(&a, &b));
    b.bypass_lan = !a.bypass_lan;
    assert!(changed(&a, &b));
    b.mode = Mode::Zapret;
    assert!(changed(&a, &b));
    let mut c = b.clone();
    c.rules.only = true;
    assert!(!changed(&b, &c));
}
