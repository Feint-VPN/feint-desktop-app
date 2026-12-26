//! Keep the signed app and the privileged helpers on the same package version.
use super::{Core, engine};
use crate::{app::App, desktop::unix::open_link, ui::prelude::*};

impl Core {
    pub(super) fn version(&self) -> String {
        if self.exe == "tpws" {
            return if crate::connection::zapret::available() {
                "components.external"
            } else {
                "components.missing"
            }
            .into();
        }
        if engine::core(self.exe).is_file() {
            self.bundled.into()
        } else {
            "components.missing".into()
        }
    }
}
pub(super) fn release() {
    open_link("https://github.com/bol-van/zapret/releases/latest");
}
pub(super) fn packages(list: View, app: &App) -> View {
    let desk = app.clone();
    list.child(caption("components.update_hint", 13., DIM).text_wrap(true))
        .child(
            action("components.packages", "external", true)
                .h(44.)
                .on_click(move || {
                    if !open_link("https://github.com/Feint-VPN/feint-desktop-app/releases") {
                        desk.note.set("components.open_error".into());
                    }
                }),
        )
}
