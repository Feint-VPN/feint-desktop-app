//! Hugeicons Stroke Rounded (MIT, assets/hugeicons/LICENSE.md).
//! The three-dot menu mark and the droplet orbits belong to Feint.
use std::sync::Arc;
use zgx::{compose::prelude::*, reactive::Signal};

macro_rules! glyphs {
    ($($name:literal),+ $(,)?) => {
        fn source(name: &str) -> &'static str {
            match name {
                $($name => include_str!(concat!("../../assets/hugeicons/", $name, ".svg")),)+
                _ => {
                    debug_assert!(false, "unknown icon: {name}");
                    include_str!("../../assets/hugeicons/server.svg")
                }
            }
        }
        #[cfg(test)]
        const GLYPHS: &[&str] = &[$($name),+];
    };
}

glyphs!(
    "account", "arrow", "chevron", "close", "copy", "desktop", "down", "external", "eye",
    "eye-off", "folder", "import", "layers", "left", "location", "logs", "minus", "more", "net",
    "password", "paste", "pencil", "plus", "pulse", "route", "search", "server", "settings",
    "share", "shield", "sliders", "star", "sync", "tick", "trash", "up", "user", "world"
);

fn artwork(id: &str, color: u32) -> String {
    let key = if id == "favorite" { "star" } else { id };
    let mut svg = source(key).replace("currentColor", &format!("#{color:06x}"));
    if id == "favorite" {
        svg = svg.replace("fill=\"none\"", &format!("fill=\"#{color:06x}\""));
    }
    svg
}

fn vector(xml: &str) -> View {
    svg(
        "",
        Arc::new(SvgData::new(xml.as_bytes()).expect("bundled Feint artwork")),
    )
}

// Render embedded glyphs as RGBA on macOS, independently of the GPU SVG
// path. Keep a single high-resolution copy across sizes and hover states.
#[cfg(any(test, target_os = "macos"))]
fn bitmap(id: &str, color: u32) -> Option<Arc<zgx::image::ImageData>> {
    use resvg::{tiny_skia, usvg};
    type Cache = std::collections::HashMap<(String, u32), Arc<zgx::image::ImageData>>;
    thread_local! { static ICONS:std::cell::RefCell<Cache> = Default::default(); }
    let key = (id.to_owned(), color);
    if let Some(icon) = ICONS.with(|all| all.borrow().get(&key).cloned()) {
        return Some(icon);
    }
    let tree = usvg::Tree::from_str(
        &artwork(id, color),
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )
    .ok()?;
    let mut map = tiny_skia::Pixmap::new(96, 96)?;
    // Match optical size across the 24 pt glyphs without changing button layout.
    // The animated route marker follows the original viewBox coordinates.
    let bounds = tree.root().abs_stroke_bounding_box()?;
    let scale = if id == "route" {
        96. / tree.size().width()
    } else {
        (88. / bounds.width().max(bounds.height())).min(5.)
    };
    let transform = tiny_skia::Transform::from_row(
        scale,
        0.,
        0.,
        scale,
        48. - (bounds.x() + bounds.width() * 0.5) * scale,
        48. - (bounds.y() + bounds.height() * 0.5) * scale,
    );
    resvg::render(&tree, transform, &mut map.as_mut());
    let icon = Arc::new(zgx::image::ImageData::new_premultiplied(96, 96, map.take()).ok()?);
    ICONS.with(|all| {
        let mut cache = all.borrow_mut();
        if cache.len() < 128 {
            cache.insert(key, icon.clone());
        }
    });
    Some(icon)
}
pub fn icon(id: &str, color: u32, size: f32) -> View {
    #[cfg(target_os = "macos")]
    if let Some(pixels) = bitmap(id, color) {
        return image("", pixels).size(size, size).shrink_0();
    }
    vector(&artwork(id, color)).size(size, size).shrink_0()
}

// Follow the two semicircles of Route01, including the small gaps between
// the line ends and the round stops. The distance is measured along the path.
fn route_point(t: f32) -> (f32, f32) {
    let bend = 3.5 * std::f32::consts::PI;
    let d = t.clamp(0., 1.) * (26. + 2. * bend);
    if d < 9.5 {
        return (6. + d, 19.);
    }
    let d = d - 9.5;
    if d < bend {
        let (s, c) = (d / 3.5).sin_cos();
        return (15.5 + 3.5 * s, 15.5 + 3.5 * c);
    }
    let d = d - bend;
    if d < 7. {
        return (15.5 - d, 12.);
    }
    let d = d - 7.;
    if d < bend {
        let (s, c) = (d / 3.5).sin_cos();
        return (8.5 - 3.5 * s, 8.5 + 3.5 * c);
    }
    (8.5 + d - bend, 5.)
}

pub fn route(progress: Signal<f32>) -> View {
    let marker = div()
        .size(3.2, 3.2)
        .rounded(1.6)
        .bg(rgb(0x111111))
        .reactive_style(move || {
            let (x, y) = route_point(progress.get());
            Styles::new().translate(x - 12., y - 12.)
        });
    overlay()
        .size(24., 24.)
        .items_center()
        .justify_center()
        .child(icon("route", 0x111111, 24.))
        .child(marker)
}

// The same silhouettes appear in controls and the larger sheet emblems.
pub fn sheet_emblem(glyph: &str) -> View {
    let mut group = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="164" height="108" viewBox="0 0 164 108"><g transform="translate(82 54)">"#,
    );
    for (count, r, alpha) in [(42, 33., 0.26), (56, 41., 0.17), (68, 49., 0.11)] {
        for i in 0..count {
            let a = std::f32::consts::TAU * i as f32 / count as f32;
            group.push_str(&format!(
                r#"<circle cx="{:.2}" cy="{:.2}" r="0.85" opacity="{alpha}"/>"#,
                r * a.cos(),
                r * a.sin()
            ));
        }
    }

    group.push_str("</g></svg>");
    overlay()
        .size(164., 108.)
        .items_center()
        .justify_center()
        .pointer_events(false)
        .child(vector(&group).size(164., 108.).pointer_events(false))
        .child(icon(glyph, 0x0b0b0b, 48.).pointer_events(false))
}

#[test]
fn all_rounded_icons_parse_in_light_and_dark_controls() {
    for &id in GLYPHS.iter().chain(["favorite"].iter()) {
        for color in [0x111111, 0xffffff] {
            let svg = artwork(id, color);
            let pixels = bitmap(id, color).unwrap();
            let mut extent = 0;
            for (i, pixel) in pixels.pixels().chunks_exact(4).enumerate() {
                if pixel[3] > 0 {
                    let x = i % 96;
                    let y = i / 96;
                    assert!((1..95).contains(&x) && (1..95).contains(&y), "clipped {id}");
                    extent = extent.max(x.max(y));
                }
            }
            assert!(extent >= 80, "undersized {id}: {extent}");
            assert!(!svg.contains("currentColor"));
            assert!(SvgData::new(svg.as_bytes()).is_ok(), "{id}");
        }
    }
}

#[test]
fn route_marker_reaches_both_stops() {
    for (progress, x, y) in [(0., 6., 19.), (0.5, 12., 12.), (1., 18., 5.)] {
        let (a, b) = route_point(progress);
        assert!((x - a).abs() < 0.001 && (y - b).abs() < 0.001);
    }
}
