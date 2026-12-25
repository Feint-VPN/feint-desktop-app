use crate::{app::App, connection::engine, ui::prelude::*};

pub fn view(_: &App) -> View {
    let mut list = column().grow().gap(10.).px(14.).pt(6.);
    for (name, exe, version) in [
        ("sing-box", "sing-box", "1.14.11"),
        ("Xray", "xray", "26.12.22"),
    ] {
        let label = if engine::core(exe).is_file() {
            version
        } else {
            "Нет файла"
        };
        list = list.child(
            tile().p(14.).child(
                row()
                    .items_center()
                    .gap(10.)
                    .child(icon("layers", INK, 21.))
                    .child(title(name, 17.))
                    .child(space())
                    .child(caption(label, 14., DIM)),
            ),
        );
    }
    list.child(space())
        .child(caption("Ядра обновляются вместе с Feint.", 13., DIM).text_wrap(true))
}
