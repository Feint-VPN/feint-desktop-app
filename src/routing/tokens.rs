use super::icons::{Icons, Source};
use crate::{app::App, ui::prelude::*};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
use zgx::input::Key;
pub type Programs = Rc<RefCell<BTreeMap<String, Source>>>;
#[derive(Clone)]
pub struct Tokens {
    items: Signal<Vec<String>>,
    pub draft: Signal<String>,
    cursor: Signal<usize>,
}
fn merged(current: &[String], extra: &str) -> Option<Vec<String>> {
    if extra.len() > 4096 {
        return None;
    }
    let mut list = current.to_vec();
    for token in extra
        .split([',', ';', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !list.iter().any(|v| v.eq_ignore_ascii_case(token)) {
            list.push(token.to_owned());
        }
    }
    (list.join(", ").len() <= 4096).then_some(list)
}
impl Tokens {
    pub fn new(cx: &zgx_desktop::WindowContext, values: Vec<String>) -> Self {
        Self {
            items: cx.ui.signal(values),
            draft: cx.ui.signal(String::new()),
            cursor: cx.ui.signal(usize::MAX),
        }
    }
    pub(crate) fn reset(&self, items: Vec<String>) {
        self.items.set(items);
        self.draft.set(String::new());
        self.cursor.set(usize::MAX);
    }
    pub fn raw(&self) -> String {
        self.items.get().join(", ")
    }
    pub fn commit(&self, note: &crate::ui::notice::Notice) -> bool {
        self.insert(&self.draft.get(), note)
    }
    pub fn insert(&self, s: &str, note: &crate::ui::notice::Notice) -> bool {
        let Some(list) = merged(&self.items.with_untracked(Clone::clone), s) else {
            note.set("routing.field_limit".into());
            return false;
        };
        self.items.set(list);
        self.draft.set(String::new());
        self.cursor.set(usize::MAX);
        note.set(String::new());
        true
    }
    fn chip(&self, icons: Option<(Icons, Programs)>) -> View {
        let read = self.clone();
        let owner = self.clone();
        morph(
            move || {
                let n = read.items.with(Vec::len);
                let idx = read.cursor.get().min(n.saturating_sub(1));
                (
                    n,
                    idx,
                    read.items.with(|l| l.get(idx).cloned().unwrap_or_default()),
                )
            },
            move |(n, idx, name), _| {
                if n == 0 {
                    return row().size(0., 32.);
                }
                let select = owner.clone();
                let remove = owner.clone();
                let edit = owner.clone();
                let mut strip = row().h(32.).items_center().gap(3.).w_full();
                if n > 1 {
                    strip = strip.child(
                        base_button()
                            .h(30.)
                            .px(2.)
                            .label(crate::i18n::t("common.previous_item"))
                            .child(caption(format!("+{}", n - 1), 12., DIM))
                            .on_click(move || {
                                select.cursor.set(if idx == 0 { n - 1 } else { idx - 1 });
                            }),
                    );
                }
                let symbol = if let Some((cache, files)) = &icons {
                    cache.view(files.borrow().get(&name.to_lowercase()).cloned(), 17.)
                } else {
                    icon("world", INK, 16.)
                };
                let item = name.clone();
                let name_to_remove = name.clone();
                let tag = base_button()
                    .label(&name)
                    .gap(4.)
                    .grow()
                    .w(0.)
                    .justify_start()
                    .child(symbol)
                    .child(
                        raw_text(name, 12., INK)
                            .font_weight(600)
                            .truncate()
                            .w(0.)
                            .grow(),
                    )
                    .on_click(move || {
                        if edit.draft.get().is_empty()
                            && edit.items.with(|list| list.get(idx) == Some(&item))
                        {
                            edit.items.update(|list| {
                                list.remove(idx);
                            });
                            edit.draft.set(item.clone());
                        }
                    });
                strip.child(
                    row()
                        .items_center()
                        .h(32.)
                        .pl(8.)
                        .pr(3.)
                        .gap(1.)
                        .grow()
                        .w(0.)
                        .rounded(16.)
                        .bg(rgba(0x00000013))
                        .child(tag)
                        .child(
                            base_button()
                                .size(23., 23.)
                                .label(crate::i18n::t("common.remove"))
                                .rounded(12.)
                                .hover(|s| s.bg(rgba(0x00000013)))
                                .child(icon("close", INK, 14.))
                                .on_click(move || {
                                    remove.items.update(|list| {
                                        if list.get(idx) == Some(&name_to_remove) {
                                            list.remove(idx);
                                        }
                                    });
                                    remove.cursor.set(usize::MAX);
                                }),
                        ),
                )
            },
        )
    }
    pub fn field(&self, a: &App, icons: Option<(Icons, Programs)>) -> View {
        let tokens = self.clone();
        let note = a.note.clone();
        component(move |cx| {
            let app = icons.is_some();
            let paste = tokens.clone();
            let validation = note.clone();
            cx.retain(cx.runtime().effect(move || {
                let s = paste.draft.get();
                if let Some((head, tail)) = s.rsplit_once([',', ';', '\n'])
                    && paste.insert(head, &validation)
                {
                    paste.draft.set(tail.trim_start().to_owned());
                }
            }));
            let query = tokens.clone();
            let target = tokens.items.clone();
            let cursor = tokens.cursor.clone();
            let width = move || {
                target.with(|list| {
                    if list.is_empty() {
                        return 0.;
                    }
                    let name = &list[cursor.get().min(list.len() - 1)];
                    let span = 59. + name.chars().count() as f32 * 7.;
                    let extra = if list.len() > 1 { 25. } else { 0. };
                    (span + extra).min(if app { 146. } else { 165. })
                })
            };
            let reveal = spring(cx, width(), 22., width);
            let focused = cx.state(false);
            let focus = focused.clone();
            let tint = spring(cx, 0., 18., move || if focus.get() { 1. } else { 0. });
            let msg = note.clone();
            let field = text_input(
                if app {
                    "routing.apps"
                } else {
                    "routing.domains"
                },
                tokens.draft.clone(),
            )
            .selection_color(rgba(0x00000024))
            .border(0.)
            .p(0.)
            .bg(rgba(CLEAR))
            .focus(|s| s.bg(rgba(CLEAR)).border(0.))
            .hover(|s| s.bg(rgba(CLEAR)))
            .text_size(14.)
            .text_color(rgb(INK))
            .h(32.)
            .py(6.)
            .on_event(move |e| match e.event {
                InputEvent::Focus => {
                    focused.set(true);
                }
                InputEvent::Blur => {
                    focused.set(false);
                }
                InputEvent::KeyDown {
                    key: Key::Enter, ..
                } => {
                    e.prevent_default();
                    e.stop_propagation();
                    query.commit(&note);
                }
                InputEvent::KeyDown {
                    key: Key::Backspace,
                    ..
                } if query.draft.get().is_empty() => {
                    e.prevent_default();
                    query.items.update(|v| {
                        v.pop();
                    });
                    query.cursor.set(usize::MAX);
                }
                _ => {}
            });
            let has = tokens.items.clone();
            let draft = tokens.draft.clone();
            let hint = morph(
                move || (has.with(Vec::is_empty), draft.get().is_empty()),
                move |(empty, blank), _| {
                    caption(
                        if !blank {
                            ""
                        } else if !empty {
                            "common.more"
                        } else if app {
                            "routing.app_name"
                        } else {
                            "example.com"
                        },
                        14.,
                        0x787878,
                    )
                    .truncate()
                },
            );
            let val = tokens.draft.clone();
            row()
                .veil()
                .h(46.)
                .px(7.)
                .items_center()
                .gap(4.)
                .rounded(23.)
                .reactive_style(move || {
                    Styles::new().bg(rgba(0xffffff00 | (115. + 65. * tint.get()) as u32))
                })
                .child(
                    row()
                        .overflow_hidden()
                        .items_center()
                        .child(tokens.chip(icons))
                        .reactive_style(move || Styles::new().w(reveal.get())),
                )
                .child(
                    overlay().w(0.).grow().h(32.).child(field).child(
                        column()
                            .justify_center()
                            .pointer_events(false)
                            .child(hint.pointer_events(false)),
                    ),
                )
                .child(
                    base_button()
                        .size(28., 28.)
                        .rounded(14.)
                        .label(crate::i18n::t("common.add"))
                        .hover(|s| s.bg(rgba(0x0000000e)))
                        .child(icon("plus", INK, 17.))
                        .disabled_when(move || val.get().trim().is_empty())
                        .on_click(move || {
                            tokens.commit(&msg);
                        }),
                )
        })
    }
}
#[test]
fn tokens_are_unique_ordered_and_bounded() {
    assert_eq!(
        merged(&["one".into()], "one, two; TWO\nthree").unwrap(),
        ["one", "two", "three"]
    );
    assert!(merged(&[], &"x".repeat(4097)).is_none());
}
