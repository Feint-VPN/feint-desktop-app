//! Only signed-in GitHub maintainers can publish assets. Read public metadata
//! without account tokens, build the URL locally and verify GitHub's SHA-256.
use crate::profiles::feed::Result;
use reqwest::{Client, redirect::Policy};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) const CURRENT: &str = match option_env!("FEINT_RELEASE_TAG") {
    Some(tag) => tag,
    None => concat!("v", env!("CARGO_PKG_VERSION")),
};
const INDEX: &str = "https://api.github.com/repos/Feint-VPN/feint-desktop-app/releases?per_page=20";
const BASE: &str = "https://github.com/Feint-VPN/feint-desktop-app/releases/download";
const BAD: &str = "update.invalid_release";
const FETCH: &str = "update.unavailable";
const SAVE: &str = "app_update.save_error";
const HASH: &str = "update.checksum";
const MAX: u64 = 256 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Version([u32; 3], Channel);
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Channel {
    Preview(u32),
    Stable,
}
fn version(s: &str) -> Option<Version> {
    fn part(s: &str) -> Option<u32> {
        if s.len() > 1 && s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse().ok()
    }
    let raw = s.strip_prefix('v')?;
    let (main, channel) = match raw.split_once("-preview.") {
        Some((main, n)) => (main, Channel::Preview(part(n)?)),
        None => (raw, Channel::Stable),
    };
    let mut parts = main.split('.');
    let nums = [
        part(parts.next()?)?,
        part(parts.next()?)?,
        part(parts.next()?)?,
    ];
    parts.next().is_none().then_some(Version(nums, channel))
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
    state: String,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Package {
    pub tag: String,
    pub name: &'static str,
    size: u64,
    hash: String,
}
fn select(data: &[u8], current: &str, name: &'static str) -> Result<Option<Package>> {
    let installed = version(current).ok_or(BAD)?;
    let list: Vec<Release> = serde_json::from_slice(data).map_err(|_| BAD)?;
    let Some((_, r)) = list
        .into_iter()
        .filter_map(|r| {
            let v = version(&r.tag_name)?;
            let preview = matches!(v.1, Channel::Preview(_));
            if r.draft
                || r.prerelease != preview
                || v <= installed
                || (preview && installed.1 == Channel::Stable)
            {
                return None;
            }
            Some((v, r))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
    else {
        return Ok(None);
    };
    let mut matching = r.assets.into_iter().filter(|a| a.name == name);
    let asset = matching.next().ok_or(BAD)?;
    if matching.next().is_some() || asset.state != "uploaded" || !(1..=MAX).contains(&asset.size) {
        return Err(BAD);
    }
    let hash = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or(BAD)?;
    Ok(Some(Package {
        tag: r.tag_name,
        name,
        size: asset.size,
        hash: hash.to_ascii_lowercase(),
    }))
}
fn asset() -> &'static str {
    #[cfg(windows)]
    return "Feint-Setup-x64.msi";
    #[cfg(target_os = "macos")]
    return if cfg!(target_arch = "aarch64") {
        "Feint-macOS-arm64.pkg"
    } else {
        "Feint-macOS-x64.pkg"
    };
    #[cfg(target_os = "linux")]
    {
        if std::env::current_exe().ok().as_deref() == Some(Path::new("/opt/feint/Feint")) {
            if Path::new("/etc/debian_version").exists() {
                return "Feint-Linux-x64.deb";
            }
            if Path::new("/usr/bin/rpm").exists() {
                return "Feint-Linux-x64.rpm";
            }
        }
        "Feint-Linux-x64.tar.gz"
    }
}

fn trusted(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}
fn client() -> Result<Client> {
    Client::builder()
        .user_agent("Feint-Desktop-Updater")
        .https_only(true)
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(300))
        .redirect(Policy::custom(|a| {
            if a.previous().len() < 4 && trusted(a.url()) {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()
        .map_err(|_| FETCH)
}
pub(super) async fn check() -> Result<Option<Package>> {
    let mut response = client()?
        .get(INDEX)
        .timeout(Duration::from_secs(25))
        .send()
        .await
        .map_err(|_| FETCH)?;
    if !response.status().is_success() || response.url().as_str() != INDEX {
        return Err(FETCH);
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| FETCH)? {
        if data.len() + chunk.len() > 2 << 20 {
            return Err(BAD);
        }
        data.extend_from_slice(&chunk);
    }
    select(&data, CURRENT, asset())
}
struct Partial(PathBuf);
impl Drop for Partial {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn cache() -> Result<PathBuf> {
    let dir = crate::settings::home()?.join("updates");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(&dir).map_err(|_| SAVE)?;
    if !dir.is_absolute()
        || !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && !m.is_symlink())
    {
        return Err(SAVE);
    }
    Ok(dir)
}
impl Package {
    pub fn path(&self) -> Result<PathBuf> {
        Ok(cache()?.join(self.name))
    }
    pub fn verified(&self, path: &Path) -> bool {
        if !fs::symlink_metadata(path)
            .is_ok_and(|m| m.is_file() && !m.is_symlink() && m.len() == self.size)
        {
            return false;
        }
        let Ok(file) = fs::File::open(path) else {
            return false;
        };
        let mut hash = Sha256::new();
        std::io::copy(&mut file.take(self.size + 1), &mut hash).is_ok_and(|n| n == self.size)
            && format!("{:x}", hash.finalize()) == self.hash
    }
    pub async fn download(&self, progress: impl Fn(u8)) -> Result<()> {
        let path = self.path()?;
        if self.verified(&path) {
            return Ok(());
        }
        let url = format!("{BASE}/{}/{}", self.tag, self.name);
        let mut response = client()?.get(url).send().await.map_err(|_| FETCH)?;
        if response.status() != reqwest::StatusCode::OK
            || !trusted(response.url())
            || response.content_length().is_some_and(|s| s != self.size)
        {
            return Err(BAD);
        }
        let temporary = path.with_extension(format!("{}.part", uuid::Uuid::new_v4()));
        let mut file = fs::File::create_new(&temporary).map_err(|_| SAVE)?;
        let tmp = Partial(temporary);
        let mut bytes = 0;
        let mut hash = Sha256::new();
        let mut percent = 0;
        while let Some(chunk) = response.chunk().await.map_err(|_| FETCH)? {
            bytes += chunk.len() as u64;
            if bytes > self.size {
                return Err(BAD);
            }
            hash.update(&chunk);
            file.write_all(&chunk).map_err(|_| SAVE)?;
            let n = (100 * bytes / self.size) as u8;
            if n > percent {
                percent = n;
                progress(n);
            }
        }
        if bytes != self.size || format!("{:x}", hash.finalize()) != self.hash {
            return Err(HASH);
        }
        file.sync_all().map_err(|_| SAVE)?;
        drop(file);
        fs::rename(&tmp.0, &path).map_err(|_| SAVE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn exact_assets_and_channels() {
        let name = asset();
        let tag = "v0.1.1-preview.12";
        let item = json!({"name":name,"size":42,"digest":format!("sha256:{}","a".repeat(64)),"state":"uploaded"});
        let mut feed = json!([{"tag_name":tag,"draft":false,"prerelease":true,"assets":[item]}]);
        let pick =
            |v: &serde_json::Value, current: &str| select(v.to_string().as_bytes(), current, name);
        assert!(pick(&feed, "v0.1.0").unwrap().is_none());
        assert!(pick(&feed, tag).unwrap().is_none());
        let current = "v0.1.1-preview.9";
        assert_eq!(pick(&feed, current).unwrap().unwrap().tag, tag);
        feed[0]["draft"] = json!(true);
        assert!(pick(&feed, current).unwrap().is_none());
        feed[0]["draft"] = json!(false);
        feed[0]["prerelease"] = json!(false);
        feed[0]["tag_name"] = json!("v0.1.1");
        assert!(pick(&feed, current).unwrap().is_some());
        assert!(pick(&feed, "v0.2.0").unwrap().is_none());
        feed[0]["assets"][0]["digest"] = json!(null);
        assert_eq!(pick(&feed, current), Err(BAD));
        feed[0]["assets"][0] = item.clone();
        feed[0]["assets"][0]["size"] = json!(MAX + 1);
        assert_eq!(pick(&feed, current), Err(BAD));
        feed[0]["assets"] = json!([item, item]);
        assert_eq!(pick(&feed, current), Err(BAD));
        feed[0]["assets"] = json!([]);
        assert_eq!(pick(&feed, current), Err(BAD));
    }
    #[test]
    fn restrict_sources_and_verify_again() {
        for s in [
            "v0.1.1-preview.1/../evil",
            "v0.1.01",
            "v0.1.1-rc.3",
            "v1.2.3.4",
            "v1.2.+3",
        ] {
            assert!(version(s).is_none())
        }
        for s in [
            "https://github.com.invalid/",
            "http://github.com",
            "https://github.com@invalid.com",
            "https://github.com:444/",
        ] {
            assert!(!trusted(&reqwest::Url::parse(s).unwrap()));
        }
        let file = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let pkg = Package {
            tag: CURRENT.into(),
            name: asset(),
            size: 3,
            hash: format!("{:x}", Sha256::digest(b"abc")),
        };
        fs::write(&file, b"abc").unwrap();
        assert!(pkg.verified(&file));
        fs::write(&file, b"xyz").unwrap();
        assert!(!pkg.verified(&file));
        fs::remove_file(file).unwrap();
    }
}
