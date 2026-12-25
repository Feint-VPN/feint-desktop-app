//! One owner per profile directory. A second copy can raise the first window
//! or offer one import link for confirmation. It can never request a connection.
use crate::{
    app::{App, Sheet},
    profiles,
    settings::home,
};
use std::{
    fs::{File, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM},
    System::{
        DataExchange::COPYDATASTRUCT,
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    },
    UI::WindowsAndMessaging::*,
};
pub const SHOW: u32 = WM_APP + 0x251;
const IMPORT: usize = 0x46544C4B;
const LIMIT: usize = 32 * 1024;

fn property() -> Vec<u16> {
    let mut hasher = DefaultHasher::new();
    home().unwrap_or_default().hash(&mut hasher);
    format!("Feint.Desktop.{:016x}", hasher.finish())
        .encode_utf16()
        .chain([0])
        .collect()
}
pub fn mark(hwnd: HWND) {
    // SAFETY: hwnd is owned by this UI thread, SetProp copies the property name.
    unsafe {
        SetPropW(hwnd, property().as_ptr(), hwnd);
    }
}
struct Target {
    key: Vec<u16>,
    hwnd: HWND,
}
unsafe extern "system" fn find(hwnd: HWND, data: LPARAM) -> i32 {
    // SAFETY: synchronous EnumWindows callback, caller owns the target.
    unsafe {
        let target = &mut *(data as *mut Target);
        if GetPropW(hwnd, target.key.as_ptr()) == hwnd {
            target.hwnd = hwnd;
            return 0;
        }
    }
    1
}
fn same_binary(hwnd: HWND) -> bool {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    let mut pid = 0;
    let mut path = vec![0u16; 32768];
    let mut len = path.len() as u32;
    // SAFETY: QueryFullProcessImageNameW writes at most len characters.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        ok != 0
            && std::env::current_exe().ok()
                == Some(PathBuf::from(OsString::from_wide(&path[..len as usize])))
    }
}
fn forward(hwnd: HWND, link: Option<String>) -> bool {
    let Some(link) = link else {
        // SAFETY: this custom message carries no external data.
        return unsafe { PostMessageW(hwnd, SHOW, 0, 0) != 0 };
    };
    if link.len() > LIMIT || !same_binary(hwnd) {
        return false;
    }
    let data = COPYDATASTRUCT {
        dwData: IMPORT,
        cbData: link.len() as u32,
        lpData: link.as_ptr().cast_mut().cast(),
    };
    let mut accepted = 0;
    // SAFETY: Windows copies the bytes synchronously for WM_COPYDATA.
    unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            0,
            (&raw const data) as isize,
            SMTO_ABORTIFHUNG,
            1800,
            &mut accepted,
        ) != 0
            && accepted == 1
    }
}
pub unsafe fn receive(a: &App, l: LPARAM) -> bool {
    if l == 0 || a.busy.get().is_some() || a.online.get() || a.sheet.get().is_some() {
        return false;
    }
    // SAFETY: only called from the window procedure while the OS-provided
    // WM_COPYDATA payload is alive. Copy validated UTF-8 before returning.
    let msg = unsafe { &*(l as *const COPYDATASTRUCT) };
    if msg.dwData != IMPORT || msg.lpData.is_null() || msg.cbData as usize > LIMIT {
        return false;
    }
    let data = unsafe { std::slice::from_raw_parts(msg.lpData.cast::<u8>(), msg.cbData as usize) };
    let Ok(url) = std::str::from_utf8(data) else {
        return false;
    };
    if !url.starts_with("feint://import/") || url.contains('\0') {
        return false;
    }
    a.incoming.replace(Some(url.to_owned()));
    a.open(Sheet::Import);
    true
}
pub fn acquire() -> std::io::Result<Option<File>> {
    let dir = home().map_err(std::io::Error::other)?;
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.join("desktop.lock"))?;
    let restarting = std::env::args_os().nth(1).is_some_and(|s| s == "--restart");
    let mut target = Target {
        key: property(),
        hwnd: std::ptr::null_mut(),
    };
    for _ in 0..50 {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(std::fs::TryLockError::WouldBlock) => {}
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
        if !restarting {
            // SAFETY: target is valid for this synchronous enumeration.
            unsafe {
                EnumWindows(Some(find), (&raw mut target) as isize);
            }
            if !target.hwnd.is_null() {
                if forward(target.hwnd, profiles::incoming()) {
                    return Ok(None);
                }
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // SAFETY: both messages are constant, null-terminated strings.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            windows_sys::w!(
                "Feint уже запущен. Завершите текущее действие и откройте ссылку снова."
            ),
            windows_sys::w!("Feint"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
    Ok(None)
}
