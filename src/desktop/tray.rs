//! UI-thread integration with Explorer, using the existing zgx window.
use crate::app::{App, Desk, Scene};
use std::{
    cell::{Cell, RefCell},
    ptr::null,
    rc::{Rc, Weak},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Shell::*, WindowsAndMessaging::*},
};

const EVENT: u32 = WM_APP + 0x252;
thread_local! {
    static OWNER:RefCell<Weak<Desk>>=const{RefCell::new(Weak::new())};
    static CREATED:Cell<u32>=const{Cell::new(0)};
}
fn notify(hwnd: HWND, action: u32, tip: &str) -> bool {
    // SAFETY: LoadIconW returns a shared handle to our executable's first
    // icon. The shell copies the data; no shell-owned pointer is retained.
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: EVENT,
            // MAKEINTRESOURCEW(1) selects the application icon in build.rs.
            hIcon: LoadIconW(GetModuleHandleW(null()), std::ptr::without_provenance(1)),
            ..Default::default()
        };
        for (c, v) in data.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
            *c = v;
        }
        Shell_NotifyIconW(action, &data) != 0
    }
}
fn label(a: &App) -> String {
    let status = if let Some(task) = a.busy.get() {
        task.label()
    } else if a.blocked.get() {
        "guard.blocked"
    } else if a.online.get() {
        "common.on"
    } else {
        "common.off"
    };
    let mode = match a.settings.borrow().mode {
        crate::settings::Mode::Vpn => "VPN",
        crate::settings::Mode::Proxy => "Proxy",
        crate::settings::Mode::Zapret => "Zapret",
    };
    format!("Feint · {mode} · {}", crate::i18n::t(status))
}
pub fn bind(cx: &mut zgx_desktop::WindowContext, a: &App) {
    OWNER.with(|slot| slot.replace(Rc::downgrade(a)));
    let app = a.clone();
    let guard = cx.ui.runtime.effect(move || {
        app.revision.get();
        let tip = label(&app);
        if app.tray.get() {
            notify(app.hwnd.get(), NIM_MODIFY, &tip);
        }
    });
    let owner = a.clone();
    cx.on_closed(move || {
        drop(guard);
        if owner.tray.replace(false) {
            notify(owner.hwnd.get(), NIM_DELETE, "");
        }
        OWNER.with(|slot| slot.replace(Weak::new()));
        owner.restore_proxy();
    });
}
pub fn attach(hwnd: HWND) {
    let Some(a) = OWNER.with(|s| s.borrow().upgrade()) else {
        return;
    };
    a.hwnd.set(hwnd);
    super::instance::mark(hwnd);
    // SAFETY: Explorer broadcasts this registered message after a restart.
    CREATED.set(unsafe { RegisterWindowMessageW(windows_sys::w!("TaskbarCreated")) });
    a.tray.set(notify(hwnd, NIM_ADD, &label(&a)));
    a.launch_preferences();
}
pub fn show(a: &App) {
    a.window.set_visible(true);
    let hwnd = a.hwnd.get();
    if !hwnd.is_null() {
        // SAFETY: this is our own top-level window on its UI thread.
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
    a.window.request_focus();
}
fn popup(hwnd: HWND, a: &App) {
    let wide = |key: &str| {
        crate::i18n::t(key)
            .encode_utf16()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let connect = if a.blocked.get() {
        wide("guard.unblock_network")
    } else if a.online.get() {
        wide("connection.disconnect")
    } else {
        wide("connection.connect")
    };
    let disabled = if a.busy.get().is_some() || a.sheet.get().is_some() {
        MF_GRAYED
    } else {
        0
    };
    // SAFETY: this private popup is destroyed immediately after selection.
    // The menu receives constant UTF-16 strings and does not own the window.
    let choice = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, MF_STRING, 1, wide("tray.open").as_ptr());
        AppendMenuW(menu, MF_STRING | disabled, 2, connect.as_ptr());
        AppendMenuW(menu, MF_STRING, 3, wide("settings.title").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 4, wide("tray.quit").as_ptr());
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        id
    };
    match choice {
        1 => show(a),
        2 => a.toggle_connection(),
        3 => {
            show(a);
            if a.sheet.get().is_none() {
                a.goto(Scene::Network);
            }
        }
        4 => a.window.close(),
        _ => {}
    }
}
pub fn hide_on_close(a: &App) -> bool {
    if a.tray.get() && a.settings.borrow().desktop.to_tray {
        a.window.set_visible(false);
        true
    } else {
        false
    }
}
pub fn handle(hwnd: HWND, msg: u32, w: usize, l: LPARAM) -> Option<isize> {
    if !matches!(
        msg,
        EVENT
            | super::instance::SHOW
            | WM_COPYDATA
            | WM_CLOSE
            | WM_POWERBROADCAST
            | WM_KILLFOCUS
            | WM_SHOWWINDOW
            | WM_SIZE
    ) && msg != CREATED.get()
    {
        return None;
    }
    let a = OWNER.with(|s| s.borrow().upgrade())?;
    if msg != 0 && msg == CREATED.get() {
        let ok = notify(hwnd, NIM_ADD, &label(&a));
        a.tray.set(ok);
        if !ok {
            show(&a)
        }
        return None;
    }
    match msg {
        WM_KILLFOCUS | WM_SHOWWINDOW if w == 0 || msg == WM_KILLFOCUS => {
            a.ip.hide();
            None
        }
        WM_SIZE if w == SIZE_MINIMIZED as usize => {
            a.ip.hide();
            None
        }
        WM_CLOSE if hide_on_close(&a) => Some(0),
        WM_POWERBROADCAST if w == PBT_APMRESUMEAUTOMATIC as usize => {
            a.wake();
            None
        }
        EVENT => {
            match l as u32 {
                WM_LBUTTONUP => show(&a),
                WM_RBUTTONUP => popup(hwnd, &a),
                _ => {}
            }
            Some(0)
        }
        super::instance::SHOW => {
            show(&a);
            Some(0)
        }
        WM_COPYDATA => {
            show(&a);
            // SAFETY: the incoming buffer is borrowed only during this callback.
            Some(unsafe { super::instance::receive(&a, l) } as isize)
        }
        _ => None,
    }
}
