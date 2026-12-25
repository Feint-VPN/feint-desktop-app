//! The progress indicator occupies the existing field or button bounds.
use super::veil::spring;
use crate::app::Activity;
use std::sync::{Arc, LazyLock};
use zgx::{
    compose::prelude::*, decoration::FillShader, reactive::Signal, shader_drive::ShaderDrive,
};

static PENDING: LazyLock<Arc<FillShader>> =
    LazyLock::new(|| FillShader::new(include_str!("progress.wgsl"), None));

fn indicator(label: &'static str, light: bool, opacity: Option<Signal<f32>>) -> View {
    let field = opacity.is_some();
    let color = if light { 0xffffff } else { 0x151515 };
    row()
        .items_center()
        .justify_center()
        .gap(5.)
        .accessible_label(crate::i18n::t(label))
        .pointer_events(false)
        .child({
            let visibility = opacity.clone();
            let size = if field { 7. } else { 4. };
            row()
                .items_center()
                .justify_center()
                .gap(if field { 9. } else { 5. })
                .w_full()
                .h_full()
                .children(
                    (0..3).map(move |_| div().size(size, size).rounded(size / 2.).bg(rgb(color))),
                )
                .reactive_style(move || match &visibility {
                    Some(alpha) => Styles::new().bg(rgb(0xf4f4f4)).opacity(alpha.get()),
                    None => Styles::new(),
                })
        })
        .shader_drive(move || {
            let mut drive = ShaderDrive {
                shader: Some(PENDING.clone()),
                running: true,
                ..Default::default()
            };
            drive.params[0] = [
                light as u8 as f32,
                field as u8 as f32,
                opacity.as_ref().map_or(1., |a| a.get()),
                0.,
            ];
            drive
        })
}

pub fn dots(label: &'static str, light: bool) -> View {
    indicator(label, light, None).size(36., 16.)
}

// Mount the animation only while visible, including the fade-out. The editor
// stays mounted so that a failed request doesn't lose input or keyboard focus.
pub fn field(busy: Signal<Option<Activity>>, job: Activity) -> View {
    component(move |cx| {
        let state = busy.clone();
        let opacity = spring(
            cx,
            0.,
            18.,
            move || if state.get() == Some(job) { 1. } else { 0. },
        );
        let visible = opacity.clone();
        switch_or_none(
            move || visible.get() > 0.,
            move |show, _| {
                let alpha = opacity.clone();
                show.then(|| {
                    indicator(job.label(), false, Some(alpha))
                        .w_full()
                        .h_full()
                        .rounded(23.)
                        .overflow_hidden()
                })
            },
        )
    })
}

#[test]
fn progress_shader_compiles() {
    zgx_gpu::check_layer_shader(PENDING.source()).unwrap();
}
