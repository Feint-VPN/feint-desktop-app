//! Keep the compact resize range, but remove maximize from the system menu.
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
    UI::WindowsAndMessaging::{
        EnumThreadWindows, GWL_STYLE, GetWindowLongW, GetWindowTextW, SC_MAXIMIZE, SetWindowLongW,
        WM_NCDESTROY, WM_SYSCOMMAND, WS_MAXIMIZEBOX,
    },
};
pub fn compact(cx: &mut zgx_desktop::WindowContext) {
    // The native window is created after zgx runs the initial view builder.
    let frames = cx.frames.clone();
    cx.tasks.spawn(async move {
        frames.next().await;
        // SAFETY: EnumThreadWindows is synchronous and only enumerates windows
        // owned by this UI thread. The callback never retains a window handle.
        unsafe {
            EnumThreadWindows(GetCurrentThreadId(), Some(compact_window), 0);
        }
    });
    // Programmatic zoom/fullscreen requests can bypass the native style.
    let window = cx.window.clone();
    let zoom = cx.maximized.clone();
    let full = cx.window_info.fullscreen.clone();
    let guard = cx.ui.runtime.effect(move || {
        if zoom.get() {
            window.set_maximized(false);
        }
        if full.get() {
            window.set_fullscreen(false);
        }
    });
    cx.on_closed(move || drop(guard));
}

unsafe extern "system" fn compact_window(hwnd: HWND, _: LPARAM) -> i32 {
    let mut name = [0u16; 32];
    // SAFETY: hwnd belongs to this thread and the buffer length is in UTF-16 units.
    unsafe {
        let n = GetWindowTextW(hwnd, name.as_mut_ptr(), name.len() as i32);
        if name[..n as usize]
            .iter()
            .copied()
            .eq("Feint VPN".encode_utf16())
        {
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            SetWindowLongW(hwnd, GWL_STYLE, style & !(WS_MAXIMIZEBOX as i32));
            // Block native requests before zgx briefly enters the maximized state.
            if SetWindowSubclass(hwnd, Some(compact_proc), 1, 0) != 0 {
                crate::desktop::tray::attach(hwnd);
            }
            return 0;
        }
    }
    1
}

unsafe extern "system" fn compact_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_SYSCOMMAND && w & 0xfff0 == SC_MAXIMIZE as usize {
        return 0;
    }
    if let Some(result) = crate::desktop::tray::handle(hwnd, msg, w, l) {
        return result;
    }
    // SAFETY: this callback runs on the window thread and forwards the original
    // arguments. Remove our own subclass as the native window is destroyed.
    unsafe {
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(compact_proc), id);
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

// Use the Windows minimize gesture. zgx 0.4.1 keeps a programmatic
// set_minimized(true) latched on taskbar restore and stops its frame clock.
pub fn minimize() {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::GetActiveWindow,
        WindowsAndMessaging::{PostMessageW, SC_MINIMIZE, WM_SYSCOMMAND},
    };
    // SAFETY: this click runs on our sole window's UI thread. The active
    // window belongs to that thread and this message carries no pointers.
    unsafe {
        let window = GetActiveWindow();
        if !window.is_null() {
            PostMessageW(window, WM_SYSCOMMAND, SC_MINIMIZE as usize, 0);
        }
    }
}

// Only invoked by the explicit restart button. Never forward a profile,
// command line or link into a process with administrator permissions.
pub fn restart_as_admin() -> bool {
    use std::{os::windows::ffi::OsStrExt, ptr::null};
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::GetActiveWindow, Shell::ShellExecuteW,
        WindowsAndMessaging::SW_SHOWNORMAL,
    };
    let Ok(path) = std::env::current_exe() else {
        return false;
    };
    let utf16: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: Both strings are null-terminated and valid for this synchronous
    // request. ShellExecuteW returns an integer result, not an owned handle.
    unsafe {
        ShellExecuteW(
            GetActiveWindow(),
            windows_sys::w!("runas"),
            utf16.as_ptr(),
            windows_sys::w!("--restart"),
            null(),
            SW_SHOWNORMAL,
        ) as isize
            > 32
    }
}
