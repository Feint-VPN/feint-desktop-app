//! Own only the current user's default WinINet proxy while a local listener is ready.
use crate::{
    profiles::feed::Result,
    settings::{home, protect},
};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, ptr::null};
use windows_sys::Win32::{Foundation::GlobalFree, Networking::WinInet::*};

const READ: &str = "Не удалось прочитать прокси Windows.";
const WRITE: &str = "Не удалось настроить прокси Windows.";
const RECOVER: &str = "Проверьте прокси Windows. Восстановление не завершено.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Config {
    flags: u32,
    server: Vec<u16>,
}
impl Config {
    fn local(address: std::net::SocketAddrV4) -> Self {
        Self {
            flags: PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY,
            server: address.to_string().encode_utf16().collect(),
        }
    }
}
trait Backend {
    fn read(&self) -> Result<Config>;
    fn write(&self, config: &Config) -> Result<()>;
}
struct Windows;

fn list(options: &mut [INTERNET_PER_CONN_OPTIONW]) -> INTERNET_PER_CONN_OPTION_LISTW {
    INTERNET_PER_CONN_OPTION_LISTW {
        dwSize: size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
        dwOptionCount: options.len() as u32,
        pOptions: options.as_mut_ptr(),
        ..Default::default()
    }
}
impl Backend for Windows {
    fn read(&self) -> Result<Config> {
        let mut options = [INTERNET_PER_CONN_OPTIONW::default(); 2];
        options[0].dwOption = INTERNET_PER_CONN_FLAGS_UI;
        options[1].dwOption = INTERNET_PER_CONN_PROXY_SERVER;
        let mut data = list(&mut options);
        let mut size = data.dwSize;
        // SAFETY: the two tagged options and list live through the synchronous
        // WinINet query. WinINet returns a GlobalAlloc-owned UTF-16 server.
        unsafe {
            let ok = InternetQueryOptionW(
                null(),
                INTERNET_OPTION_PER_CONNECTION_OPTION,
                (&raw mut data).cast(),
                &mut size,
            );
            let ptr = options[1].Value.pszValue;
            let mut server = Vec::new();
            if !ptr.is_null() {
                while server.len() < 32768 && *ptr.add(server.len()) != 0 {
                    server.push(*ptr.add(server.len()));
                }
                GlobalFree(ptr.cast());
            }
            if ok == 0 || server.len() >= 32768 {
                return Err(READ);
            }
            Ok(Config {
                flags: options[0].Value.dwValue,
                server,
            })
        }
    }
    fn write(&self, value: &Config) -> Result<()> {
        // Leave the user's bypass list and PAC URL untouched. Restore their
        // original enable flags using FLAGS, as required by WinINet.
        let mut server = value.server.clone();
        server.push(0);
        let mut options = [INTERNET_PER_CONN_OPTIONW::default(); 2];
        options[0].dwOption = INTERNET_PER_CONN_FLAGS;
        options[0].Value.dwValue = value.flags;
        options[1].dwOption = INTERNET_PER_CONN_PROXY_SERVER;
        options[1].Value.pszValue = server.as_mut_ptr();
        let data = list(&mut options);
        // SAFETY: null HINTERNET addresses the current user's default settings.
        // Pointers to options and their UTF-16 storage remain valid until return.
        unsafe {
            if InternetSetOptionW(
                null(),
                INTERNET_OPTION_PER_CONNECTION_OPTION,
                (&raw const data).cast(),
                data.dwSize,
            ) == 0
            {
                return Err(WRITE);
            }
            InternetSetOptionW(null(), INTERNET_OPTION_SETTINGS_CHANGED, null(), 0);
            InternetSetOptionW(null(), INTERNET_OPTION_REFRESH, null(), 0);
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Backup {
    before: Config,
    applied: Config,
}

fn recover_from(path: &Path, system: &impl Backend) -> Result<()> {
    let data = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        _ => return Err(RECOVER),
    };
    let backup: Backup = serde_json::from_slice(&protect(data, false)?).map_err(|_| RECOVER)?;
    // A user or another client may have taken over since we connected.
    if system.read()? == backup.applied {
        system.write(&backup.before).map_err(|_| RECOVER)?;
        if system.read()? != backup.before {
            return Err(RECOVER);
        }
    }
    fs::remove_file(path).map_err(|_| RECOVER)
}

fn apply(path: &Path, system: &impl Backend, address: std::net::SocketAddrV4) -> Result<()> {
    recover_from(path, system)?;
    let backup = Backup {
        before: system.read()?,
        applied: Config::local(address),
    };
    let data = protect(serde_json::to_vec(&backup).map_err(|_| WRITE)?, true)?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)
        .and_then(|_| fs::rename(tmp, path))
        .map_err(|_| WRITE)?;
    if system.write(&backup.applied).is_err()
        || system.read().ok().as_ref() != Some(&backup.applied)
    {
        recover_from(path, system)?;
        return Err(WRITE);
    }
    Ok(())
}
pub fn recover() -> Result<()> {
    recover_from(&home()?.join("proxy.bin"), &Windows)
}
pub fn enable(address: std::net::SocketAddrV4) -> Result<()> {
    apply(&home()?.join("proxy.bin"), &Windows, address)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    struct Fake {
        value: RefCell<Config>,
        fail: Cell<bool>,
    }
    impl Backend for Fake {
        fn read(&self) -> Result<Config> {
            Ok(self.value.borrow().clone())
        }
        fn write(&self, c: &Config) -> Result<()> {
            self.value.replace(c.clone());
            if self.fail.replace(false) {
                Err(WRITE)
            } else {
                Ok(())
            }
        }
    }
    #[test]
    fn failed_restore_is_retried_on_next_launch() {
        let path = std::env::temp_dir().join(format!("feint-{}.bin", uuid::Uuid::new_v4()));
        let start = Config {
            flags: PROXY_TYPE_DIRECT,
            server: vec![],
        };
        let fake = Fake {
            value: RefCell::new(start.clone()),
            fail: Cell::new(false),
        };
        apply(&path, &fake, crate::desktop::Preferences::default().address).unwrap();
        fake.fail.set(true);
        assert_eq!(recover_from(&path, &fake), Err(RECOVER));
        assert!(path.exists());
        recover_from(&path, &fake).unwrap();
        assert_eq!(fake.read().unwrap(), start);
        assert!(!path.exists());
    }
    #[test]
    fn backup_rollback_and_external_change() {
        let path = std::env::temp_dir().join(format!("feint-{}.bin", uuid::Uuid::new_v4()));
        let start = Config {
            flags: PROXY_TYPE_AUTO_DETECT | PROXY_TYPE_DIRECT,
            server: "previous.example:42".encode_utf16().collect(),
        };
        let fake = Fake {
            value: RefCell::new(start.clone()),
            fail: Cell::new(true),
        };
        assert!(apply(&path, &fake, crate::desktop::Preferences::default().address).is_err());
        assert_eq!(fake.read().unwrap(), start);
        apply(&path, &fake, crate::desktop::Preferences::default().address).unwrap();
        assert_eq!(
            fake.read().unwrap(),
            Config::local(crate::desktop::Preferences::default().address)
        );
        recover_from(&path, &fake).unwrap();
        assert_eq!(fake.read().unwrap(), start);
        apply(&path, &fake, crate::desktop::Preferences::default().address).unwrap();
        let external = Config {
            flags: PROXY_TYPE_DIRECT,
            server: vec![],
        };
        fake.write(&external).unwrap();
        recover_from(&path, &fake).unwrap();
        assert_eq!(fake.read().unwrap(), external);
        assert!(!path.exists());
    }
}
