#[cfg(unix)]
#[path = "bundled.rs"]
mod bundled;
use crate::{
    app::{App, Desk},
    connection::engine,
    profiles::feed::Result,
    ui::prelude::*,
};
#[cfg(unix)]
use bundled::release;
use futures_util::future::{AbortHandle, Abortable};
#[cfg(windows)]
use sha2::{Digest, Sha256};
#[cfg(windows)]
use std::{
    fs,
    io::{Cursor, Read, Write},
    path::PathBuf,
};

struct Core {
    name: &'static str,
    repo: &'static str,
    exe: &'static str,
    bundled: &'static str,
    #[cfg(windows)]
    digest: &'static str,
}
const CORES: [Core; 3] = [
    Core {
        name: "sing-box",
        repo: "SagerNet/sing-box",
        exe: "sing-box",
        bundled: "1.14.11",
        #[cfg(windows)]
        digest: "221a7ecb4e3caa723f77976ed4e085d625f54d776d1425492aeef4a90cb814d6",
    },
    Core {
        name: "Xray",
        repo: "XTLS/Xray-core",
        exe: "xray",
        bundled: "26.12.22",
        #[cfg(windows)]
        digest: "ae822a90c80378365c4656b6606b3f226d36aa7cd4c1255c37fb8f031fcab3eb",
    },
    Core {
        name: "Zapret",
        repo: "bol-van/zapret",
        exe: if cfg!(windows) { "winws" } else { "tpws" },
        bundled: "72.12",
        #[cfg(windows)]
        digest: "2da71e80878dc270ac83f5893ecbb841f9752a57f1da8ff9325636b4346bc632",
    },
];
const BAD: &str = "update.invalid_release";
const FETCH: &str = "update.unavailable";
#[cfg(windows)]
const SAVE: &str = "update.replace_failed";
fn number(s: &str) -> Option<Vec<u32>> {
    if s.is_empty() || s.len() > 32 {
        return None;
    }
    s.split('.').map(|v| v.parse().ok()).collect()
}
#[cfg(windows)]
impl Core {
    fn path(&self) -> PathBuf {
        if self.exe == "winws" {
            engine::core("sing-box")
                .with_file_name("zapret")
                .join("winws.exe")
        } else {
            engine::core(self.exe)
        }
    }
    fn version(&self) -> String {
        let file = self.path();
        let Ok(mut f) = fs::File::open(&file) else {
            return "components.missing".into();
        };
        let mut hash = Sha256::new();
        if std::io::copy(&mut Read::by_ref(&mut f).take(128 << 20), &mut hash).is_err() {
            return "components.read_error".into();
        }
        let digest = format!("{:x}", hash.finalize());
        if digest == self.digest {
            return self.bundled.into();
        }
        if let Ok(data) = fs::read_to_string(file.with_extension("version"))
            && let Some((v, d)) = data.split_once(' ')
            && d == digest
            && number(v).is_some()
        {
            return v.into();
        }
        "components.unknown".into()
    }
    fn archive(&self, version: &str) -> (String, String) {
        match self.exe {
            "sing-box" => {
                let root = format!("sing-box-{version}-windows-amd64");
                (format!("{root}.zip"), format!("{root}/sing-box.exe"))
            }
            "xray" => ("Xray-windows-64.zip".into(), "xray.exe".into()),
            _ => unreachable!("Zapret is distributed separately"),
        }
    }
}
async fn download(client: &reqwest::Client, url: String, limit: usize) -> Result<Vec<u8>> {
    let mut res = client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| FETCH)?;
    let mut data = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| FETCH)? {
        if data.len() + chunk.len() > limit {
            return Err(BAD);
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}
#[cfg(windows)]
fn unpack(data: Vec<u8>, digest: &str, entry: &str) -> Result<Vec<u8>> {
    if format!("sha256:{:x}", Sha256::digest(&data)) != digest {
        return Err("update.checksum");
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| BAD)?;
    let file = archive.by_name(entry).map_err(|_| "update.incompatible")?;
    if !file.is_file() || file.size() > 128 << 20 {
        return Err(BAD);
    }
    let mut bytes = Vec::new();
    file.take((128 << 20) + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD)?;
    if bytes.len() > 128 << 20 || !bytes.starts_with(b"MZ") {
        return Err(BAD);
    }
    Ok(bytes)
}
#[cfg(windows)]
struct Staged {
    path: PathBuf,
    version: String,
}
#[cfg(windows)]
impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_file(self.info());
    }
}
#[cfg(windows)]
impl Staged {
    fn install(&self, core: &Core) -> Result<()> {
        let file = core.path();
        fs::rename(&self.path, &file).map_err(|_| SAVE)?;
        let info = file.with_extension("version");
        fs::rename(self.info(), info).map_err(|_| "update.unsaved")
    }
    fn info(&self) -> PathBuf {
        self.path.with_extension("info")
    }
}
enum Update {
    Current,
    Manual(String),
    #[cfg(windows)]
    Ready(Staged),
}
async fn prepare(core: &Core, current: &str) -> Result<Update> {
    let client = reqwest::Client::builder()
        .user_agent("Feint-Desktop")
        .https_only(true)
        .timeout(std::time::Duration::from_secs(180))
        .build()
        .map_err(|_| FETCH)?;
    let repo = core.repo;
    let raw = download(
        &client,
        format!("https://api.github.com/repos/{repo}/releases/latest"),
        2 << 20,
    )
    .await?;
    let release: serde_json::Value = serde_json::from_slice(&raw).map_err(|_| BAD)?;
    let version = release["tag_name"]
        .as_str()
        .and_then(|v| v.strip_prefix('v'))
        .ok_or(BAD)?;
    let next = number(version).ok_or(BAD)?;
    if number(current).is_some_and(|v| v >= next) {
        return Ok(Update::Current);
    }
    #[cfg(windows)]
    if core.exe == "winws" {
        return Ok(Update::Manual(version.into()));
    }
    #[cfg(unix)]
    return Ok(Update::Manual(version.into()));
    #[cfg(windows)]
    {
        if next < number(core.bundled).ok_or(BAD)? {
            return Err(BAD);
        }
        let (name, entry) = core.archive(version);
        let digest = release["assets"]
            .as_array()
            .and_then(|assets| assets.iter().find(|f| f["name"] == name))
            .and_then(|f| f["digest"].as_str())
            .filter(|v| v.starts_with("sha256:"))
            .ok_or(BAD)?;
        let data = download(
            &client,
            format!("https://github.com/{repo}/releases/download/v{version}/{name}"),
            64 << 20,
        )
        .await?;
        let binary = unpack(data, digest, &entry)?;
        let staged = Staged {
            path: core
                .path()
                .with_extension(format!("{}.tmp", uuid::Uuid::new_v4())),
            version: version.into(),
        };
        let write = |path: PathBuf, bytes: &[u8]| -> Result<()> {
            let mut file = fs::File::create_new(path).map_err(|_| SAVE)?;
            file.write_all(bytes)
                .and_then(|_| file.sync_all())
                .map_err(|_| SAVE)
        };
        write(staged.path.clone(), &binary)?;
        write(
            staged.info(),
            format!("{version} {:x}", Sha256::digest(&binary)).as_bytes(),
        )?;
        Ok(Update::Ready(staged))
    }
}

