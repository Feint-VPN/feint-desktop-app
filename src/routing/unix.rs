use super::icons::{Icons, Source};
use super::tokens::Programs;
use crate::{app::App, ui::prelude::*};
use std::path::{Path, PathBuf};
fn app_name(path: &Path) -> Option<String> {
    let s = path.file_name()?.to_str()?;
    (!s.is_empty() && s.len() <= 255 && !s.contains([',', ';', '\n', '\r', ':', '*', '?', '\\']))
        .then(|| s.to_owned())
}
#[cfg(target_os = "linux")]
fn running() -> Vec<PathBuf> {
    let Ok(items) = std::fs::read_dir("/proc") else {
        return vec![];
    };
    items
        .take(8192)
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().parse::<u32>().is_ok())
        .filter_map(|e| std::fs::read_link(e.path().join("exe")).ok())
        .filter(|p| p.is_absolute())
        .take(1024)
        .collect()
}
#[cfg(target_os = "macos")]
fn running() -> Vec<PathBuf> {
    use std::{
        io::{BufRead, BufReader, Read},
        process::{Command, Stdio},
    };
    let Ok(mut child) = Command::new("/bin/ps")
        .args(["-ax", "-o", "comm="])
        .stdout(Stdio::piped())
        .spawn()
    else {
        return vec![];
    };
    let names = child
        .stdout
        .take()
        .map(|stdout| {
            BufReader::new(stdout.take(1024 * 1024))
                .lines()
                .map_while(Result::ok)
                .map(|s| PathBuf::from(s.trim()))
                .filter(|p| p.is_absolute())
                .take(1024)
                .collect()
        })
        .unwrap_or_default();
    let _ = child.wait();
    names
}

#[cfg(target_os = "linux")]
pub(super) fn artwork(path: &Path) -> Option<Vec<u8>> {
    let name = path.file_name()?.to_str()?;
    for folder in [
        "hicolor/48x48/apps",
        "hicolor/64x64/apps",
        "hicolor/128x128/apps",
        "hicolor/256x256/apps",
        "hicolor/32x32/apps",
    ] {
        let file = Path::new("/usr/share/icons")
            .join(folder)
            .join(format!("{name}.png"));
        if std::fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= 1 << 20) {
            return std::fs::read(file).ok();
        }
    }
    let file = Path::new("/usr/share/pixmaps").join(format!("{name}.png"));
    if std::fs::metadata(&file).ok()?.len() > 1 << 20 {
        return None;
    }
    std::fs::read(file).ok()
}
#[cfg(target_os = "macos")]
fn plist(app: &Path, key: &str) -> Option<String> {
    let out = std::process::Command::new("/usr/bin/plutil")
        .args(["-extract", key, "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .output()
        .ok()?;
    let name = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success()
        && name.len() < 256
        && !name.is_empty()
        && !name.contains('/')
        && name != ".."
        && name != ".")
        .then_some(name)
}
#[cfg(target_os = "macos")]
pub(super) fn artwork(path: &Path) -> Option<Vec<u8>> {
    use std::os::unix::fs::DirBuilderExt;
    let app = path
        .ancestors()
        .find(|p| p.extension().is_some_and(|s| s == "app"))?;
    let name = plist(app, "CFBundleIconFile")?;
    let icon = app
        .join("Contents/Resources")
        .join(name)
        .with_extension("icns");
    let info = std::fs::metadata(&icon).ok()?;
    if !info.is_file() || info.len() > 8 << 20 {
        return None;
    }
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().simple().to_string());
    std::fs::DirBuilder::new().mode(0o700).create(&dir).ok()?;
    let file = dir.join("icon.png");
    let result = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "png", "-Z", "48"])
        .arg(icon)
        .arg("--out")
        .arg(&file)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|_| std::fs::read(&file).ok());
    let _ = std::fs::remove_file(file);
    let _ = std::fs::remove_dir(dir);
    result
}

pub fn field(a: &App) -> View {
    let all = Programs::default();
    let cache = Icons::new();
    let field = a.apps.field(a, Some((cache.clone(), all.clone())));
    let browse = a.apps.clone();
    let files = all.clone();
    let note = a.note.clone();
    let picker = tool("routing.select_app", "folder")
        .size(46., 46.)
        .rounded(23.)
        .on_click(move || {
            if let Some(path) = rfd::FileDialog::new().pick_file() {
                #[cfg(target_os = "macos")]
                let path = if path.extension().is_some_and(|v| v == "app") {
                    let Some(exe) = plist(&path, "CFBundleExecutable") else {
                        note.set("routing.process_required".into());
                        return;
                    };
                    path.join("Contents/MacOS").join(exe)
                } else {
                    path
                };
                if let Some(name) = app_name(&path) {
                    if browse.insert(&name, &note) && files.borrow().len() < 1100 {
                        files
                            .borrow_mut()
                            .insert(name.to_lowercase(), Source::File(path));
                    }
                } else {
                    note.set("routing.process_required".into());
                }
            }
        });
    let draft = a.apps.draft.clone();
    let picked = a.apps.clone();
    let feedback = a.note.clone();
    component(move |cx| {
        let ready = cx.state(false);
        let done = ready.clone();
        let data = all.clone();
        let (tx, rx) = futures_channel::oneshot::channel();
        let _ = std::thread::Builder::new()
            .name("app-list".into())
            .spawn(move || {
                let _ = tx.send(running());
            });
        cx.tasks().spawn(async move {
            if let Ok(paths) = rx.await {
                for path in paths {
                    if let Some(name) = app_name(&path) {
                        data.borrow_mut()
                            .entry(name.to_lowercase())
                            .or_insert(Source::File(path));
                    }
                }
                done.set(true);
            }
        });
        let matches = cx.state(Vec::<String>::new());
        let target = matches.clone();
        let data = all.clone();
        cx.retain(cx.runtime().effect(move || {
            ready.get();
            let key = draft.get().trim().to_lowercase();
            if key.is_empty() {
                target.set(vec![]);
                return;
            }
            let names = data.borrow();
            let found = names.keys().filter(|n| n.starts_with(&key)).chain(
                names
                    .keys()
                    .filter(|n| !n.starts_with(&key) && n.contains(&key)),
            );
            target.set(
                found
                    .take(2)
                    .filter_map(|key| {
                        let Source::File(p) = names.get(key)?;
                        app_name(p)
                    })
                    .collect(),
            );
        }));
        let count = matches.clone();
        let extent = spring(cx, 0., 20., move || count.with(Vec::len) as f32 * 34.);
        let list = morph(
            move || matches.get(),
            move |names, _| {
                let mut list = column().w_full();
                for name in names {
                    let value = picked.clone();
                    let note = feedback.clone();
                    list = list.child(
                        base_button()
                            .h(34.)
                            .px(10.)
                            .justify_start()
                            .hover(|s| s.bg(rgba(0x0000000c)))
                            .child(cache.view(all.borrow().get(&name.to_lowercase()).cloned(), 21.))
                            .child(raw_text(name.clone(), 14., INK).w(0.).grow().truncate())
                            .child(icon("plus", DIM, 14.))
                            .on_click(move || {
                                value.insert(&name, &note);
                            }),
                    );
                }
                list
            },
        );
        column()
            .child(
                row()
                    .gap(7.)
                    .items_center()
                    .child(column().grow().w(0.).child(field))
                    .child(picker),
            )
            .child(
                column()
                    .overflow_hidden()
                    .reactive_style(move || Styles::new().h(extent.get().max(0.)))
                    .child(column().shrink_0().child(list)),
            )
    })
}
