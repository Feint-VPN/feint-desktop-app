//! Home button, mark and drop animation.
use std::{
    io::Cursor,
    sync::{Arc, LazyLock},
};
use zgx::{
    compose::prelude::*,
    decoration::{FillShader, ShaderInputs},
    image::ImageData,
    reactive::Signal,
    shader_drive::ShaderDrive,
};

fn png(bytes: &[u8], mask: bool) -> Arc<ImageData> {
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .expect("embedded PNG");
    let mut rgba = vec![0; reader.output_buffer_size().expect("PNG dimensions")];
    let frame = reader.next_frame(&mut rgba).expect("decoded artwork");
    if mask {
        // Use the white dots as an alpha mask without the black app tile.
        for pixel in rgba.chunks_exact_mut(4) {
            let alpha = (u16::from(pixel[0]) * u16::from(pixel[3]) / 255) as u8;
            pixel.copy_from_slice(&[255, 255, 255, alpha]);
        }
    }
    Arc::new(ImageData::new(frame.width, frame.height, rgba).expect("RGBA artwork"))
}

static MARK: LazyLock<Arc<ImageData>> =
    LazyLock::new(|| png(include_bytes!("../../assets/100x100.png"), true));
static RIPPLE: LazyLock<Arc<FillShader>> = LazyLock::new(|| {
    FillShader::with_inputs(
        include_str!("ripple.wgsl"),
        None, // Advance on the same display frames as the lens and controls.
        ShaderInputs {
            images: vec![(
                "rings".into(),
                png(include_bytes!("../../assets/Ripple.png"), false),
            )],
            ..Default::default()
        },
    )
});

pub fn mark() -> View {
    image("Feint", MARK.clone())
        .size(68., 68.)
        .translate(0., -24.)
        .pointer_events(false)
}

pub fn ripple(
    focus: Signal<f32>,
    live: Signal<f32>,
    depth: Signal<f32>,
    pointer: [Signal<f32>; 2],
) -> View {
    // The fallback disc sits behind the same static mark as the GPU layer.
    column()
        .w_full()
        .h_full()
        .items_center()
        .justify_center()
        .child(div().size(196., 196.).rounded(98.).bg(rgb(0x161616)))
        .pointer_events(false)
        .shader_drive(move || {
            let (focus, live, depth) = (focus.get(), live.get(), depth.get());
            let mut drive = ShaderDrive {
                shader: Some(RIPPLE.clone()),
                running: focus > 0. || live > 0. || depth > 0.,
                ..Default::default()
            };
            drive.params[0] = [focus, live, depth, 0.];
            drive.params[1] = [pointer[0].get(), pointer[1].get(), 0., 0.];
            drive
        })
}

#[test]
fn feint_shader_is_valid_with_embedded_artwork() {
    zgx_gpu::check_layer_inputs(RIPPLE.source(), RIPPLE.inputs().unwrap()).unwrap();
}

#[test]
fn mark_contains_only_white_dots_and_transparency() {
    let mut opaque = 0;
    for pixel in MARK.pixels().chunks_exact(4) {
        assert_eq!(&pixel[..3], &[255, 255, 255]);
        if pixel[3] > 127 {
            opaque += 1;
        }
    }
    assert!(opaque > 0 && opaque < (MARK.width() * MARK.height()) / 4);
}
