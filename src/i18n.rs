//! Stable message IDs with English as the default and fallback.
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
};

type Catalog = HashMap<String, String>;

struct Language {
    code: &'static str,
    name: &'static str,
    messages: LazyLock<Catalog>,
}

macro_rules! language {
    ($code:literal, $name:literal) => {
        Language {
            code: $code,
            name: $name,
            messages: LazyLock::new(|| {
                serde_json::from_str(include_str!(concat!("../locales/", $code, ".json")))
                    .expect(concat!("invalid locale: ", $code))
            }),
        }
    };
}

// The first catalog is the fallback. Only codes are persisted, never indices.
static LANGUAGES: [Language; 4] = [
    language!("en", "English"),
    language!("de", "Deutsch"),
    language!("es", "Español"),
    language!("ru", "Русский"),
];
static CURRENT: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Locale(usize);

impl Locale {
    pub fn all() -> impl Iterator<Item = Self> {
        (0..LANGUAGES.len()).map(Self)
    }

    pub fn name(self) -> &'static str {
        LANGUAGES[self.0].name
    }

    pub(crate) fn from_code(code: &str) -> Self {
        Self::all()
            .find(|lang| LANGUAGES[lang.0].code.eq_ignore_ascii_case(code))
            .unwrap_or_default()
    }

    fn translate(self, key: &str) -> String {
        LANGUAGES[self.0]
            .messages
            .get(key)
            .or_else(|| LANGUAGES[0].messages.get(key))
            .cloned()
            .unwrap_or_else(|| key.to_owned())
    }
}

impl Serialize for Locale {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(LANGUAGES[self.0].code)
    }
}

impl<'de> Deserialize<'de> for Locale {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Stored {
            Code(String),
            Legacy(bool),
        }
        Ok(match Stored::deserialize(d)? {
            Stored::Code(code) => Self::from_code(&code),
            Stored::Legacy(true) => Self::default(),
            Stored::Legacy(false) => Self::from_code("ru"),
        })
    }
}

pub fn select(locale: Locale) {
    CURRENT.store(locale.0, Ordering::Relaxed);
}

pub fn t(key: &str) -> String {
    Locale(CURRENT.load(Ordering::Relaxed)).translate(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use serde_json::{from_value, json, to_value};

    #[test]
    fn settings_store_codes_and_read_legacy_preferences() {
        let mut saved = to_value(Settings::default()).unwrap();
        assert_eq!(saved["locale"], "en");
        saved.as_object_mut().unwrap().remove("locale");
        assert_eq!(
            from_value::<Settings>(saved.clone()).unwrap().locale.name(),
            "English"
        );
        for (old, code) in [(true, "en"), (false, "ru")] {
            saved["english"] = json!(old);
            let restored = to_value(from_value::<Settings>(saved.clone()).unwrap()).unwrap();
            assert_eq!(restored["locale"], code);
            assert!(restored.get("english").is_none());
        }
        for locale in Locale::all() {
            assert_eq!(from_value::<Locale>(json!(locale)).unwrap(), locale);
        }
        assert_eq!(
            Locale::from_code("unknown").translate("common.save"),
            "Save"
        );
        assert_eq!(
            Locale::from_code("ru").translate("common.save"),
            "Сохранить"
        );
    }

    fn placeholders(s: &str) -> Vec<&str> {
        let mut args: Vec<_> = s
            .split('{')
            .skip(1)
            .map(|part| part.split_once('}').expect("unclosed placeholder").0)
            .collect();
        assert_eq!(args.len(), s.matches('}').count());
        args.sort_unstable();
        args
    }

    #[test]
    fn matching_catalogs() {
        let english = &*LANGUAGES[0].messages;
        for lang in &LANGUAGES {
            assert_eq!(lang.messages.len(), english.len(), "{}", lang.code);
            for (key, source) in english {
                assert!(
                    key.contains('.')
                        && key
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b"._".contains(&b)),
                    "{key}"
                );
                let message = &lang.messages[key];
                assert!(!message.trim().is_empty(), "{} {key}", lang.code);
                assert_eq!(
                    placeholders(message),
                    placeholders(source),
                    "{} {key}",
                    lang.code
                );
            }
        }
    }
}
