//! Explicit opt-in under HKCU. Do not remove another installation's entry.
use crate::profiles::feed::Result;
use std::ptr::null_mut;
use windows_sys::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::*,
    },
    w,
};

const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: *const u16 = w!("FeintDesktop");
const ERROR: &str = "Не удалось изменить автозапуск Windows.";
fn command() -> Result<String> {
    let exe = std::env::current_exe().map_err(|_| ERROR)?;
    let path = exe.to_str().ok_or(ERROR)?;
    let cmd = format!(r#""{path}" --startup"#);
    if cmd.encode_utf16().count() >= 260 {
        return Err("Путь к Feint слишком длинный для автозапуска.");
    }
    Ok(cmd)
}
pub fn enabled() -> Result<bool> {
    let mut buffer = [0u16; 512];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: buffer is writable, size is in bytes, all names are terminated.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND => Ok(false),
        ERROR_SUCCESS => {
            let value = String::from_utf16_lossy(
                &buffer[..buffer.iter().position(|v| *v == 0).unwrap_or(buffer.len())],
            );
            if value != command()? {
                return Err("Автозапуск принадлежит другой копии Feint.");
            }
            Ok(true)
        }
        _ => Err(ERROR),
    }
}
pub fn set(enable: bool) -> Result<()> {
    if enabled()? == enable {
        return Ok(());
    }
    // SAFETY: terminated wide strings live through the registry calls.
    let status = unsafe {
        if enable {
            let value: Vec<_> = command()?.encode_utf16().chain([0]).collect();
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        }
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(ERROR)
    }
}
