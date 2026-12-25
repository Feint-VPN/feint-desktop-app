//! Import native rule sets without putting large lists in the token editor.
use crate::{
    app::{App, Sheet},
    connection::engine,
    profiles::feed::Result,
    settings::home,
    ui::prelude::*,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
const MAX: u64 = 8 * 1024 * 1024;
const BAD: &str = "rules.invalid";
const PAGE: usize = 2;
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Set {
    name: String,
    hash: String,
}
fn directory() -> Result<PathBuf> {
    let dir = home()?.join("rule-sets");
    fs::create_dir_all(&dir).map_err(|_| BAD)?;
    Ok(dir)
}
fn read(path: &Path) -> Result<Vec<u8>> {
    let f = fs::File::open(path).map_err(|_| BAD)?;
    if !f.metadata().map_err(|_| BAD)?.is_file() {
        return Err(BAD);
    }
    limited(f)
}
fn limited(input: impl Read) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    input
        .take(MAX + 1)
        .read_to_end(&mut data)
        .map_err(|_| BAD)?;
    if data.is_empty() || data.len() as u64 > MAX {
        return Err(BAD);
    }
    Ok(data)
}
impl Set {
    pub fn path(&self) -> Result<PathBuf> {
        if self.hash.len() != 64 || !self.hash.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(BAD);
        }
        let file = directory()?.join(format!("{}.srs", self.hash));
        if format!("{:x}", Sha256::digest(read(&file)?)) != self.hash {
            return Err(BAD);
        }
        Ok(file)
    }
}
fn source(data: &[u8]) -> Result<Vec<u8>> {
    let mut domains = Vec::new();
    let mut networks = Vec::new();
    for line in std::str::from_utf8(data)
        .map_err(|_| BAD)?
        .trim_start_matches('\u{feff}')
        .lines()
    {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if domains.len() + networks.len() >= 100_000 {
            return Err(BAD);
        }
        let addr = line.split('/').next().unwrap_or("");
        if let Ok(ip) = addr.parse::<std::net::IpAddr>() {
            let bits = if ip.is_ipv4() { 32 } else { 128 };
            let prefix = if let Some((_, mask)) = line.split_once('/') {
                mask.parse::<u8>().map_err(|_| BAD)?
            } else {
                bits
            };
            if prefix > bits {
                return Err(BAD);
            }
            networks.push(format!("{ip}/{prefix}"));
        } else {
            let d = line.trim_start_matches("*.").trim_start_matches('.');
            if d.len() > 253
                || d.split('.').any(|p| {
                    p.is_empty()
                        || p.len() > 63
                        || !p.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                })
            {
                return Err(BAD);
            }
            domains.push(d.to_ascii_lowercase());
        }
    }
    let mut rules = Vec::new();
    if !domains.is_empty() {
        rules.push(serde_json::json!({"domain_suffix":domains}));
    }
    if !networks.is_empty() {
        rules.push(serde_json::json!({"ip_cidr":networks}));
    }
    if rules.is_empty() {
        return Err(BAD);
    }
    serde_json::to_vec(&serde_json::json!({"version":3,"rules":rules})).map_err(|_| BAD)
}
fn remote(name: &str) -> Result<String> {
    let Some((kind, tag)) = name.split_once(':') else {
        return Err("rules.example");
    };
    if !matches!(kind, "geoip" | "geosite")
        || tag.is_empty()
        || tag.len() > 70
        || !tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'@'))
    {
        return Err(BAD);
    }
    Ok(format!(
        "https://raw.githubusercontent.com/SagerNet/sing-{kind}/rule-set/{kind}-{tag}.srs"
    ))
}
fn command() -> Command {
    let mut c = Command::new(engine::core("sing-box"));
    #[cfg(windows)]
    c.creation_flags(0x08000000);
    c.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .arg("rule-set");
    c
}
fn install(dir: &Path, name: String, ext: &str, data: Vec<u8>) -> Result<Set> {
    let id = uuid::Uuid::new_v4();
    let input = dir.join(format!("{id}.json"));
    let binary = dir.join(format!("{id}.srs"));
    let result = (|| {
        match ext {
            "srs" => fs::write(&binary, data).map_err(|_| BAD)?,
            "txt" | "json" => {
                let json = if ext == "txt" { source(&data)? } else { data };
                fs::write(&input, json).map_err(|_| BAD)?;
                if !command()
                    .arg("compile")
                    .arg(&input)
                    .arg("-o")
                    .arg(&binary)
                    .status()
                    .is_ok_and(|s| s.success())
                {
                    return Err(BAD);
                }
            }
            _ => return Err(BAD),
        }
        let bytes = read(&binary)?;
        if !bytes.starts_with(b"SRS")
            || !command()
                .args(["match", "-f", "binary"])
                .arg(&binary)
                .arg("192.0.2.1")
                .status()
                .is_ok_and(|s| s.success())
        {
            return Err(BAD);
        }
        let hash = format!("{:x}", Sha256::digest(bytes));
        fs::rename(&binary, dir.join(format!("{hash}.srs"))).map_err(|_| BAD)?;
        Ok(Set { name, hash })
    })();
    let _ = fs::remove_file(input);
    let _ = fs::remove_file(binary);
    result
}
fn import(path: Option<PathBuf>, query: String) -> Result<Set> {
    let dir = directory()?;
    if let Some(path) = path {
        let ext = path
            .extension()
            .and_then(|v| v.to_str())
            .ok_or(BAD)?
            .to_ascii_lowercase();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .take(80)
            .collect();
        return install(&dir, name, &ext, read(&path)?);
    }
    let name = query.trim().to_ascii_lowercase();
    let url = remote(&name)?;
    let response = reqwest::blocking::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| BAD)?
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| "rules.unavailable")?;
    install(&dir, name, "srs", limited(response)?)
}
pub(super) fn button(a: &App) -> View {
    let count = a.rule_sets.clone();
    let open = a.clone();
    hit()
        .veil()
        .h(44.)
        .px(15.)
        .child(icon("import", INK, 18.))
        .child(title("rules.title", 14.))
        .child(space())
        .child(changing(
            move || format!("GeoIP · {}", count.with(Vec::len)),
            13.,
            DIM,
        ))
        .child(icon("arrow", DIM, 15.))
        .on_click(move || open.open(Sheet::RuleSets))
}
pub(crate) fn form(d: &App, cx: &mut Context) -> (View, View) {
    let query = cx.state(String::new());
    let busy = cx.state(false);
    let page = cx.state(0usize);
    let list = d.rule_sets.clone();
    let watch = list.clone();
    let cursor = page.clone();
    let pages = page.clone();
    let entries = morph(
        move || (watch.get(), cursor.get()),
        move |(sets, idx), _| {
            let at = idx.min(sets.len().saturating_sub(1) / PAGE);
            let mut rows = column().gap(3.);
            for (i, set) in sets.iter().enumerate().skip(at * PAGE).take(PAGE) {
                let owner = list.clone();
                let pos = pages.clone();
                let id = set.hash.clone();
                rows = rows.child(
                    row()
                        .h(36.)
                        .items_center()
                        .child(raw_text(&set.name, 14., INK).w(0.).grow().truncate())
                        .child(tool("common.delete", "close").on_click(move || {
                            if owner.with(|s| s.get(i).is_some_and(|v| v.hash == id)) {
                                owner.update(|v| {
                                    v.remove(i);
                                });
                                pos.set(at.min(owner.with(Vec::len).saturating_sub(1) / PAGE));
                            }
                        })),
                );
            }
            if sets.len() > PAGE {
                let back = pages.clone();
                let next = pages.clone();
                rows =
                    rows.child(
                        row()
                            .items_center()
                            .child(tool("common.back", "left").disabled(at == 0).on_click(
                                move || {
                                    back.set(at.saturating_sub(1));
                                },
                            ))
                            .child(space())
                            .child(caption(
                                format!("{} / {}", at + 1, sets.len().div_ceil(PAGE)),
                                13.,
                                DIM,
                            ))
                            .child(space())
                            .child(
                                tool("common.next", "arrow")
                                    .disabled((at + 1) * PAGE >= sets.len())
                                    .on_click(move || {
                                        next.set(at + 1);
                                    }),
                            ),
                    );
            }
            rows
        },
    );
    let desk = d.clone();
    let pending = busy.clone();
    let text = query.clone();
    let alive = std::rc::Rc::new(());
    let start = move |file: bool| {
        if pending.get() {
            return;
        }
        if desk.rule_sets.with(Vec::len) >= 12 {
            desk.note.set("rules.limit".into());
            return;
        }
        let path = if file {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("GeoIP / GeoSite", &["srs", "json", "txt"])
                .pick_file()
            else {
                return;
            };
            Some(path)
        } else {
            None
        };
        let raw = text.get();
        let (tx, rx) = futures_channel::oneshot::channel();
        pending.set(true);
        let _ = std::thread::Builder::new()
            .name("rule-set".into())
            .spawn(move || {
                let _ = tx.send(import(path, raw));
            });
        let ui = desk.clone();
        let loading = pending.clone();
        let input = text.clone();
        let pos = page.clone();
        let mounted = std::rc::Rc::downgrade(&alive);
        desk.tasks.spawn(async move {
            let result = rx.await.unwrap_or(Err(BAD));
            if mounted.upgrade().is_none() || ui.sheet.get() != Some(Sheet::RuleSets) {
                return;
            }
            loading.set(false);
            match result {
                Err(e) => ui.note.set(e.into()),
                Ok(set) => {
                    ui.rule_sets.update(|v| {
                        v.retain(|prev| prev.hash != set.hash && prev.name != set.name);
                        v.push(set);
                    });
                    pos.set(ui.rule_sets.with(Vec::len).saturating_sub(1) / PAGE);
                    input.set(String::new());
                }
            }
        });
    };
    let choose = start.clone();
    let mut quick = row().gap(8.);
    for (label, tag) in [
        ("GeoIP · RU", "geoip:ru"),
        ("GeoSite · YouTube", "geosite:youtube"),
    ] {
        let q = query.clone();
        let pick = start.clone();
        let loading = busy.clone();
        quick = quick.child(
            action(label, "", false)
                .grow()
                .h(35.)
                .disabled_when(move || loading.get())
                .on_click(move || {
                    q.set(tag.into());
                    pick(false);
                }),
        );
    }
    let panel = column()
        .px(18.)
        .gap(9.)
        .child(title("rules.title", 19.).pt(10.).pb(4.))
        .child(crate::ui::sheet::copy("rules.hint"))
        .child(quick)
        .child(input("rules.set", "geoip:ru", query, false))
        .child(
            row()
                .gap(8.)
                .child(
                    action("common.file", "folder", false)
                        .grow()
                        .on_click(move || choose(true)),
                )
                .child(
                    hit()
                        .veil()
                        .grow()
                        .h(42.)
                        .child(morph(
                            move || busy.get(),
                            |busy, _| {
                                if busy {
                                    crate::ui::progress::dots("common.import", false)
                                } else {
                                    title("common.download", 14.)
                                }
                            },
                        ))
                        .on_click(move || start(false)),
                ),
        )
        .child(entries);
    let close = d.clone();
    (
        panel,
        action("common.done", "tick", true).on_click(move || {
            close.note.set(String::new());
            close.sheet.set(None);
        }),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_large_lists_and_rejects_bad_inputs() {
        let txt = (0..5000)
            .map(|i| format!("{i}.example.com\n"))
            .collect::<String>()
            + "192.0.2.0/24\n2001:db8::/32";
        let data: serde_json::Value =
            serde_json::from_slice(&source(txt.as_bytes()).unwrap()).unwrap();
        assert_eq!(
            data["rules"][0]["domain_suffix"].as_array().unwrap().len(),
            5000
        );
        assert!(source(b"invalid/path").is_err());
        assert!(remote("geoip:../../etc").is_err());
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let set = install(&dir, "test".into(), "txt", txt.into_bytes()).unwrap();
        let file = dir.join(format!("{}.srs", set.hash));
        let copy = install(&dir, "copy".into(), "srs", read(&file).unwrap()).unwrap();
        assert_eq!(copy.hash, set.hash);
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
