//! Local, opt-in mode. No VPN endpoint, credentials, proxy or TUN configuration.
#[cfg(windows)]
use super::engine::{self, Job};
#[cfg(windows)]
use crate::{app::App, ui::sheet::intro};
use crate::{profiles::feed::Result, ui::prelude::*};
#[cfg(windows)]
use std::{
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

// Web-only subset of the upstream winws example. No downloaded scripts,
// shell commands or subscription-provided parameters are executed.
const HTTP: &[&str] = &[
    "--filter-tcp=80",
    "--dpi-desync=fake,fakedsplit",
    "--dpi-desync-autottl=2",
    "--dpi-desync-fooling=md5sig",
];
const HTTPS: &[&str] = &[
    "--filter-tcp=443",
    "--dpi-desync=fake,multidisorder",
    "--dpi-desync-split-pos=midsld",
    "--dpi-desync-repeats=6",
    "--dpi-desync-fooling=badseq,md5sig",
];
const QUIC: &[&str] = &[
    "--filter-udp=443",
    "--filter-l7=quic",
    "--dpi-desync=fake",
    "--dpi-desync-repeats=11",
];
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    pub http: bool,
    pub https: bool,
    pub quic: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            http: true,
            https: true,
            quic: true,
        }
    }
}
impl Options {
    pub fn summary(self) -> String {
        let mut selected = Vec::new();
        if self.http {
            selected.push("HTTP");
        }
        if self.https {
            selected.push("HTTPS");
        }
        if self.quic {
            selected.push("QUIC");
        }
        if selected.is_empty() {
            "Выберите протоколы".into()
        } else {
            selected.join("  ·  ")
        }
    }
    pub fn args(self) -> Result<Vec<&'static str>> {
        let mut args = Vec::new();
        match (self.http, self.https) {
            (true, true) => args.push("--wf-tcp=80,443"),
            (true, false) => args.push("--wf-tcp=80"),
            (false, true) => args.push("--wf-tcp=443"),
            _ => {}
        }
        if self.quic {
            args.push("--wf-udp=443");
        }
        if args.is_empty() {
            return Err("Выберите хотя бы один протокол.");
        }
        let mut first = true;
        for (on, group) in [(self.http, HTTP), (self.https, HTTPS), (self.quic, QUIC)] {
            if on {
                if !first {
                    args.push("--new");
                }
                first = false;
                args.extend_from_slice(group);
            }
        }
        Ok(args)
    }
}
#[derive(Clone)]
pub(crate) struct Draft {
    http: Signal<bool>,
    https: Signal<bool>,
    quic: Signal<bool>,
}
impl Draft {
    pub fn new(cx: &mut Context, options: Options) -> Self {
        Self {
            http: cx.state(options.http),
            https: cx.state(options.https),
            quic: cx.state(options.quic),
        }
    }
    pub fn read(&self) -> Options {
        Options {
            http: self.http.get(),
            https: self.https.get(),
            quic: self.quic.get(),
        }
    }
    pub fn view(&self) -> View {
        let mut group = tile().w_full().p(5.).gap(2.);
        for (protocol, port, signal) in [
            ("HTTP", "TCP 80", &self.http),
            ("HTTPS", "TCP 443", &self.https),
            ("QUIC", "UDP 443", &self.quic),
        ] {
            let value = signal.clone();
            let pressed = signal.clone();
            group = group.child(
                menu_control_view(protocol, port, signal.clone())
                    .pressed_when(move || pressed.get())
                    .on_click(move || {
                        value.set(!value.get());
                    }),
            );
        }
        group
    }
}
fn menu_control_view(protocol: &'static str, port: &'static str, signal: Signal<bool>) -> View {
    component(|cx| menu_control(cx, base_button()))
        .h(44.)
        .px(10.)
        .child(title(protocol, 14.))
        .child(space())
        .child(caption(port, 12., DIM))
        .child(toggle(signal).pointer_events(false))
}
#[cfg(windows)]
const MISSING: &str = "Нет файлов Zapret. Проверьте папку runtime.";
#[cfg(windows)]
const ADMIN: &str = "Для Zapret откройте Feint от имени администратора.";
#[cfg(windows)]
const FAILED: &str = "Запуск Zapret не удался. Проверьте WinDivert и права.";
#[cfg(windows)]
fn folder() -> PathBuf {
    engine::core("sing-box").with_file_name("zapret")
}
#[cfg(windows)]
pub fn available() -> bool {
    let dir = folder();
    [
        "winws.exe",
        "cygwin1.dll",
        "WinDivert.dll",
        "WinDivert64.sys",
    ]
    .iter()
    .all(|f| dir.join(f).is_file())
}
#[cfg(windows)]
fn launch_command() -> Command {
    let dir = folder();
    let mut cmd = Command::new(dir.join("winws.exe"));
    cmd.current_dir(dir)
        .creation_flags(0x08000000)
        .stdin(Stdio::null());
    cmd
}
#[cfg(windows)]
pub(crate) fn elevated() -> bool {
    // SAFETY: the query takes no arguments and returns a BOOL.
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}
#[cfg(windows)]
pub struct Session {
    job: Option<Job>,
    child: Child,
    since: Instant,
}
#[cfg(windows)]
impl Session {
    pub fn start(options: Options) -> Result<Self> {
        if !available() {
            return Err(MISSING);
        }
        if !elevated() {
            return Err(ADMIN);
        }
        let mut cmd = launch_command();
        cmd.args(options.args()?);
        Self::spawn(cmd)
    }
    fn spawn(mut cmd: Command) -> Result<Self> {
        let job = Job::new()?;
        let child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| FAILED)?;
        let mut child = job.own(child)?;
        super::output::attach(&mut child, "Zapret");
        let mut session = Self {
            child,
            job: Some(job),
            since: Instant::now(),
        };
        // winws has no local API. Catch early driver/argument failures, then
        // monitor process health without claiming remote reachability.
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(75));
            if !session.alive() {
                return Err(FAILED);
            }
        }
        Ok(session)
    }
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
    pub fn elapsed(&self) -> u64 {
        self.since.elapsed().as_secs()
    }
}
#[cfg(windows)]
impl Drop for Session {
    fn drop(&mut self) {
        drop(self.job.take());
        let _ = self.child.wait();
    }
}

