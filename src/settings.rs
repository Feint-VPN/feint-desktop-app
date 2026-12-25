use crate::{
    profiles::feed::{Profile, Result},
    routing::Rules,
};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::ptr::{null, null_mut};
use std::{fs, path::PathBuf};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Vpn,
    Proxy,
    Zapret,
}
impl Mode {
    // Older encrypted profiles used a boolean named "proxy".
    fn read<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Stored {
            Named(Mode),
            Legacy(bool),
        }
        Ok(match Stored::deserialize(d)? {
            Stored::Named(mode) => mode,
            Stored::Legacy(true) => Self::Proxy,
            Stored::Legacy(false) => Self::Vpn,
        })
    }
}
#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Settings {
    #[serde(skip)]
    pub modified: Option<std::time::SystemTime>,
    #[serde(default)]
    pub experimental: crate::network::experimental::Options,
    #[serde(default)]
    pub english: bool,
    #[serde(default)]
    pub desktop: crate::desktop::Preferences,
    pub profile: Profile,
    #[serde(default)]
    pub others: Vec<Profile>,
    #[serde(default, alias = "proxy", deserialize_with = "Mode::read")]
    pub mode: Mode,
    #[serde(default)]
    pub kill_switch: bool,
    #[serde(default)]
    pub zapret: crate::connection::zapret::Options,
    pub bypass_lan: bool,
    pub rules: Rules,
    pub tail_key: String,
    #[serde(default)]
    pub tail_id: String,
    #[serde(default)]
    pub browser_tail: bool,
}
#[cfg(unix)]
#[path = "desktop/vault.rs"]
mod vault;
#[cfg(unix)]
pub use vault::home;
#[cfg(unix)]
use vault::protect;
#[cfg(unix)]
const STORAGE: &str = "Нет доступа к хранилищу ключей.";
#[cfg(windows)]
const STORAGE: &str = "Нет доступа к защищённому хранилищу Windows.";
#[cfg(windows)]
pub fn home() -> Result<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(STORAGE)?).join("FeintDesktop");
    fs::create_dir_all(&dir).map_err(|_| STORAGE)?;
    Ok(dir)
}
#[cfg(windows)]
pub(crate) fn protect(mut bytes: Vec<u8>, encrypt: bool) -> Result<Vec<u8>> {
    let source = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into().map_err(|_| STORAGE)?,
        pbData: bytes.as_mut_ptr(),
    };
    let mut dst = CRYPT_INTEGER_BLOB::default();
    // DPAPI reads the live input slice and allocates its own output with LocalAlloc.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &source,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut dst,
            )
        } else {
            CryptUnprotectData(
                &source,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut dst,
            )
        };
        if ok == 0 || dst.pbData.is_null() {
            return Err(STORAGE);
        }
        let result = std::slice::from_raw_parts(dst.pbData, dst.cbData as usize).to_vec();
        LocalFree(dst.pbData.cast());
        Ok(result)
    }
}
impl Settings {
    pub fn load() -> Result<Self> {
        let path = home()?.join("profile.bin");
        let modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
        match fs::read(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self {
                mode: if cfg!(windows) {
                    Mode::Vpn
                } else {
                    Mode::Proxy
                },
                ..Self::default()
            }),
            Ok(data) => {
                let mut s: Self =
                    serde_json::from_slice(&protect(data, false)?).map_err(|_| STORAGE)?;
                #[cfg(unix)]
                if s.kill_switch || s.mode == Mode::Zapret || s.desktop.system_proxy {
                    return Err("Настройки требуют Windows.");
                }
                s.modified = modified;
                Ok(s)
            }
            _ => Err(STORAGE),
        }
    }
    // The engine needs only the selected outbound, never the other subscriptions.
    pub fn session(&self) -> Self {
        if self.mode == Mode::Zapret {
            return Self {
                mode: Mode::Zapret,
                zapret: self.zapret,
                ..Default::default()
            };
        }
        Self {
            profile: Profile {
                routes: self.profile.current().cloned().into_iter().collect(),
                ..Default::default()
            },
            mode: self.mode,
            kill_switch: self.mode == Mode::Vpn && self.kill_switch,
            desktop: self.desktop,
            bypass_lan: self.bypass_lan,
            rules: self.rules.clone(),
            tail_key: self.tail_key.clone(),
            tail_id: self.tail_id.clone(),
            browser_tail: self.browser_tail,
            ..Default::default()
        }
    }
    pub fn save(&mut self) -> Result<()> {
        self.save_in(home()?)
    }
    fn save_in(&mut self, dir: PathBuf) -> Result<()> {
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("profile.lock"))
            .map_err(|_| STORAGE)?;
        lock.try_lock()
            .map_err(|_| "Профиль занят. Попробуйте ещё раз.")?;
        let path = dir.join("profile.bin");
        let current = match fs::metadata(&path) {
            Ok(m) => Some(m.modified().map_err(|_| STORAGE)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            _ => return Err(STORAGE),
        };
        if current != self.modified {
            return Err("Профили изменены в другом окне. Откройте Feint заново.");
        }
        let data = protect(serde_json::to_vec(self).map_err(|_| STORAGE)?, true)?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, data)
            .and_then(|_| fs::rename(temp, &path))
            .map_err(|_| STORAGE)?;
        self.modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
        Ok(())
    }
}
#[cfg(test)]
#[test]
fn encrypted_roundtrip() {
    let plain = b"password and subscription".to_vec();
    let enc = protect(plain.clone(), true).unwrap();
    assert_ne!(enc, plain);
    assert_eq!(protect(enc, false).unwrap(), plain);
}
#[test]
fn stale_window_cannot_replace_library() {
    let root = std::env::temp_dir().join(format!("feint-test-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let mut stale = Settings::default();
    let mut first = Settings {
        profile: Profile::parse("hy2://fixture@example.org:443#First").unwrap(),
        ..Default::default()
    };
    first.put(
        Profile::parse("hy2://fixture@second.example.org:443#Next").unwrap(),
        None,
        true,
    );
    first.save_in(root.clone()).unwrap();
    assert!(stale.save_in(root.clone()).is_err());
    first.select_profile(1);
    first.save_in(root.clone()).unwrap();
    let data = protect(fs::read(root.join("profile.bin")).unwrap(), false).unwrap();
    let loaded: Settings = serde_json::from_slice(&data).unwrap();
    assert_eq!(loaded.profiles().count(), 2);
    assert_eq!(loaded.session().profiles().count(), 1);
    assert_eq!(loaded.session().profile.name(), "First");
    fs::remove_file(root.join("profile.bin")).unwrap();
    fs::remove_file(root.join("profile.lock")).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
fn legacy_modes_and_independent_local_session() {
    let mut raw = serde_json::to_value(Settings::default()).unwrap();
    raw.as_object_mut().unwrap().remove("mode");
    for (old, mode) in [(true, Mode::Proxy), (false, Mode::Vpn)] {
        raw["proxy"] = old.into();
        assert_eq!(
            serde_json::from_value::<Settings>(raw.clone())
                .unwrap()
                .mode,
            mode
        );
    }
    let cfg = Settings {
        mode: Mode::Zapret,
        tail_key: "fixture".into(),
        profile: Profile::parse("hy2://fixture@example.org:443#First").unwrap(),
        ..Default::default()
    };
    let restored: Settings = serde_json::from_slice(&serde_json::to_vec(&cfg).unwrap()).unwrap();
    let local = restored.session();
    assert_eq!(local.mode, Mode::Zapret);
    assert!(local.profile.current().is_none() && local.tail_key.is_empty());
    assert!(restored.profile.current().is_some());
}
