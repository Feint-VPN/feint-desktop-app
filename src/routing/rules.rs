use crate::profiles::feed::Result;
use serde::{Deserialize, Serialize};
#[derive(Default, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Rules {
    #[serde(default)]
    pub sets: Vec<super::Set>,
    pub only: bool,
    pub domains: Vec<String>,
    pub apps: Vec<String>,
}
impl Rules {
    pub fn parse(only: bool, domains: &str, apps: &str) -> Result<Self> {
        fn list(raw: &str) -> Result<Vec<String>> {
            if raw.len() > 4096 {
                return Err("Не больше 4 096 символов в каждом поле.");
            }
            Ok(raw
                .split([',', '\n'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect())
        }
        let domains = list(domains)?;
        let apps = list(apps)?;
        if only && domains.is_empty() && apps.is_empty() {
            return Err("Для режима «Только список» добавьте домен или программу.");
        }
        if domains.iter().any(|d| {
            d.len() > 253
                || d.split('.').any(|p| {
                    p.is_empty()
                        || p.len() > 63
                        || !p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
        }) {
            return Err("Укажите домен без протокола и пути, например example.org.");
        }
        if apps.iter().any(|s| {
            (cfg!(windows) && !s.to_ascii_lowercase().ends_with(".exe"))
                || s.contains(['/', '\\', ':', '*', '?'])
        }) {
            return Err(if cfg!(windows) {
                "Укажите имя файла программы, например firefox.exe."
            } else {
                "Укажите имя процесса."
            });
        }
        Ok(Self {
            sets: Vec::new(),
            only,
            domains,
            apps,
        })
    }
}
