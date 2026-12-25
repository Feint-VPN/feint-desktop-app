//! One transient message shared by the page stack and the native modal layer.
use super::{prelude::*, veil::shadow};
use crate::app::App;
use futures_util::future::{AbortHandle, Abortable};
use std::{cell::Cell, rc::Rc, time::Duration};
use zgx_desktop::{TaskSpawner, WindowContext};

#[derive(Clone)]
pub(crate) struct Notice {
    text: Signal<String>,
    timer: Rc<Cell<Option<AbortHandle>>>,
    tasks: TaskSpawner,
}

fn lifetime(message: &str) -> Duration {
    Duration::from_millis((message.chars().count() as u64 * 85).clamp(3800, 9000))
}

impl Notice {
    pub fn new(cx: &WindowContext, initial: Option<&str>) -> Self {
        let note = Self {
            text: cx.ui.signal(String::new()),
            timer: Rc::default(),
            tasks: cx.tasks.clone(),
        };
        if let Some(message) = initial {
            note.set(message.into());
        }
        note
    }

    pub fn is_empty(&self) -> bool {
        self.text.with(String::is_empty)
    }

    pub fn set(&self, message: String) {
        // A repeated validation error renews its timer even if its text is unchanged.
        if let Some(previous) = self.timer.take() {
            previous.abort();
        }
        if !message.is_empty() {
            let duration = lifetime(&crate::i18n::t(&message));
            let (handle, registration) = AbortHandle::new_pair();
            self.timer.set(Some(handle));
            let text = self.text.clone();
            self.tasks.spawn(async move {
                if Abortable::new(zgx::timer::sleep(duration), registration)
                    .await
                    .is_ok()
                {
                    text.set(String::new());
                }
            });
        }
        self.text.set(message);
    }
}

pub(super) fn bubbles(a: &App, in_sheet: bool) -> View {
    let owner = a.sheet.clone();
    let note = a.note.clone();
    let dismiss = note.clone();
    column()
        .w_full()
        .pointer_events(false)
        .items_center()
        .pt(54.)
        .child(morph(
            move || {
                if owner.get().is_some() == in_sheet {
                    note.text.get()
                } else {
                    String::new()
                }
            },
            move |message, _| {
                if message.is_empty() {
                    return div().size(0., 0.).pointer_events(false);
                }
                let close = dismiss.clone();
                column()
                    .max_w(316.)
                    .px(18.)
                    .py(8.)
                    .rounded(20.)
                    .bg(rgb(0x101010))
                    .shadows([shadow(0x00000030, 0., 5., 18., -4.)])
                    .child(
                        caption(&message, 14., 0xffffff)
                            .font_weight(500)
                            .max_w(280.)
                            .line_height(18.)
                            .text_align(zgx::text_layout::TextAlign::Center)
                            .text_wrap(true),
                    )
                    .focus_on_press(false)
                    .pointer_events(true)
                    .on_click(move || {
                        if close.text.with(|s| s == &message) {
                            close.set(String::new());
                        }
                    })
            },
        ))
}

#[test]
fn reading_time_is_bounded_and_counts_characters() {
    assert_eq!(lifetime("Link copied."), Duration::from_millis(3800));
    assert_eq!(lifetime(&"я".repeat(60)), Duration::from_millis(5100));
    assert_eq!(lifetime(&"я".repeat(200)), Duration::from_secs(9));
}