#[cfg(windows)]
pub fn details(d: &App, cx: &mut Context) -> (View, View) {
    let draft = Draft::new(cx, d.settings.borrow().zapret);
    let restart = available() && !elevated();
    let mut body = column()
        .w_full()
        .px(18.)
        .gap(10.)
        .child(intro(
            "sliders",
            "Zapret",
            if restart {
                "Сайты видят ваш IP. Для запуска нужны права администратора."
            } else {
                "Прямое соединение. Сайты видят ваш IP."
            },
        ))
        .child(draft.view());
    if !available() {
        body = body.child(crate::ui::sheet::copy(MISSING));
    } else if restart {
        let ui = d.clone();
        let data = draft.clone();
        body = body.child(
            action("Сохранить и перезапустить", "shield", false)
                .w_full()
                .on_click(move || {
                    let options = data.read();
                    if let Err(e) = options.args() {
                        ui.note.set(e.into());
                        return;
                    }
                    if ui.save(|s| s.zapret = options) {
                        if crate::app::window::restart_as_admin() {
                            ui.window.close();
                        } else {
                            ui.note.set("Перезапуск отменён.".into());
                        }
                    }
                }),
        );
    }
    let ui = d.clone();
    let submit = action("Сохранить", "tick", true)
        .h(46.)
        .w_full()
        .on_click(move || {
            let options = draft.read();
            if let Err(e) = options.args() {
                ui.note.set(e.into());
                return;
            }
            ui.save(|s| s.zapret = options);
        });
    (body, submit)
}
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    fn variants() -> impl Iterator<Item = Options> {
        (0..8).map(|i| Options {
            http: i & 1 != 0,
            https: i & 2 != 0,
            quic: i & 4 != 0,
        })
    }
    #[test]
    fn only_selected_protocols_are_captured() {
        for o in variants() {
            let count = usize::from(o.http) + usize::from(o.https) + usize::from(o.quic);
            if count == 0 {
                assert!(o.args().is_err());
                continue;
            }
            let args = o.args().unwrap();
            assert_eq!(args.contains(&"--filter-tcp=80"), o.http);
            assert_eq!(args.contains(&"--filter-tcp=443"), o.https);
            assert_eq!(args.contains(&"--filter-udp=443"), o.quic);
            assert_eq!(args.contains(&"--wf-udp=443"), o.quic);
            assert_eq!(args.contains(&"--wf-tcp=80,443"), o.http && o.https);
            assert_eq!(args.contains(&"--wf-tcp=80"), o.http && !o.https);
            assert_eq!(args.contains(&"--wf-tcp=443"), o.https && !o.http);
            assert_eq!(args.iter().filter(|s| **s == "--new").count(), count - 1);
        }
    }
    #[test]
    fn managed_child_stops_with_the_session() {
        // Run only the inert helper test in a second copy of this test binary.
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.env("FEINT_TEST_JOB_CHILD", "1")
            .args(["--exact", "connection::zapret::tests::job_child"]);
        let mut session = Session::spawn(cmd).unwrap();
        assert!(session.alive());
        drop(session.job.take());
        let deadline = Instant::now() + Duration::from_secs(3);
        while session.alive() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(!session.alive());
    }
    #[test]
    fn job_child() {
        if std::env::var_os("FEINT_TEST_JOB_CHILD").is_some() {
            std::thread::sleep(Duration::from_secs(8));
        }
    }
    #[test]
    fn local_mode_checks_permissions_before_spawn() {
        if !elevated() && available() {
            assert!(matches!(Session::start(Options::default()), Err(ADMIN)));
        }
    }
    #[test]
    #[ignore = "requires elevated Windows and the official runtime; no live WinDivert session"]
    fn validate_web_preset() {
        assert!(available());
        assert!(
            elevated(),
            "winws requires administrator rights even for --dry-run"
        );
        for options in variants().skip(1) {
            let status = launch_command()
                .arg("--dry-run")
                .args(options.args().unwrap())
                .status()
                .unwrap();
            assert!(status.success(), "winws dry-run failed: {options:?}");
        }
    }
}
