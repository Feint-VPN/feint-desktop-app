//! Accept the short-lived sign-in URI only from the Tailscale endpoint log.
use crate::{
    app::{App, Sheet},
    ui::{
        prelude::*,
        sheet::{copy, intro},
    },
};
use std::sync::Mutex;
static LOGIN: Mutex<Option<String>> = Mutex::new(None);
const PREFIX: &str = "https://login.tailscale.com/a/";
fn login(line: &str) -> Option<String> {
    let (_, suffix) = line.split_once(PREFIX)?;
    let token = suffix.split([' ', '\t', '\x1b', '\r', '\n']).next()?;
    ((5..=128).contains(&token.len())
        && token
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
    .then(|| format!("{PREFIX}{token}"))
}
pub(crate) fn capture(line: &str) {
    if line.contains("Waiting for authentication: ")
        && let Some(url) = login(line)
        && let Ok(mut slot) = LOGIN.lock()
    {
        *slot = Some(url);
    }
}
pub fn clear() {
    if let Ok(mut slot) = LOGIN.lock() {
        slot.take();
    }
}
pub fn check(a: &App) {
    if !a.settings.borrow().browser_tail {
        return;
    }
    if let Some(link) = LOGIN.lock().ok().and_then(|mut slot| slot.take()) {
        a.tail_login.set(Some(link));
        if a.sheet.get().is_none() {
            a.open(Sheet::Tail);
        } else {
            a.note
                .set("Для входа откройте Tailscale в настройках подключения.".into());
        }
    }
}
fn open(url: &str) -> bool {
    if login(url).as_deref() != Some(url) {
        return false;
    }
    #[cfg(unix)]
    {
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
    #[cfg(windows)]
    let wide: Vec<_> = url.encode_utf16().chain([0]).collect();
    // Validated HTTPS URL, no command interpreter or arguments.
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::core::w!("open"),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        ) as isize
            > 32
    }
}
pub fn form(d: &App, cx: &mut Context) -> (View, View) {
    let config = d.settings.borrow();
    let enabled = config.browser_tail || !config.tail_key.is_empty();
    let key = cx.state(String::new());
    let ui = d.clone();
    let mut panel = column().w_full().px(18.).gap(11.).child(intro(
        "net",
        "Tailscale",
        "Открывайте устройства своей сети по адресу 100.x.x.x через Feint.",
    ));
    if enabled {
        let watch = d.clone();
        let owner = d.clone();
        panel = panel.child(morph(
            move || watch.tail_login.get().is_some(),
            move |pending, _| {
                if !pending {
                    return copy("При первом подключении Feint предложит вход. Удалить устройство можно в консоли Tailscale.");
                }
                let a = owner.clone();
                action("Войти в браузере", "external", true).on_click(move || {
                    if a.tail_login.get().is_some_and(|url| open(&url)) {
                        a.tail_login.set(None);
                        a.sheet.set(None);
                    } else {
                        a.note.set("Не удалось открыть браузер.".into());
                    }
                })
            },
        ));
    } else {
        let advanced = cx.state(false);
        let reveal = advanced.clone();
        let data = key.clone();
        let owner = d.clone();
        panel = panel.child(morph(
            move || advanced.get(),
            move |show_key, _| {
                let next = reveal.clone();
                let text = data.clone();
                let row = column().gap(8.);
                if show_key {
                    row.child(secret_field(&owner, None, "Ключ устройства (необязательно)", data.clone(), None))
                        .child(action("Войти в браузере", "external", false).on_click(move || {
                            text.set(String::new());
                            next.set(false);
                        }))
                } else {
                    row.child(copy("Включите Tailscale, подключитесь к VPN или Proxy и подтвердите вход в браузере."))
                        .child(action("Использовать ключ устройства", "password", false).on_click(move || {
                            next.set(true);
                        }))
                }
            },
        ));
    }
    let submit = action(
        if enabled {
            "Выключить Tailscale"
        } else {
            "Включить Tailscale"
        },
        "net",
        !enabled,
    )
    .on_click(move || {
        let value = key.get().trim().to_owned();
        if !value.is_empty() && !value.starts_with("tskey-auth-") {
            ui.note
                .set("Нужен ключ устройства tskey-auth или пустое поле.".into());
            return;
        }
        if ui.save(|s| {
            s.browser_tail = !enabled && value.is_empty();
            s.tail_key = value;
            s.tail_id = if enabled {
                String::new()
            } else {
                uuid::Uuid::new_v4().simple().to_string()
            };
        }) && !enabled
            && !ui.online.get()
        {
            ui.note
                .set("Подключитесь к VPN или Proxy для запуска Tailscale.".into());
        }
    });
    (panel, submit)
}
#[test]
fn login_accepts_only_the_expected_host_and_path() {
    assert!(login("https://login.tailscale.com.evil/a/123456").is_none());
    assert!(login("https://login.tailscale.com/a/123456?next=evil").is_none());
    assert_eq!(
        login("login: https://login.tailscale.com/a/abc123").unwrap(),
        "https://login.tailscale.com/a/abc123"
    );
}
