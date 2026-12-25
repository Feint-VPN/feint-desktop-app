use super::{prelude::*, veil};
use crate::app::{Activity, App};
pub(crate) fn input(label: &str, hint: &str, value: Signal<String>, secret: bool) -> View {
    let field = text_input(crate::i18n::t(label), value)
        .secure(secret)
        .selection_color(rgba(0x00000032))
        .placeholder(crate::i18n::t(if secret { "" } else { hint }))
        .placeholder_color(rgb(0x707070))
        .h(44.)
        .px(14.)
        .py(10.)
        .rounded(RADIUS)
        .text_color(rgb(INK))
        .text_size(15.)
        .border(0.)
        .border_over(true);
    component(move |cx| veil::field(cx, field))
}

// Secure editors mask placeholder text too. Draw an inert hint above an empty field.
pub(crate) fn secret_field(
    d: &App,
    job: Option<Activity>,
    label: &'static str,
    value: Signal<String>,
    trailing: Option<View>,
) -> View {
    let right = if trailing.is_some() { 50. } else { 14. };
    let locked = d.loading.clone();
    let waiting = d.loading.clone();
    let mut field = overlay()
        .w_full()
        .h(46.)
        .child(
            input(label, "", value.clone(), true)
                .pr(right)
                .disabled_when(move || job.is_some() && locked.get() == job)
                .h(46.)
                .rounded(23.),
        )
        .child(
            row()
                .items_center()
                .pl(15.)
                .pr(right)
                .pointer_events(false)
                .child(
                    caption(label, 15., 0x707070)
                        .truncate()
                        .pointer_events(false),
                )
                .reactive_style(move || {
                    Styles::new().opacity(
                        if value.get().is_empty() && (job.is_none() || waiting.get() != job) {
                            1.
                        } else {
                            0.
                        },
                    )
                }),
        );
    if let Some(icon) = trailing {
        field = field.child(icon.absolute().top(5.).right(5.));
    }
    if let Some(task) = job {
        let state = d.loading.clone();
        let pointer = state.clone();
        field = field
            .pointer_events_when(move || pointer.get() != Some(task))
            .description_when(move || {
                if state.get() == Some(task) {
                    task.label().into()
                } else {
                    String::new()
                }
            })
            .child(crate::ui::progress::field(d.loading.clone(), task));
    }
    field
}
