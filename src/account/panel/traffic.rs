//! UTC buckets match the server's sampling window. Only the visible server page
//! is mounted, even when a day contains hundreds of nodes.
use super::{Page, Panel, Step};
use crate::{
    account::details::{Daily, PAGE, Section},
    connection::bytes,
    i18n::t,
    ui::{prelude::*, sheet::copy},
};
use time::{Date, Duration};

const UP: u32 = 0x9b9ba0;
const HEIGHT: f32 = 106.;

#[derive(Default, Clone, Copy)]
struct Usage {
    down: u64,
    up: u64,
    partial: bool,
}

impl Usage {
    fn add(&mut self, other: Self) {
        self.down = self.down.saturating_add(other.down);
        self.up = self.up.saturating_add(other.up);
        self.partial |= other.partial;
    }
    fn total(self) -> u64 {
        self.down.saturating_add(self.up)
    }
}

impl Daily {
    fn usage(&self) -> Usage {
        Usage {
            down: self.download_bytes,
            up: self.upload_bytes,
            partial: self.partial,
        }
    }
}

struct Day<'a> {
    date: Date,
    rows: &'a [Daily],
    usage: Usage,
}

impl Day<'_> {
    fn page(&self, offset: usize) -> &[Daily] {
        &self.rows[offset.min(self.rows.len())..offset.saturating_add(PAGE).min(self.rows.len())]
    }
}

fn calendar(entries: &[Daily], end: Date, days: u8) -> Vec<Day<'_>> {
    // Rows arrive sorted by descending ISO date, then descending volume.
    (0..days)
        .rev()
        .map(|age| {
            let date = end - Duration::days(age.into());
            let iso = date.to_string();
            let start = entries.partition_point(|s| s.day > iso);
            let stop = entries.partition_point(|s| s.day >= iso);
            let rows = &entries[start..stop];
            let mut usage = Usage::default();
            for row in rows {
                usage.add(row.usage());
            }
            Day { date, rows, usage }
        })
        .collect()
}

// Include today and stop just after the same date last month, clamping
// at month end (e.g. March 31 starts on March 1).
fn month_days(end: Date) -> u8 {
    let previous_last = end - Duration::days(i64::from(end.day()));
    previous_last.day().max(end.day())
}

fn label(date: Date) -> String {
    format!("{:02}.{:02}", date.day(), date.month() as u8)
}

fn summary(usage: Usage, range: String) -> View {
    let legend = |color, arrow: &str, n| {
        row()
            .gap(5.)
            .items_center()
            .child(div().size(8., 8.).rounded(4.).bg(rgb(color)))
            .child(raw_text(format!("{arrow} {}", bytes(n)), 13., INK))
    };
    column()
        .w_full()
        .gap(4.)
        .child(
            row()
                .items_center()
                .child(raw_text(bytes(usage.total()), 23., INK).font_weight(600))
                .child(space())
                .child(raw_text(range, 12., DIM)),
        )
        .child(
            row()
                .items_center()
                .gap(16.)
                .child(legend(INK, "↓", usage.down))
                .child(legend(UP, "↑", usage.up)),
        )
}

