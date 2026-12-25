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
