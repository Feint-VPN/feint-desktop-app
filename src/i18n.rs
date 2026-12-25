//! Russian source strings serve as message IDs. User data is never interpolated into a key.
use std::{
    collections::HashMap,
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
};
type Catalog = HashMap<String, String>;
static RU: LazyLock<Catalog> =
    LazyLock::new(|| serde_json::from_str(include_str!("../locales/ru.json")).expect("ru.json"));
static EN: LazyLock<Catalog> =
    LazyLock::new(|| serde_json::from_str(include_str!("../locales/en.json")).expect("en.json"));
static ENGLISH: AtomicBool = AtomicBool::new(false);
pub fn select(english: bool) {
    ENGLISH.store(english, Ordering::Relaxed);
}
pub fn t(key: &str) -> String {
    let catalog = if ENGLISH.load(Ordering::Relaxed) {
        &EN
    } else {
        &RU
    };
    catalog.get(key).cloned().unwrap_or_else(|| key.to_owned())
}
#[test]
fn matching_catalogs() {
    assert_eq!(RU.len(), EN.len());
    for key in RU.keys() {
        assert!(!EN[key].is_empty(), "{key}");
        assert_eq!(
            EN[key].matches('{').count(),
            RU[key].matches('{').count(),
            "{key}"
        );
    }
}
