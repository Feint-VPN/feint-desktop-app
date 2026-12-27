pub(crate) mod api;
mod avatar;
mod details;
pub(crate) mod panel;
pub(crate) use details::Section;
mod login;
mod state;
mod view;
pub(crate) use login::account_form;
pub(crate) use view::{footer, form, view};

pub(crate) mod wallet;
use crate::ui::prelude::*;
fn tabs(
    labels: Vec<&'static str>,
    read: impl Fn() -> usize + 'static,
    select: impl Fn(usize) + Clone + 'static,
) -> View {
    component(move |cx| {
        let read = std::rc::Rc::new(read);
        let width = 100. / labels.len() as f32;
        let target = read.clone();
        let pos = spring(cx, read() as f32, 18., move || target() as f32);
        let indicator = row()
            .pointer_events(false)
            .child(div().reactive_style(move || Styles::new().w_percent(width * pos.get())))
            .child(div().w_percent(width).rounded(18.).veil().bg(rgb(0xffffff)));
        let mut buttons = row();
        for (i, key) in labels.into_iter().enumerate() {
            let read = read.clone();
            let select = select.clone();
            buttons = buttons.child(
                base_button()
                    .grow()
                    .w(0.)
                    .rounded(18.)
                    .pressed_when(move || read() == i)
                    .child(title(key, 13.).truncate())
                    .on_click(move || select(i)),
            );
        }
        overlay()
            .bg(rgba(0x00000010))
            .w_full()
            .h(42.)
            .p(3.)
            .rounded(21.)
            .child(indicator)
            .child(buttons)
    })
}
