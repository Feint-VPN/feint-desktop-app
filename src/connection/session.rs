use crate::app::{Command, Desk, Reply};
use std::time::Duration;
pub(crate) fn empty() -> [String; 3] {
    ["0 B".into(), "0 B".into(), "00:00:00".into()]
}
pub fn bytes(n: u64) -> String {
    let mut f = n as f64;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if f < 1024. {
            return if unit == "B" {
                format!("{n} B")
            } else {
                format!("{f:.1} {unit}")
            };
        }
        f /= 1024.;
    }
    format!("{f:.1} PB")
}

impl Desk {
    pub(crate) fn reset_connection(&self) {
        self.ip.port.set(None);
        self.diagnostics.reset();
        self.tail_login.set(None);
        crate::network::tail::clear();
        self.online.set(false);
        self.blocked.set(false);
        self.active_server.set(None);
        self.stats.set(empty());
    }
    pub(crate) async fn monitor(self: &crate::app::App, epoch: u64) {
        self.online.set(true);
        while self.epoch.get() == epoch {
            zgx::timer::sleep(Duration::from_secs(1)).await;
            if self.epoch.get() != epoch {
                break;
            }
            let result = self.request(Command::Tick).await;
            if self.epoch.get() != epoch {
                break;
            }
            if matches!(result, Ok(Reply::Blocked)) {
                // Keep checking the helper after a core failure. If its filter
                // disappears the UI must stop claiming the network is blocked.
                if self.blocked.get() {
                    continue;
                }
                self.ip.port.set(None);
                self.diagnostics.reset();
                self.blocked.set(true);
                self.stats.set(empty());
                self.log(if cfg!(target_os = "macos") {
                    "mac.blocked"
                } else {
                    "guard.lost"
                });
                self.sheet.set(None);
                self.goto(crate::app::Scene::Overview);
                self.window.set_visible(true);
                #[cfg(windows)]
                break;
                #[cfg(unix)]
                continue;
            }
            if let Ok(Reply::Stats(t, totals, server)) = result {
                if self.active_server.get() != server {
                    self.active_server.set(server);
                }
                crate::network::tail::check(self);
                let (d, u) = totals
                    .map(|(d, u)| (bytes(d), bytes(u)))
                    .unwrap_or(("—".into(), "—".into()));
                self.stats.set([
                    d,
                    u,
                    format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
                ]);
            } else {
                if let Err("proxy.restore_failed") = result {
                    self.window.set_visible(true);
                    self.note.set("proxy.restore_failed".into());
                    continue;
                }
                if let Err("connection.auto_off") = result {
                    self.reset_connection();
                    self.log("connection.auto_off");
                    self.note.set("connection.auto_off".into());
                    self.window.set_visible(true);
                    break;
                }
                self.log("core.stopped");
                #[cfg(unix)]
                if self.settings.borrow().mode == crate::settings::Mode::Vpn
                    && self.settings.borrow().kill_switch
                {
                    self.reset_connection();
                    self.window.set_visible(true);
                    self.note.set("guard.unavailable".into());
                    break;
                }
                self.reset_connection();
                let local = self.settings.borrow().mode == crate::settings::Mode::Zapret;
                self.note.set(
                    if local {
                        "zapret.stopped"
                    } else {
                        "core.reconnect"
                    }
                    .into(),
                );
                break;
            }
        }
    }
}
