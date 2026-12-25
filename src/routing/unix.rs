use crate::{app::App, ui::prelude::*};

#[derive(Clone)]
pub struct Source;
#[derive(Clone)]
pub struct Icons;
impl Icons {
    pub fn view(&self, _: Option<Source>, size: f32) -> View {
        icon("desktop", DIM, size)
    }
}

pub fn field(a: &App) -> View {
    let browse = a.apps.clone();
    let note = a.note.clone();
    row()
        .items_center()
        .gap(6.)
        .child(a.apps.field(a, Some((Icons, Default::default()))).grow())
        .child(
            tool("routing.select_app", "folder")
                .size(46., 46.)
                .rounded(23.)
                .on_click(move || {
                    if let Some(path) = rfd::FileDialog::new().pick_file()
                        && let Some(name) = path.file_name().and_then(|f| f.to_str())
                    {
                        if name.contains([',', ';', '\n']) {
                            note.set("routing.process_required".into());
                        } else {
                            browse.insert(name, &note);
                        }
                    }
                }),
        )
}
