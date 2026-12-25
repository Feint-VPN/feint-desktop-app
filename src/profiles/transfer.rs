//! Only validated server links cross the import boundary. Never run a file as an engine config.
use super::feed::{INVALID, MAX_BYTES, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{GrayImage, ImageReader, Luma};
use serde_json::Value;
use std::io::{Cursor, Read};

pub fn read_json(raw: &str) -> Result<String> {
    let value: Value = serde_json::from_str(raw).map_err(|_| INVALID)?;
    let records = value.get("servers").unwrap_or(&value);
    let list = records
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_else(|| std::slice::from_ref(records));
    if list.len() > 2048 {
        return Err(INVALID);
    }
    let mut links = String::new();
    for entry in list {
        if let Some(link) = entry.as_str().or_else(|| entry["url"].as_str()) {
            links.push_str(link);
        } else if entry["net"] == "ws" && entry["tls"] == "tls" {
            links.push_str("vmess://");
            links.push_str(&STANDARD.encode(entry.to_string()));
        } else {
            return Err("Нужен JSON со списком ссылок или конфигурация VMess WS/TLS.");
        }
        links.push('\n');
        if links.len() > MAX_BYTES {
            return Err(INVALID);
        }
    }
    Ok(links)
}

pub fn read_file(path: std::path::PathBuf) -> Result<String> {
    const MAX: u64 = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX + 1).read_to_end(&mut bytes))
        .map_err(|_| "Не удалось прочитать файл.")?;
    if bytes.len() as u64 > MAX {
        return Err("Файл больше 8 МиБ.");
    }
    if bytes.starts_with(b"\x89PNG") || bytes.starts_with(b"\xff\xd8") {
        let mut reader = ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|_| INVALID)?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(80 * 1024 * 1024);
        reader.limits(limits);
        return scan(
            reader
                .decode()
                .map_err(|_| "Нужно изображение до 4096 × 4096.")?
                .into_luma8(),
        );
    }
    if bytes.len() > MAX_BYTES {
        return Err("Файл больше 2 МиБ.");
    }
    String::from_utf8(bytes).map_err(|_| INVALID)
}
fn scan(bitmap: GrayImage) -> Result<String> {
    let mut scanner = quircs::Quirc::default();
    let mut codes = scanner
        .identify(bitmap.width() as usize, bitmap.height() as usize, &bitmap)
        .flatten()
        .filter_map(|c| c.decode().ok())
        .filter_map(|d| String::from_utf8(d.payload).ok());
    let first = codes.next().ok_or("QR-код не найден.")?;
    if codes.next().is_some() {
        return Err("Выберите изображение с одним QR-кодом.");
    }
    Ok(first)
}
// Keep a four-module quiet zone. Only use the branded bitmap when our
// importer decodes the original bytes, including long transport parameters.
pub fn qr(data: &str) -> Result<GrayImage> {
    use qrcode::{EcLevel, QrCode};
    if data.is_empty() || data.len() > 2953 {
        return Err("Ссылка слишком длинная для QR-кода.");
    }
    for level in [EcLevel::H, EcLevel::Q, EcLevel::M, EcLevel::L] {
        let Ok(code) = QrCode::with_error_correction_level(data, level) else {
            continue;
        };
        let n = code.width() as u32;
        let scale = (630 / (n + 8)).max(4);
        let plain = code
            .render::<Luma<u8>>()
            .module_dimensions(scale, scale)
            .build();
        if matches!(level, EcLevel::H | EcLevel::Q) {
            let mut styled = plain.clone();
            for y in 0..n {
                for x in 0..n {
                    if code[(x as usize, y as usize)] == qrcode::Color::Light {
                        continue;
                    }
                    // Keep the three finder patterns and the timing tracks intact.
                    if x == 6 || y == 6 || (x < 8 && (y < 8 || y + 8 >= n)) || (x + 8 >= n && y < 8)
                    {
                        continue;
                    }
                    let r = (scale / 4).max(1);
                    for i in 0..r {
                        for j in 0..r {
                            if (r - i).pow(2) + (r - j).pow(2) <= r * r {
                                continue;
                            }
                            for dx in [i, scale - 1 - i] {
                                for dy in [j, scale - 1 - j] {
                                    styled.put_pixel(
                                        (x + 4) * scale + dx,
                                        (y + 4) * scale + dy,
                                        Luma([255]),
                                    );
                                }
                            }
                        }
                    }
                }
            }
            let mark = image::load_from_memory(include_bytes!("../../assets/100x100.png"))
                .map_err(|_| INVALID)?
                .into_rgba8();
            let span = (n * scale / 5).min(118);
            let start = (styled.width() - span) / 2;
            let radius = span / 2;
            for y in 0..span {
                for x in 0..span {
                    let dist = x.abs_diff(radius).pow(2) + y.abs_diff(radius).pow(2);
                    if dist > radius * radius {
                        continue;
                    }
                    let pixel = mark.get_pixel(x * 100 / span, y * 100 / span);
                    let shade = if dist > (radius - scale / 2).pow(2) {
                        255
                    } else {
                        (u16::from(pixel[0]) * u16::from(pixel[3]) / 255) as u8
                    };
                    styled.put_pixel(start + x, start + y, Luma([shade]));
                }
            }
            if scan(styled.clone()).as_deref() == Ok(data) {
                return Ok(styled);
            }
        }
        if scan(plain.clone()).as_deref() == Ok(data) {
            return Ok(plain);
        }
    }
    Err("Для этой ссылки используйте копирование.")
}
pub fn export(bitmap: &GrayImage) -> Result<()> {
    if let Some(path) = rfd::FileDialog::new()
        .set_title(crate::i18n::t("Сохранить QR-код сервера"))
        .add_filter("PNG", &["png"])
        .set_file_name("Feint.png")
        .save_file()
    {
        bitmap
            .save_with_format(path, image::ImageFormat::Png)
            .map_err(|_| "Не удалось сохранить QR-код.")?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_interchange() {
        let link = "hy2://fixture@example.org:5555#Test";
        assert_eq!(scan(qr(link).unwrap()).unwrap(), link);
        let json = serde_json::json!({"servers":[link,{"url":link}]}).to_string();
        assert_eq!(super::super::feed::import(json).unwrap().routes.len(), 2);
        assert!(read_json(r#"{"inbounds":[{"port":1234}]}"#).is_err());
        assert_eq!(
            super::super::feed::import(format!("feint://import/{link}"))
                .unwrap()
                .routes[0]
                .title,
            "Test"
        );
    }
}

#[test]
fn branded_qr_is_readable_at_screen_size() {
    for len in [18, 88, 215, 390] {
        let link = format!("trojan://{}@127.0.0.1:443#Москва", "q".repeat(len));
        let bitmap = qr(&link).unwrap();
        assert_eq!(scan(bitmap.clone()).unwrap(), link);
        let screen =
            image::imageops::resize(&bitmap, 310, 310, image::imageops::FilterType::Triangle);
        assert_eq!(scan(screen).unwrap(), link);
    }
    assert!(qr(&"x".repeat(4096)).is_err());
}