impl Panel {
    pub(super) fn history(&self, mut view: View, p: &Page, entries: &[Daily], end: Date) -> View {
        let Section::History(days) = p.section else {
            unreachable!()
        };
        let days = if days == 31 { month_days(end) } else { days };
        let buckets = calendar(entries, end, days);
        if let Step::Day(index) = p.step {
            let day = &buckets[index];
            let jump = |glyph: &str, key: &str, to: usize| {
                let panel = self.clone();
                let disabled = to == index;
                tool(key, glyph)
                    .disabled_when(move || disabled)
                    .on_click(move || panel.day(to))
            };
            view = view.child(
                row()
                    .items_center()
                    .w_full()
                    .child(jump(
                        "left",
                        "common.previous_item",
                        index.saturating_sub(1),
                    ))
                    .child(space())
                    .child(title(format!("{} UTC", day.date), 15.))
                    .child(space())
                    .child(jump(
                        "arrow",
                        "common.next",
                        (index + 1).min(buckets.len() - 1),
                    )),
            );
            return self.servers(view, p, day);
        }
        if days == 1 {
            return self.servers(view, p, &buckets[0]);
        }
        let Some(last) = buckets.iter().rposition(|d| !d.rows.is_empty()) else {
            return view.child(copy("history.empty").py(20.));
        };
        let mut usage = Usage::default();
        let mut peak = 0;
        for day in &buckets {
            usage.add(day.usage);
            peak = peak.max(day.usage.total());
        }
        let range = format!("{} – {} UTC", label(buckets[0].date), label(end));
        let dense = days > 7;
        let mut plot = row().w_full().items_center();
        for (index, day) in buckets.iter().enumerate() {
            let this = self.clone();
            let missing = day.rows.is_empty();
            let value = day.usage;
            let tick = if !dense || index % 5 == 0 {
                format!("{:02}", day.date.day())
            } else {
                String::new()
            };
            let volume = if missing {
                t("history.missing")
            } else {
                format!("↓ {} ↑ {}", bytes(value.down), bytes(value.up))
            };
            let mut slot = column()
                .items_center()
                .h(HEIGHT + 18.)
                .w_full()
                .child(space());
            if value.partial {
                slot = slot.child(raw_text("*", 11., DIM).h(13.));
            }
            slot = slot.child(if missing {
                div().size(6., 2.).rounded(1.).bg(rgb(UP))
            } else if value.total() == 0 {
                div().size(4., 4.).rounded(2.).bg(rgb(INK))
            } else {
                let h = (HEIGHT * value.total() as f32 / peak as f32).max(3.);
                let up = h * value.up as f32 / value.total() as f32;
                column()
                    .h(h)
                    .w_percent(if dense { 68. } else { 58. })
                    .max_w(26.)
                    .rounded(if dense { 3. } else { 7. })
                    .overflow_hidden()
                    .child(div().w_full().h(up).bg(rgb(UP)))
                    .child(div().w_full().h(h - up).bg(rgb(INK)))
            });
            plot = plot.child(
                base_button()
                    .grow()
                    .w(0.)
                    .rounded(7.)
                    .label(format!("{} · {volume}", day.date))
                    .hover(|s| s.bg(rgba(0x0000000c)))
                    .focus(|s| s.bg(rgba(0x00000012)))
                    .child(
                        column()
                            .items_center()
                            .w_full()
                            .gap(5.)
                            .pointer_events(false)
                            .child(slot)
                            .child(raw_text(tick, if dense { 10. } else { 12. }, DIM).h(18.)),
                    )
                    .on_click(move || this.day(index)),
            );
        }
        let plot = component(move |cx| {
            let progress = spring(cx, 0., 13., || 1.);
            plot.reactive_style(move || {
                Styles::new()
                    .transform_origin(0.5, 1.)
                    .scale_xy(1., progress.get().clamp(0., 1.))
            })
        });
        let mut chart = tile()
            .w_full()
            .p(12.)
            .gap(5.)
            .child(summary(usage, range))
            .child(plot);
        let mut notes = Vec::new();
        if usage.partial {
            notes.push(format!("* {}", t("history.incomplete")));
        }
        if buckets.iter().any(|d| d.rows.is_empty()) {
            notes.push(format!("– {}", t("history.missing")));
        }
        if !notes.is_empty() {
            chart = chart.child(raw_text(notes.join("     "), 11., DIM));
        }
        let this = self.clone();
        view.child(chart).child(
            hit()
                .veil()
                .h(40.)
                .w_full()
                .px(14.)
                .child(title("history.servers", 14.))
                .child(space())
                .child(raw_text(label(buckets[last].date), 13., DIM))
                .child(icon("arrow", DIM, 14.))
                .on_click(move || this.day(last)),
        )
    }

    fn day(&self, index: usize) {
        if self.app.loading.get().is_some() {
            return;
        }
        self.page.update(|p| {
            // The previous period can still be fading out for a few frames.
            let (Section::History(days), Some(super::Data::History(_, end))) =
                (p.section, p.data.as_deref())
            else {
                return;
            };
            let count = if days == 31 { month_days(*end) } else { days };
            if count <= 1 || index >= usize::from(count) {
                return;
            }
            p.offset = 0;
            p.step = Step::Day(index);
        });
    }

