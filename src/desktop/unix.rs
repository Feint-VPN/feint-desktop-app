use crate::app::App;
use std::fs::{File, OpenOptions};

pub fn acquire() -> Result<File, Box<dyn std::error::Error>> {
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(crate::settings::home()?.join("instance.lock"))?;
    lock.try_lock().map_err(|_| "Feint is already running")?;
    Ok(lock)
}

pub fn bind(cx: &mut zgx_desktop::WindowContext, a: &App) {
    let app = a.clone();
    cx.on_closed(move || app.shutdown());
    let (tx, rx) = std::sync::mpsc::sync_channel(8);
    #[cfg(target_os = "linux")]
    status::start(tx);
    #[cfg(target_os = "macos")]
    status::start(a, tx);
    let owner = std::rc::Rc::downgrade(a);
    let started = std::time::Instant::now();
    a.tasks.spawn(async move {
        let mut last = std::time::SystemTime::now();
        let mut tick = std::time::Instant::now();
        loop {
            zgx::timer::sleep(std::time::Duration::from_millis(200)).await;
            let Some(a) = owner.upgrade() else { break };
            for event in rx.try_iter().take(8) {
                match event {
                    Event::Show => show(&a),
                    Event::Quit => a.window.close(),
                    Event::Available(up) => {
                        if !up && a.tray.get() {
                            show(&a);
                        }
                        a.tray.set(up);
                        if up
                            && std::env::args_os().nth(1).as_deref()
                                == Some(std::ffi::OsStr::new("--startup"))
                            && a.settings.borrow().desktop.hidden
                            && started.elapsed() < std::time::Duration::from_secs(2)
                            && a.sheet.get().is_none()
                            && a.note.is_empty()
                        {
                            a.window.set_visible(false);
                        }
                    }
                }
            }
            let elapsed = last.elapsed().unwrap_or_default();
            if elapsed.saturating_sub(tick.elapsed()).as_secs() >= 3 {
                a.wake();
            }
            last = std::time::SystemTime::now();
            tick = std::time::Instant::now();
        }
    });
    a.launch_preferences();
}

pub fn show(a: &App) {
    a.window.set_visible(true);
    a.window.set_minimized(false);
}

// On X11 and Wayland the clipboard owner must stay alive after copying.
thread_local! {
    static CLIPBOARD: std::cell::RefCell<Option<arboard::Clipboard>> = const {std::cell::RefCell::new(None)};
}
fn clipboard<T>(
    f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
) -> Result<T, arboard::Error> {
    CLIPBOARD.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(arboard::Clipboard::new()?);
        }
        f(slot.as_mut().unwrap())
    })
}
pub fn get_clipboard_string() -> Result<String, arboard::Error> {
    clipboard(|c| c.get_text())
}
pub fn set_clipboard_string(text: &str) -> Result<(), arboard::Error> {
    clipboard(|c| c.set_text(text))
}

#[cfg(target_os = "linux")]
#[path = "status_linux.rs"]
mod status;
#[cfg(target_os = "macos")]
#[path = "status_mac.rs"]
mod status;
enum Event {
    Available(bool),
    Show,
    Quit,
}
pub fn hide_on_close(a: &App) -> bool {
    if a.tray.get() && a.settings.borrow().desktop.to_tray {
        a.window.set_visible(false);
        true
    } else {
        false
    }
}

pub(crate) fn open_link(url: &str) -> bool {
    let launcher = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else {
        "/usr/bin/xdg-open"
    };
    let url = url.to_owned();
    std::thread::Builder::new()
        .spawn(move || {
            let _ = std::process::Command::new(launcher).arg(url).status();
        })
        .is_ok()
}
