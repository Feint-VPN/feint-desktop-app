//! Resolve the advertised exit, without sending a server name or an IP to a GeoIP service.
use crate::{profiles::feed::Route, ui::prelude::*};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};
const FLAGS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/flags.rs"));
static NAMES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let mut names: HashMap<String, String> =
        serde_json::from_str(include_str!("../../assets/flags/names.json")).unwrap();
    for (code, words) in [
        ("ru", "россия москва петербург спб"),
        ("ge", "грузия тбилиси"),
        (
            "de",
            "германия франкфурт берлин нюрнберг düsseldorf frankfurt",
        ),
        ("nl", "нидерланды голландия амстердам"),
        ("fi", "финляндия хельсинки"),
        ("se", "швеция стокгольм"),
        ("fr", "франция париж"),
        ("gb", "великобритания англия лондон uk"),
        ("us", "сша америка usa"),
        ("ca", "канада торонто"),
        ("tr", "турция стамбул istanbul"),
        ("kz", "казахстан алматы астана"),
        ("am", "армения ереван"),
        ("by", "беларусь минск"),
        ("pl", "польша варшава"),
        ("lv", "латвия рига"),
        ("lt", "литва вильнюс"),
        ("ee", "эстония таллин таллинн"),
        ("ua", "украина киев"),
        ("jp", "япония токио"),
        ("sg", "сингапур"),
        ("hk", "гонконг"),
        ("cz", "чехия прага"),
        ("ch", "швейцария цюрих zurich"),
        ("ae", "оаэ дубай dubai"),
        ("es", "испания мадрид"),
        ("it", "италия милан milan"),
        ("at", "австрия вена"),
        ("il", "израиль"),
        ("md", "молдова"),
        ("ro", "румыния"),
        ("bg", "болгария"),
        ("no", "норвегия"),
        ("rs", "сербия"),
        ("hu", "венгрия"),
        ("au", "австралия"),
        ("kr", "корея сеул"),
    ] {
        for word in words.split_whitespace() {
            names.insert(word.into(), code.into());
        }
    }
    names.insert("new york".into(), "us".into());
    names
});

fn find(code: &str) -> Option<usize> {
    FLAGS.binary_search_by_key(&code, |f| f.0).ok()
}
fn locate(label: &str) -> Option<usize> {
    let exit = label.rsplit(['→', '➜', '>', '⇒', '⟶']).next()?.trim();
    let mut chars = exit.chars().rev().peekable();
    while let Some(c) = chars.next() {
        if ('🇦'..='🇿').contains(&c)
            && let Some(&first @ '🇦'..='🇿') = chars.peek()
        {
            let code: String = [first, c]
                .map(|v| (b'a' + (v as u32 - '🇦' as u32) as u8) as char)
                .into_iter()
                .collect();
            if let Some(i) = find(&code) {
                return Some(i);
            }
        }
    }
    let lower = exit.to_lowercase();
    if let Some(code) = NAMES.get(&lower) {
        return find(code);
    }
    for token in exit
        .split(|c: char| !c.is_alphabetic())
        .rev()
        .filter(|s| !s.is_empty())
    {
        let key = token.to_lowercase();
        if let Some(code) = NAMES.get(&key) {
            return find(code);
        }
        if token.len() == 2
            && (token == exit || token.bytes().all(|c| c.is_ascii_uppercase()))
            && let Some(i) = find(&key)
        {
            return Some(i);
        }
    }
    None
}
pub(crate) fn flag(route: &Route, width: f32) -> Option<View> {
    let id = locate(&route.title).or_else(|| locate(route.name()))?;
    let (cc, bytes) = FLAGS[id];
    let flag = SvgData::new(bytes).ok()?;
    Some(
        svg(cc, Arc::new(flag))
            .size(width, width * 0.75)
            .rounded(width * 0.16)
            .pointer_events(false),
    )
}
#[test]
fn recognises_exit_without_guessing_an_ip() {
    for (name, code) in [
        ("RU → GE", "ge"),
        ("🇷🇺 → 🇳🇱 #3", "nl"),
        ("Франкфурт 12", "de"),
        ("New York", "us"),
        ("FR", "fr"),
    ] {
        assert_eq!(locate(name), find(code), "{name}");
    }
    assert!(locate("RU → Unknown").is_none());
    assert!(locate("203.0.113.1").is_none());
    for (cc, bytes) in FLAGS {
        assert!(SvgData::new(*bytes).is_ok(), "{cc}");
    }
}