    fn servers(&self, view: View, p: &Page, day: &Day) -> View {
        if day.rows.is_empty() {
            return view.child(copy("history.empty").py(20.));
        }
        let peak = day.rows[0].usage().total().max(1) as f32;
        let range = if matches!(p.step, Step::List) {
            format!("{} UTC", label(day.date))
        } else {
            t("history.servers")
        };
        let mut chart = tile()
            .w_full()
            .p(12.)
            .gap(10.)
            .child(summary(day.usage, range));
        for s in day.page(p.offset) {
            let v = s.usage();
            let name = if v.partial {
                format!("* {}", s.server)
            } else {
                s.server.clone()
            };
            let bar = row()
                .h(7.)
                .w_full()
                .bg(rgba(0x0000000b))
                .rounded(4.)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w_percent(100. * v.down as f32 / peak)
                        .bg(rgb(INK)),
                )
                .child(
                    div()
                        .h_full()
                        .w_percent(100. * v.up as f32 / peak)
                        .bg(rgb(UP)),
                );
            chart = chart.child(
                column()
                    .gap(4.)
                    .w_full()
                    .child(
                        row()
                            .items_center()
                            .gap(6.)
                            .child(
                                raw_text(name, 13., INK)
                                    .font_weight(600)
                                    .grow()
                                    .w(0.)
                                    .truncate(),
                            )
                            .child(raw_text(
                                format!("↓ {}   ↑ {}", bytes(v.down), bytes(v.up)),
                                12.,
                                DIM,
                            )),
                    )
                    .child(bar),
            );
        }
        if day.usage.partial {
            chart = chart.child(raw_text(format!("* {}", t("history.incomplete")), 11., DIM));
        }
        self.pages(view.child(chart), p, day.rows.len() > p.offset + PAGE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    #[test]
    fn utc_days_distinguish_missing_zero_and_incomplete_across_months() {
        let end = Date::from_calendar_date(2024, Month::March, 2).unwrap();
        let sample = |date: &str, n: u64, partial: bool| Daily {
            day: date.into(),
            server: "s".into(),
            upload_bytes: n,
            download_bytes: n * 3,
            partial,
        };
        let entries = [
            sample("2024-03-02", 0, false),
            sample("2024-02-29", 10, true),
            sample("2024-02-29", 4, false),
            sample("2024-01-31", 1, false),
        ];
        assert_eq!(month_days(end), 29);
        assert_eq!(
            month_days(Date::from_calendar_date(2025, Month::March, 31).unwrap()),
            31
        );
        let days = calendar(&entries, end, 31);
        assert_eq!(days.len(), 31);
        assert_eq!(days[0].date.to_string(), "2024-02-01");
        assert_eq!(days[28].usage.total(), 56);
        assert!(days[28].usage.partial);
        assert!(days[29].rows.is_empty());
        assert_eq!(days[30].usage.total(), 0);
        assert_eq!(days[30].rows.len(), 1);
        assert!(!days[30].usage.partial);
        assert!(calendar(&[], end, 7).iter().all(|d| d.rows.is_empty()));
    }

    #[test]
    fn paging_a_busy_day_keeps_whole_day_totals() {
        let end = Date::from_calendar_date(2026, Month::December, 27).unwrap();
        let rows: Vec<_> = (0..1001)
            .map(|i| Daily {
                server: i.to_string(),
                day: end.to_string(),
                upload_bytes: 2,
                download_bytes: 9,
                partial: i == 1000,
            })
            .collect();
        let days = calendar(&rows, end, 7);
        let today = &days[6];
        assert_eq!(today.usage.total(), 11011);
        assert!(today.usage.partial);
        assert_eq!(today.page(0).len(), 4);
        assert_eq!(today.page(PAGE)[0].server, "4");
        assert_eq!(today.page(1000).len(), 1);
        assert!(today.page(1004).is_empty());
    }
}
