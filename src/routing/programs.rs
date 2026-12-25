use super::{
    icons::{Icons, Source},
    tokens::Programs,
};
use crate::{app::App, ui::prelude::*};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::*,
};

fn running() -> Programs {
    let mut names = std::collections::BTreeMap::new();
    // SAFETY: the snapshot is local to this call. Both enumeration functions
    // write to the same sized structure and the handle is always closed.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Default::default();
        }
        let mut item = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut item);
        while ok != 0 && names.len() < 1024 {
            let end = item
                .szExeFile
                .iter()
                .position(|v| *v == 0)
                .unwrap_or(item.szExeFile.len());
            let name = String::from_utf16_lossy(&item.szExeFile[..end]).to_lowercase();
            if name.ends_with(".exe") && !name.contains(',') {
                names.insert(name, Source::Pid(item.th32ProcessID));
            }
            ok = Process32NextW(snap, &mut item);
        }
        CloseHandle(snap);
    }
    std::rc::Rc::new(std::cell::RefCell::new(names))
}

pub fn field(a: &App) -> View {
    let all = running();
    let cache = Icons::new();
    let field = a.apps.field(a, Some((cache.clone(), all.clone())));
    let browse = a.apps.clone();
    let files = all.clone();
    let note = a.note.clone();
    let picker =
        tool("routing.choose_exe", "folder")
            .size(46., 46.)
            .rounded(23.)
            .on_click(move || {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title(crate::i18n::t("routing.select_app"))
                    .add_filter(crate::i18n::t("routing.program"), &["exe"])
                    .pick_file()
                {
                    if let Some(name) = path.file_name().and_then(|v| v.to_str()).filter(|v| {
                        v.to_ascii_lowercase().ends_with(".exe") && !v.contains([',', ';'])
                    }) {
                        if browse.insert(name, &note) && files.borrow().len() < 1100 {
                            files
                                .borrow_mut()
                                .insert(name.to_lowercase(), Source::File(path));
                        }
                    } else {
                        note.set("routing.invalid_file".into());
                    }
                }
            });
    let draft = a.apps.draft.clone();
    let picked = a.apps.clone();
    let feedback = a.note.clone();
    component(move |cx| {
        let matches = cx.state(Vec::<String>::new());
        let target = matches.clone();
        let data = all.clone();
        cx.retain(cx.runtime().effect(move || {
            let key = draft.get().trim().to_lowercase();
            if key.is_empty() {
                target.set(vec![]);
                return;
            }
            let names = data.borrow();
            let found = names.keys().filter(|n| n.starts_with(&key)).chain(
                names
                    .keys()
                    .filter(|n| !n.starts_with(&key) && n.trim_end_matches(".exe").contains(&key)),
            );
            target.set(found.take(2).cloned().collect());
        }));
        let count = matches.clone();
        let extent = spring(cx, 0., 20., move || count.with(Vec::len) as f32 * 34.);
        let list = morph(
            move || matches.get(),
            move |names, _| {
                let mut list = column().w_full();
                for name in names {
                    let value = picked.clone();
                    let note = feedback.clone();
                    list = list.child(
                        base_button()
                            .h(34.)
                            .px(10.)
                            .justify_start()
                            .hover(|s| s.bg(rgba(0x0000000c)))
                            .child(cache.view(all.borrow().get(&name).cloned(), 21.))
                            .child(raw_text(name.clone(), 14., INK).w(0.).grow().truncate())
                            .child(icon("plus", DIM, 14.))
                            .on_click(move || {
                                value.insert(&name, &note);
                            }),
                    );
                }
                list
            },
        );
        column()
            .child(
                row()
                    .gap(7.)
                    .items_center()
                    .child(column().grow().w(0.).child(field))
                    .child(picker),
            )
            .child(
                column()
                    .overflow_hidden()
                    .reactive_style(move || Styles::new().h(extent.get().max(0.)))
                    .child(column().shrink_0().child(list)),
            )
    })
}