#[cfg(windows)]
fn release() {
    use std::ptr::{null, null_mut};
    use windows_sys::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        w,
    };
    // SAFETY: immutable UTF-16 literals only. Never pass a URL from a feed.
    unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            w!("https://github.com/bol-van/zapret/releases/latest"),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}
impl Desk {
    fn update_core(self: &App, i: usize) {
        if let Some(active) = self.updating.get() {
            if i == active
                && let Some(h) = self.update_cancel.take()
            {
                h.abort();
                self.updating.set(None);
                self.log("update.cancelled");
            }
            return;
        }
        let current = self.versions.get()[i].clone();
        if current.is_empty() {
            return;
        }
        let (handle, cancel) = AbortHandle::new_pair();
        let (tx, rx) = futures_channel::oneshot::channel();
        if std::thread::Builder::new()
            .name("core-update".into())
            .spawn(move || {
                let result = crate::profiles::load::run(async {
                    Abortable::new(prepare(&CORES[i], &current), cancel)
                        .await
                        .unwrap_or(Err("update.cancel_error"))
                });
                let _ = tx.send(result);
            })
            .is_err()
        {
            self.note.set("update.start_failed".into());
            return;
        }
        self.update_cancel.replace(Some(handle.clone()));
        self.updating.set(Some(i));
        self.note.set(String::new());
        self.log("update.checking");
        let a = self.clone();
        self.tasks.spawn(async move {
            let result = rx.await.unwrap_or(Err(FETCH));
            if handle.is_aborted() {
                return;
            }
            a.update_cancel.take();
            a.updating.set(None);
            let core = &CORES[i];
            let message = match result {
                Ok(Update::Current) => crate::i18n::t("update.current").replace("{}", core.name),
                Ok(Update::Manual(v)) => {
                    if i == 2 {
                        crate::i18n::t("update.zapret").replace("{v}", &v)
                    } else {
                        crate::i18n::t("update.upstream")
                            .replace("{core}", core.name)
                            .replace("{v}", &v)
                    }
                }
                #[cfg(windows)]
                Ok(Update::Ready(staged)) => {
                    if a.online.get() || a.busy.get().is_some() || a.tests.get().is_some() {
                        "update.busy".into()
                    } else if let Err(e) = staged.install(core) {
                        e.into()
                    } else {
                        a.versions.update(|v| v[i] = staged.version.clone());
                        crate::i18n::t("update.success")
                            .replacen("{}", core.name, 1)
                            .replace("{}", &staged.version)
                    }
                }
                Err(e) => e.into(),
            };
            a.record(&message);
            if a.scene.get() == crate::app::Scene::Components && a.sheet.get().is_none() {
                a.note.set(message);
            }
        });
    }
}
pub fn view(a: &App) -> View {
    if a.versions.get().iter().all(String::is_empty) {
        let (tx, rx) = futures_channel::oneshot::channel();
        let _ = std::thread::Builder::new()
            .name("core-versions".into())
            .spawn(move || {
                let _ = tx.send(CORES.map(|c| c.version()));
            });
        let versions = a.versions.clone();
        a.tasks.spawn(async move {
            if let Ok(v) = rx.await {
                versions.set(v);
            }
        });
    }
    let mut list = column().grow().gap(10.).px(14.).pt(6.);
    for (i, c) in CORES.iter().enumerate() {
        let versions = a.versions.clone();
        let state = a.updating.clone();
        let busy = a.updating.clone();
        let d = a.clone();
        let mut card = tile().p(14.).gap(12.).child(
            row()
                .items_center()
                .gap(10.)
                .child(icon(["layers", "route", "shield"][i], INK, 21.))
                .child(title(c.name, 17.))
                .child(space())
                .child(changing(
                    move || {
                        let val = versions.get()[i].clone();
                        if val.is_empty() {
                            "…".into()
                        } else if number(&val).is_some() {
                            format!("v{val}")
                        } else {
                            crate::i18n::t(&val)
                        }
                    },
                    14.,
                    DIM,
                )),
        );
        let mut controls = row().gap(8.).child(
            hit()
                .grow()
                .h(39.)
                .veil()
                .rounded(20.)
                .disabled_when(move || busy.get().is_some_and(|current| current != i))
                .child(morph(
                    move || state.get() == Some(i),
                    move |pending, _| {
                        row()
                            .items_center()
                            .gap(7.)
                            .pointer_events(false)
                            .child(icon(if pending { "close" } else { "sync" }, INK, 16.))
                            .child(caption(
                                if pending {
                                    "common.cancel"
                                } else if cfg!(unix) || i == 2 {
                                    "update.check"
                                } else {
                                    "update.install"
                                },
                                14.,
                                INK,
                            ))
                    },
                ))
                .on_click(move || d.update_core(i)),
        );
        if i == 2 {
            controls = controls.child(
                action("update.release", "external", false)
                    .grow()
                    .h(39.)
                    .rounded(20.)
                    .on_click(release),
            );
        }
        card = card.child(controls);
        list = list.child(card);
    }
    let list = list.child(space());
    #[cfg(unix)]
    let list = bundled::packages(list, a);
    list
}
#[test]
fn rejects_bad_digest_and_untrusted_tags() {
    assert!(number("1.2/../../evil").is_none());
    assert!(number("1.14.11") > number("1.9.9"));
    #[cfg(windows)]
    assert!(unpack(vec![0; 128], "sha256:0123", "xray.exe").is_err());
}
#[cfg(windows)]
#[test]
#[ignore = "uses the pinned Windows release archives"]
fn bundled_archives() {
    for (i, sha) in [
        "8cccfc8e6c8f1fe5c52095f62140b86c0b507a94b94010db4281b7dec7c27405",
        "911102b2e68f91e38c44a54081657c25c586a1f4119a809b68e24c2e382a369d",
    ]
    .iter()
    .enumerate()
    {
        let core = &CORES[i];
        let (zip, entry) = core.archive(core.bundled);
        let data = fs::read(PathBuf::from("runtime").join(zip)).unwrap();
        let binary = unpack(data, &format!("sha256:{sha}"), &entry).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(binary)), core.digest);
    }
}
