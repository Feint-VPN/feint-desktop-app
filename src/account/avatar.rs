use reqwest::Client;
use std::{io::Cursor, sync::Arc, time::Duration};
use zgx::image::ImageData;
pub const INVALID: &str = "Нужна прямая ссылка на изображение с i.pinimg.com.";

pub fn allowed(raw: &str) -> bool {
    if raw.len() > 1024 {
        return false;
    }
    let Some(tail) = raw.strip_prefix("https://i.pinimg.com/") else {
        return false;
    };
    let mut parts = tail.split('/');
    let size = parts.next().unwrap_or_default();
    if size != "originals"
        && !size
            .strip_suffix('x')
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let hex = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    };
    for _ in 0..3 {
        if !parts.next().is_some_and(|s| s.len() == 2 && hex(s)) {
            return false;
        }
    }
    parts
        .next()
        .and_then(|v| v.split_once('.'))
        .is_some_and(|(stem, ext)| hex(stem) && matches!(ext, "jpg" | "jpeg" | "png" | "webp"))
        && parts.next().is_none()
}
pub async fn load(client: Client, url: &str) -> Option<Arc<ImageData>> {
    if !allowed(url) {
        return None;
    }
    let mut res = client
        .get(url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.ok()? {
        if bytes.len() + chunk.len() > 4 * 1024 * 1024 {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    decode(bytes)
}
fn decode(bytes: Vec<u8>) -> Option<Arc<ImageData>> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(72 * 1024 * 1024);
    reader.limits(limits);
    let pixels = reader
        .decode()
        .ok()?
        .resize_to_fill(144, 144, image::imageops::FilterType::Triangle)
        .into_rgba8();
    ImageData::new(144, 144, pixels.into_raw())
        .ok()
        .map(Arc::new)
}
#[test]
fn allow_only_profile_cdn_assets() {
    assert!(allowed("https://i.pinimg.com/736x/0a/ab/23/0123abcd.webp"));
    assert!(allowed(
        "https://i.pinimg.com/originals/0a/ab/23/0123abcd.jpg"
    ));
    for url in [
        "http://i.pinimg.com/736x/0a/ab/23/abcd.jpg",
        "https://i.pinimg.com@localhost/736x/0a/ab/23/abcd.jpg",
        "https://i.pinimg.com/736x/0a/ab/23/abcd.jpg?token=hi",
        "https://i.pinimg.com/736x/0a/ab/../abcd.png",
    ] {
        assert!(!allowed(url));
    }
    assert!(decode(vec![0; 128]).is_none());
    assert!(decode(include_bytes!("../../assets/100x100.png").to_vec()).is_some());
}
