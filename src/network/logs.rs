use crate::{
    app::{App, Desk},
    connection::output,
    ui::prelude::*,
};
use std::time::Duration;
const PAGE: usize = 24;
pub(crate) fn line(source: &str, message: &str) -> String {
    let t = std::time::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs()
        % 86400;
    format!(
        "{:02}:{:02}:{:02} {source}  {message}",
        t / 3600,
        t / 60 % 60,
        t % 60
    )
}
fn append(lines: &mut Vec<String>, entry: String) {
    if lines.len() >= 160 {
        lines.remove(0);
    }
    lines.push(entry);
}
fn flush(logs: &Signal<Vec<String>>) {
    let batch = output::drain();
    if !batch.is_empty() {
        logs.update(|v| {
            for row in batch {
                append(v, row);
            }
        });
    }
}
impl Desk {
    pub(super) fn record(&self, message: &str) {
        flush(&self.logs);
        self.logs
            .update(|v| append(v, line("Feint", &crate::i18n::t(message))));
    }
    pub fn log(&self, message: &'static str) {
        self.record(message);
    }
}
pub fn view(a: &App, cx: &mut Context) -> View {
    flush(&a.logs);
    let watch = a.logs.clone();
    let owner = std::rc::Rc::downgrade(a);
    a.tasks.spawn(async move {
        loop {
            zgx::timer::sleep(Duration::from_millis(450)).await;
            if owner
                .upgrade()
                .is_none_or(|a| a.scene.get() != crate::app::Scene::Logs)
            {
                break;
            }
            flush(&watch);
        }
    });
    let page = cx.state(0usize);
    let filter = cx.state(false);
    let clear = a.logs.clone();
    let reset = page.clone();
    let mut bar = row().gap(6.).items_center();
    for (flag, name) in [(false, "common.all"), (true, "logs.cores")] {
        let selected = filter.clone();
        let on = filter.clone();
        let p = page.clone();
        let k = spring(cx, if flag { 0. } else { 1. }, 20., move || {
            if selected.get() == flag { 1. } else { 0. }
        });
        bar = bar.child(
            base_button()
                .h(36.)
                .px(14.)
                .rounded(18.)
                .reactive_style(move || {
                    Styles::new().bg(rgba(0xffffff00 | (k.get() * 232.) as u32))
                })
                .child(title(name, 14.))
                .on_click(move || {
                    p.set(0);
                    on.set(flag);
                }),
        );
    }
    let toolbar = bar.child(space()).child(caption("UTC", 12., DIM)).child(
        tool("logs.clear", "trash").on_click(move || {
            output::drain();
            clear.set(Vec::new());
            reset.set(0);
        }),
    );
    let entries = a.logs.clone();
    let cursor = page.clone();
    let stream = morph(
        move || (filter.get(), cursor.get(), entries.get()),
        move |(cores, n, lines), cx| {
            let matches = || {
                lines
                    .iter()
                    .rev()
                    .filter(|l| !cores || !l.contains(" Feint  "))
            };
            let count = matches().count();
            let last = count.saturating_sub(1) / PAGE;
            let n = n.min(last);
            let mut buffer = String::new();
            for row in matches().skip(n * PAGE).take(PAGE) {
                buffer.push_str(row);
                buffer.push('\n');
            }
            if buffer.is_empty() {
                buffer.push_str(&crate::i18n::t(if cores {
                    "logs.waiting"
                } else {
                    "logs.cleared"
                }));
            }
            let mut terminal = column().grow().h(0.).gap(6.).child(
                scroll(cx.state(0.))
                    .grow()
                    .w_full()
                    .h(0.)
                    .overscroll_contain()
                    .child(
                        text(buffer)
                            .w_full()
                            .pr(5.)
                            .text_wrap(true)
                            .text_size(12.5)
                            .font_family("Consolas")
                            .line_height(19.)
                            .text_color(rgb(0xeeeeee))
                            .selectable(true)
                            .selection_color(rgba(0xffffff46)),
                    ),
            );
            if last > 0 {
                let prev = page.clone();
                let next = page.clone();
                terminal = terminal.child(
                    row()
                        .gap(12.)
                        .items_center()
                        .justify_center()
                        .h(30.)
                        .child(
                            base_button()
                                .label(crate::i18n::t("logs.newer"))
                                .size(34., 30.)
                                .child(icon("left", 0xffffff, 15.))
                                .disabled(n == 0)
                                .on_click(move || {
                                    prev.set(n.saturating_sub(1));
                                }),
                        )
                        .child(caption(format!("{} / {}", n + 1, last + 1), 12., 0xbbbbbb))
                        .child(
                            base_button()
                                .label(crate::i18n::t("logs.older"))
                                .size(34., 30.)
                                .child(icon("arrow", 0xffffff, 15.))
                                .disabled(n >= last)
                                .on_click(move || {
                                    next.set(n + 1);
                                }),
                        ),
                );
            }
            terminal
        },
    );
    column()
        .grow()
        .h(0.)
        .px(14.)
        .gap(10.)
        .pt(5.)
        .child(toolbar)
        .child(
            column()
                .grow()
                .h(0.)
                .p(15.)
                .rounded(23.)
                .bg(rgb(0x171719))
                .overflow_hidden()
                .child(stream),
        )
}
#[test]
fn log_has_a_fixed_limit() {
    let mut rows = vec![];
    for i in 0..2500 {
        append(&mut rows, line("Feint", &i.to_string()));
    }
    assert_eq!(rows.len(), 160);
    assert!(rows[0].ends_with("2340"));
}
