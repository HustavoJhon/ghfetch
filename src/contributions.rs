//! GitHub-style contribution calendar (`ghfetch contributions`).

use crate::github::{ContributionData, ContributionWeek};
use crate::theme::{display_width, pal, thousands, wrap, Line, Painter, Rgb, Style};
use chrono::{Datelike, NaiveDate};

const DAY_LABEL_W: usize = 4;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Intensity ramp: empty cell, then four steps from muted to bright green.
pub fn level_color(level: u8) -> Rgb {
    match level {
        0 => pal::BG1,
        1 => pal::mix(pal::BG1, pal::GREEN, 0.45),
        2 => pal::mix(pal::BG1, pal::GREEN, 0.75),
        3 => pal::GREEN,
        _ => pal::GREEN_BRIGHT,
    }
}

/// One cell per day. `▪` leaves a small gap around each day, like GitHub's
/// graph; without colors the level is carried by the glyph itself.
fn level_glyph(p: &Painter, level: u8) -> &'static str {
    if p.has_color() {
        "▪"
    } else {
        ["·", "░", "▒", "▓", "█"][level.min(4) as usize]
    }
}

/// "Less ▪▪▪▪▪ More".
fn legend(p: &Painter) -> Line {
    let gray = Style::fg(pal::GRAY);
    let mut l = Line::styled(p, gray, "Less ");
    for lvl in 0..=4u8 {
        l.push(p, Style::fg(level_color(lvl)), level_glyph(p, lvl));
    }
    l.push(p, gray, " More");
    l
}

/// Current and longest streak of days with at least one contribution.
pub fn streaks(data: &ContributionData, today: NaiveDate) -> (u32, u32) {
    let mut days: Vec<(NaiveDate, bool)> = data
        .weeks
        .iter()
        .flat_map(|w| &w.days)
        .filter_map(|d| {
            let date = NaiveDate::parse_from_str(&d.date, "%Y-%m-%d").ok()?;
            Some((date, d.count > 0 || d.level > 0))
        })
        .filter(|(date, _)| *date <= today)
        .collect();
    days.sort_by_key(|(d, _)| *d);

    let mut longest = 0;
    let mut run = 0;
    let mut prev: Option<NaiveDate> = None;
    for &(date, active) in &days {
        let consecutive = prev.is_some_and(|p| (date - p).num_days() == 1);
        run = match (active, consecutive) {
            (true, true) => run + 1,
            (true, false) => 1,
            (false, _) => 0,
        };
        longest = longest.max(run);
        prev = Some(date);
    }

    // A streak is still "current" if today simply has no contributions yet.
    let mut current = 0;
    let mut expected = today;
    for &(date, active) in days.iter().rev() {
        if date != expected {
            break;
        }
        if !active {
            if date == today {
                expected = date.pred_opt().unwrap_or(date);
                continue;
            }
            break;
        }
        current += 1;
        expected = date.pred_opt().unwrap_or(date);
    }
    (current, longest)
}

/// Number of weeks that fit in `width` cells (one cell per week).
pub fn weeks_that_fit(width: usize) -> usize {
    width.saturating_sub(DAY_LABEL_W)
}

/// Width of the grid for `weeks` weeks, without the legend.
pub fn grid_width(weeks: usize) -> usize {
    DAY_LABEL_W + weeks
}

/// Renders the calendar (month row and 7 day rows, plus the legend) for the
/// most recent weeks that fit in `width`. The legend sits to the right of
/// the last row when there is room, or on its own line otherwise. Returns
/// nothing if fewer than 4 weeks fit.
pub fn render_grid(
    data: &ContributionData,
    p: &Painter,
    width: usize,
    max_weeks: usize,
) -> Vec<Line> {
    let n = weeks_that_fit(width)
        .min(max_weeks.max(1))
        .min(data.weeks.len());
    if n < 4 {
        return Vec::new();
    }
    let weeks = &data.weeks[data.weeks.len() - n..];

    // Grid of levels: grid[weekday][week] (None = no such day).
    let mut grid = vec![vec![None::<u8>; n]; 7];
    let mut first_dates: Vec<Option<NaiveDate>> = vec![None; n];
    for (wi, week) in weeks.iter().enumerate() {
        for day in &week.days {
            let Ok(date) = NaiveDate::parse_from_str(&day.date, "%Y-%m-%d") else {
                continue;
            };
            let wd = date.weekday().num_days_from_sunday() as usize;
            grid[wd][wi] = Some(day.level.min(4));
            if first_dates[wi].is_none_or(|d| date < d) {
                first_dates[wi] = Some(date);
            }
        }
    }

    let gray = Style::fg(pal::GRAY);
    let mut lines = Vec::with_capacity(9);

    // Month labels where a month starts, never overlapping (a label needs
    // three cells plus one of space; months are at least four weeks apart).
    let mut months = Line::new();
    months.pad(DAY_LABEL_W);
    let mut prev_month: Option<u32> = None;
    let mut cursor = 0usize; // columns written after the day-label gutter
    for (x, date) in first_dates.iter().enumerate() {
        let Some(date) = date else { continue };
        let month = date.month0();
        let starts = prev_month.is_some_and(|m| m != month);
        // The first column only gets a label if its month has room to show.
        let first_ok = prev_month.is_none() && date.day() <= 7;
        prev_month = Some(month);
        // Keep at least one space after the previous label.
        let free = cursor == 0 || x > cursor;
        if (starts || first_ok) && free && x + 3 <= n {
            months.pad(x - cursor);
            months.push(p, gray, MONTHS[month as usize]);
            cursor = x + 3;
        }
    }
    lines.push(months);

    for (wd, row) in grid.iter().enumerate() {
        let mut line = Line::new();
        let label = match wd {
            1 => "Mon",
            3 => "Wed",
            5 => "Fri",
            _ => "",
        };
        line.push(p, gray, label);
        line.pad_to(DAY_LABEL_W);
        // Group runs of equal levels so each run gets one escape sequence.
        let mut i = 0;
        while i < n {
            let lvl = row[i];
            let mut j = i;
            while j < n && row[j] == lvl {
                j += 1;
            }
            let glyph = lvl.map_or(" ", |l| level_glyph(p, l));
            let run = glyph.repeat(j - i);
            match lvl {
                Some(l) => line.push(p, Style::fg(level_color(l)), &run),
                None => line.push(p, Style::PLAIN, &run),
            };
            i = j;
        }
        lines.push(line);
    }

    let legend = legend(p);
    let grid_w = grid_width(n);
    if grid_w + 2 + legend.width <= width {
        let last = lines.last_mut().expect("seven day rows");
        last.pad_to(grid_w + 2);
        last.append(&legend);
    } else if legend.width <= grid_w {
        let mut aligned = Line::new();
        aligned.pad(grid_w - legend.width);
        aligned.append(&legend);
        lines.push(aligned);
    }
    lines
}

/// "3,052 contributions in the last year · streak 4d · best 9d", shortened
/// to fit `width`: the period goes first, then the streaks move to their
/// own line. Never truncates and never drops the streaks.
pub fn summary(data: &ContributionData, p: &Painter, width: usize, today: NaiveDate) -> Vec<Line> {
    let gray = Style::fg(pal::GRAY);
    let number = thousands(data.total as u64);
    let noun = if data.total == 1 {
        "contribution"
    } else {
        "contributions"
    };
    let (current, longest) = streaks(data, today);
    let streak = format!("streak {}d · best {}d", current, longest);
    let num_w = display_width(&number);
    for rest in [
        format!(" {} in the last year · {}", noun, streak),
        format!(" {} · {}", noun, streak),
    ] {
        if num_w + display_width(&rest) <= width {
            let mut line = Line::styled(p, Style::fg(pal::YELLOW).bold(), &number);
            line.push(p, gray, &rest);
            return vec![line];
        }
    }
    let mut lines = vec![Line::styled(p, Style::fg(pal::YELLOW).bold(), &number)];
    for part in wrap(noun, width.saturating_sub(num_w + 1).max(1)) {
        let last = lines.last_mut().expect("non-empty");
        if last.width + 1 + display_width(&part) <= width {
            last.pad(1);
            last.push(p, gray, &part);
        } else {
            lines.push(Line::styled(p, gray, &part));
        }
    }
    for part in wrap(&streak, width.max(1)) {
        lines.push(Line::styled(p, gray, &part));
    }
    lines
}

// ====================================================================
// Full calendar view (`ghfetch contributions`)
// ====================================================================

/// Columns per week in the full calendar: a cell and a space.
const CELL_W: usize = 2;
/// Narrowest band worth drawing.
const MIN_BAND_WEEKS: usize = 4;

/// Options for [`view`].
pub struct ViewOptions<'a> {
    pub login: &'a str,
    /// "last 12 months" or "2024".
    pub period: &'a str,
    /// Whether the period ends today (so a current streak makes sense).
    pub ends_today: bool,
    pub today: NaiveDate,
    pub max_weeks: usize,
    /// Glyph shown before the title, when icons are enabled.
    pub icon: Option<String>,
}

/// Terminal width the view needs: room for a few weeks and for the longest
/// fixed line ("Longest streak 365 days").
pub fn min_view_width() -> usize {
    24.max(DAY_LABEL_W + MIN_BAND_WEEKS * CELL_W - 1)
}

/// Heading, calendar and statistics, at most `width` cells wide. The weeks
/// are split into stacked bands when a single row of weeks does not fit, so
/// cells keep their size on narrow terminals. `None` if even one band of
/// four weeks does not fit.
pub fn view(
    data: &ContributionData,
    p: &Painter,
    width: usize,
    o: &ViewOptions,
) -> Option<Vec<Line>> {
    let n = o.max_weeks.max(1).min(data.weeks.len());
    if width < min_view_width() {
        return None;
    }
    let per_band = (width.saturating_sub(DAY_LABEL_W) + 1) / CELL_W;
    let weeks = &data.weeks[data.weeks.len() - n..];
    let bands = n.div_ceil(per_band).max(1);
    let per = n.div_ceil(bands).max(1);

    let mut grid = Vec::new();
    for (i, chunk) in weeks.chunks(per).enumerate() {
        if i > 0 {
            grid.push(Line::new());
        }
        grid.extend(band(chunk, p));
    }
    let grid_w = grid.iter().map(|l| l.width).max().unwrap_or(0);

    let mut lines = heading(p, grid_w.min(width), o);
    lines.push(Line::new());
    lines.extend(grid);
    lines.push(Line::new());
    lines.extend(stats(data, p, width, grid_w, o));
    Some(lines)
}

/// "CONTRIBUTIONS  login · period ─────", wrapping `login · period` onto
/// its own lines when the title and it do not fit together.
fn heading(p: &Painter, width: usize, o: &ViewOptions) -> Vec<Line> {
    let title = Style::fg(pal::GREEN).bold();
    let mut head = Line::new();
    if let Some(icon) = &o.icon {
        head.push(p, title, icon);
        head.pad(2);
    }
    head.push(p, title, "CONTRIBUTIONS");
    let who_w = display_width(o.login) + 3 + display_width(o.period);
    let inline = head.width + 2 + who_w <= width;
    if inline {
        head.pad(2);
        head.push(p, Style::fg(pal::YELLOW).bold(), o.login);
        head.push(p, Style::fg(pal::GRAY), &format!(" · {}", o.period));
    }
    let rule = width.saturating_sub(head.width + 1);
    if rule > 0 {
        head.pad(1);
        head.push(p, Style::fg(pal::BG2), &"─".repeat(rule));
    }
    let mut lines = vec![head];
    if !inline {
        for part in wrap(&format!("{} · {}", o.login, o.period), width.max(1)) {
            lines.push(Line::styled(p, Style::fg(pal::GRAY), &part));
        }
    }
    lines
}

/// Larger cell for the full calendar; without colors the glyph carries the
/// level.
fn big_glyph(p: &Painter, level: u8) -> &'static str {
    if p.has_color() {
        "■"
    } else {
        ["·", "░", "▒", "▓", "█"][level.min(4) as usize]
    }
}

/// Month labels plus seven weekday rows for a run of weeks.
fn band(weeks: &[ContributionWeek], p: &Painter) -> Vec<Line> {
    let n = weeks.len();
    let gray = Style::fg(pal::GRAY);
    let mut grid = vec![vec![None::<u8>; n]; 7];
    let mut first_dates: Vec<Option<NaiveDate>> = vec![None; n];
    for (wi, week) in weeks.iter().enumerate() {
        for day in &week.days {
            let Ok(date) = NaiveDate::parse_from_str(&day.date, "%Y-%m-%d") else {
                continue;
            };
            grid[date.weekday().num_days_from_sunday() as usize][wi] = Some(day.level.min(4));
            if first_dates[wi].is_none_or(|d| date < d) {
                first_dates[wi] = Some(date);
            }
        }
    }

    // A label where each month starts; the band's first column is labelled
    // too when the next label leaves room for it.
    let mut starts: Vec<(usize, u32)> = Vec::new();
    let mut prev: Option<u32> = None;
    for (wi, d) in first_dates.iter().enumerate() {
        let Some(d) = d else { continue };
        let m = d.month0();
        if prev != Some(m) {
            starts.push((wi * CELL_W, m));
        }
        prev = Some(m);
    }
    let mut months = Line::new();
    months.pad(DAY_LABEL_W);
    let width = n * CELL_W - 1;
    let mut cursor = 0usize;
    for (i, &(x, m)) in starts.iter().enumerate() {
        let next = starts.get(i + 1).map_or(usize::MAX, |s| s.0);
        let room = x + 3 <= width && (i > 0 || next >= x + 4);
        if room && (cursor == 0 || x > cursor) {
            months.pad(x - cursor);
            months.push(p, gray, MONTHS[m as usize]);
            cursor = x + 3;
        }
    }
    let mut lines = vec![months];

    for (wd, row) in grid.iter().enumerate() {
        let mut line = Line::new();
        line.push(
            p,
            gray,
            match wd {
                1 => "Mon",
                3 => "Wed",
                5 => "Fri",
                _ => "",
            },
        );
        line.pad_to(DAY_LABEL_W);
        let mut i = 0;
        while i < n {
            let lvl = row[i];
            let mut j = i;
            while j < n && row[j] == lvl {
                j += 1;
            }
            let mut run = String::with_capacity((j - i) * 4);
            for k in i..j {
                if k > 0 {
                    run.push(' ');
                }
                run.push_str(lvl.map_or(" ", |l| big_glyph(p, l)));
            }
            match lvl {
                Some(l) => line.push(p, Style::fg(level_color(l)), &run),
                None => line.push(p, Style::PLAIN, &run),
            };
            i = j;
        }
        lines.push(line);
    }
    lines
}

/// "Less ■ ■ ■ ■ ■ More".
fn big_legend(p: &Painter) -> Line {
    let gray = Style::fg(pal::GRAY);
    let mut l = Line::styled(p, gray, "Less");
    for lvl in 0..=4u8 {
        l.pad(1);
        l.push(p, Style::fg(level_color(lvl)), big_glyph(p, lvl));
    }
    l.push(p, gray, " More");
    l
}

fn days(n: u32) -> String {
    format!("{} {}", n, if n == 1 { "day" } else { "days" })
}

/// Total and streaks under the calendar, with the legend on the right of
/// the first line when it fits.
fn stats(
    data: &ContributionData,
    p: &Painter,
    width: usize,
    grid_w: usize,
    o: &ViewOptions,
) -> Vec<Line> {
    let gray = Style::fg(pal::GRAY);
    let value = Style::fg(pal::FG).bold();
    let in_period = if o.ends_today && o.period.starts_with("last") {
        "in the last year".to_string()
    } else {
        format!("in {}", o.period)
    };
    let active = data.total > 0 || data.weeks.iter().flat_map(|w| &w.days).any(|d| d.level > 0);

    let mut lines: Vec<Line> = Vec::new();
    if active {
        let noun = if data.total == 1 {
            "contribution"
        } else {
            "contributions"
        };
        let text = format!("{} {}", noun, in_period);
        let mut first = Line::styled(
            p,
            Style::fg(pal::YELLOW).bold(),
            &thousands(data.total as u64),
        );
        if first.width + 1 + display_width(&text) <= width {
            first.pad(1);
            first.push(p, gray, &text);
            lines.push(first);
        } else {
            lines.push(first);
            for part in wrap(&text, width.max(1)) {
                lines.push(Line::styled(p, gray, &part));
            }
        }
    } else {
        for part in wrap(&format!("No contributions {}.", in_period), width.max(1)) {
            lines.push(Line::styled(p, gray, &part));
        }
    }

    let (current, longest) = streaks(data, o.today);
    let mut parts: Vec<Line> = Vec::new();
    if o.ends_today {
        let mut l = Line::styled(p, gray, "Current streak ");
        l.push(p, value, &days(current));
        parts.push(l);
    }
    let mut l = Line::styled(p, gray, "Longest streak ");
    l.push(p, value, &days(longest));
    parts.push(l);
    let sep = "   ";
    let joined: usize =
        parts.iter().map(|l| l.width).sum::<usize>() + sep.len() * (parts.len() - 1);
    if joined <= width {
        let mut l = Line::new();
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                l.pad(sep.len());
            }
            l.append(part);
        }
        lines.push(l);
    } else {
        lines.extend(parts);
    }

    let legend = big_legend(p);
    let area = grid_w.min(width);
    if lines[0].width + 2 + legend.width <= area {
        lines[0].pad_to(area - legend.width);
        lines[0].append(&legend);
    } else if legend.width <= width {
        let mut l = Line::new();
        l.pad(area.saturating_sub(legend.width));
        l.append(&legend);
        lines.push(l);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::{ContributionDay, ContributionWeek};
    use crate::terminal::ColorSupport;

    fn data(days: &[(&str, u32)]) -> ContributionData {
        let mut weeks: Vec<ContributionWeek> = Vec::new();
        for &(date, count) in days {
            let d = NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap();
            let day = ContributionDay {
                date: date.into(),
                count,
                level: if count == 0 { 0 } else { count.min(4) as u8 },
            };
            if d.weekday().num_days_from_sunday() == 0 || weeks.is_empty() {
                weeks.push(ContributionWeek { days: vec![day] });
            } else {
                weeks.last_mut().unwrap().days.push(day);
            }
        }
        let total = days.iter().map(|d| d.1).sum();
        ContributionData { weeks, total }
    }

    fn year() -> ContributionData {
        let start = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let days: Vec<(String, u32)> = (0..365)
            .map(|i| {
                let d = start + chrono::Duration::days(i);
                (d.format("%Y-%m-%d").to_string(), (i % 5) as u32)
            })
            .collect();
        let refs: Vec<(&str, u32)> = days.iter().map(|(d, c)| (d.as_str(), *c)).collect();
        data(&refs)
    }

    fn opts(max_weeks: usize) -> ViewOptions<'static> {
        ViewOptions {
            login: "octocat",
            period: "last 12 months",
            ends_today: true,
            today: NaiveDate::from_ymd_opt(2025, 12, 31).unwrap(),
            max_weeks,
            icon: None,
        }
    }

    #[test]
    fn view_fits_every_width_and_keeps_all_weeks() {
        let d = year();
        for p in [Painter::new(ColorSupport::TrueColor), Painter::plain()] {
            for width in [min_view_width(), 30, 40, 60, 80, 110, 160, 220] {
                let lines = view(&d, &p, width, &opts(53)).unwrap();
                for l in &lines {
                    assert!(
                        l.width <= width,
                        "width {}: {} {:?}",
                        width,
                        l.width,
                        l.text
                    );
                    assert_eq!(display_width(&l.text), l.width);
                }
                // Every week is drawn: one Mon cell per week across bands.
                let cells: usize = lines
                    .iter()
                    .filter(|l| l.text.contains("Mon"))
                    .map(|l| l.text.chars().filter(|c| "■·░▒▓█".contains(*c)).count())
                    .sum();
                let mondays = d
                    .weeks
                    .iter()
                    .filter(|w| {
                        w.days.iter().any(|day| {
                            NaiveDate::parse_from_str(&day.date, "%Y-%m-%d")
                                .is_ok_and(|x| x.weekday() == chrono::Weekday::Mon)
                        })
                    })
                    .count();
                assert_eq!(cells, mondays, "width {}", width);
            }
        }
        assert!(view(&d, &Painter::plain(), min_view_width() - 1, &opts(53)).is_none());
    }

    #[test]
    fn view_uses_spaced_cells_and_splits_into_bands() {
        let d = year();
        let wide = view(&d, &Painter::new(ColorSupport::TrueColor), 120, &opts(53)).unwrap();
        let mon = wide.iter().filter(|l| l.text.contains("Mon")).count();
        assert_eq!(mon, 1, "one band at 120 columns");
        let row = wide.iter().find(|l| l.text.contains("Mon")).unwrap();
        assert!(row.text.contains("■ ■") || row.text.contains("■\x1b"));
        assert_eq!(row.width, DAY_LABEL_W + 53 * 2 - 1);
        let narrow = view(&d, &Painter::plain(), 60, &opts(53)).unwrap();
        assert_eq!(narrow.iter().filter(|l| l.text.contains("Mon")).count(), 2);
    }

    #[test]
    fn view_shows_totals_streaks_and_empty_state() {
        let d = year();
        let text: String = view(&d, &Painter::plain(), 120, &opts(53))
            .unwrap()
            .iter()
            .map(|l| l.text.clone() + "\n")
            .collect();
        assert!(text.contains(&format!(
            "{} contributions in the last year",
            thousands(d.total as u64)
        )));
        assert!(text.contains("Current streak") && text.contains("Longest streak"));
        assert!(text.contains("CONTRIBUTIONS") && text.contains("octocat"));
        assert!(text.contains("Less") && text.contains("More"));

        // A past year has no "current" streak.
        let past = ViewOptions {
            period: "2024",
            ends_today: false,
            ..opts(53)
        };
        let text: String = view(&d, &Painter::plain(), 120, &past)
            .unwrap()
            .iter()
            .map(|l| l.text.clone())
            .collect();
        assert!(text.contains("in 2024") && !text.contains("Current streak"));

        let empty = data(&[
            ("2025-03-02", 0),
            ("2025-03-09", 0),
            ("2025-03-16", 0),
            ("2025-03-23", 0),
        ]);
        let text: String = view(&empty, &Painter::plain(), 80, &opts(53))
            .unwrap()
            .iter()
            .map(|l| l.text.clone())
            .collect();
        assert!(
            text.contains("No contributions in the last year."),
            "{}",
            text
        );
    }

    #[test]
    fn streaks_are_computed_from_real_days() {
        let d = data(&[
            ("2025-03-01", 1),
            ("2025-03-02", 2),
            ("2025-03-03", 0),
            ("2025-03-04", 1),
            ("2025-03-05", 1),
            ("2025-03-06", 1),
            ("2025-03-07", 0),
        ]);
        let today = NaiveDate::from_ymd_opt(2025, 3, 7).unwrap();
        // Today has no contributions yet, so the streak ending yesterday counts.
        assert_eq!(streaks(&d, today), (3, 3));
        let later = NaiveDate::from_ymd_opt(2025, 3, 9).unwrap();
        assert_eq!(streaks(&d, later).0, 0);
    }

    #[test]
    fn grid_fits_every_width() {
        let d = year();
        for p in [Painter::new(ColorSupport::TrueColor), Painter::plain()] {
            for width in [10, 20, 40, 60, 80, 110, 200] {
                let lines = render_grid(&d, &p, width, 53);
                if weeks_that_fit(width) < 4 {
                    assert!(lines.is_empty(), "width {}", width);
                    continue;
                }
                // Month row + 7 days, plus a legend row only when the legend
                // does not fit beside the grid.
                assert!((8..=9).contains(&lines.len()), "width {}", width);
                for l in &lines {
                    assert!(l.width <= width, "width {}: {}", width, l.width);
                    assert_eq!(display_width(&l.text), l.width);
                }
            }
        }
    }

    #[test]
    fn grid_places_days_by_weekday_and_respects_max_weeks() {
        // 2025-01-01 is a Wednesday: the partial first week starts at row 3.
        let d = data(&[("2025-01-01", 4), ("2025-01-02", 0), ("2025-01-05", 1)]);
        let lines = render_grid(&d, &Painter::plain(), 80, 53);
        assert!(lines.is_empty(), "two weeks are below the minimum");
        let y = year();
        let lines = render_grid(&y, &Painter::plain(), 200, 10);
        assert_eq!(lines[1].width, grid_width(10));
        // At full width the legend shares the last day row.
        assert_eq!(lines.len(), 8);
        assert!(lines[7].text.ends_with("More"));
        // A year of weeks is half as wide as before: one cell per week.
        let full = render_grid(&y, &Painter::new(ColorSupport::TrueColor), 200, 53);
        assert_eq!(full[1].width, DAY_LABEL_W + 53);
    }

    #[test]
    fn plain_grid_uses_level_glyphs() {
        let lines = render_grid(&year(), &Painter::plain(), 60, 53);
        assert!(lines.iter().all(|l| !l.text.contains('\x1b')));
        assert!(lines[1..8].iter().any(|l| l.text.contains('█')));
        // Cells are adjacent: no spaces inside a row of real days.
        // (The first week starts on a Wednesday, so skip it.)
        let mid: String = lines[3]
            .text
            .chars()
            .skip(DAY_LABEL_W + 1)
            .take(20)
            .collect();
        assert!(!mid.contains(' '), "{:?}", mid);
    }

    #[test]
    fn month_labels_do_not_overlap() {
        let lines = render_grid(&year(), &Painter::plain(), 200, 53);
        let months = &lines[0].text;
        let found: Vec<&str> = MONTHS
            .iter()
            .copied()
            .filter(|m| months.contains(m))
            .collect();
        assert!(found.len() >= 10, "{:?}", months);
        assert!(!months.contains("JanFeb") && !months.ends_with(' '));
    }

    #[test]
    fn summary_uses_real_total_and_keeps_streaks() {
        let d = year();
        let today = NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
        let s = summary(&d, &Painter::plain(), 200, today);
        assert_eq!(s.len(), 1);
        assert!(s[0].text.starts_with(&thousands(d.total as u64)));
        assert!(s[0].text.contains("in the last year") && s[0].text.contains("streak"));
        // Narrower: the period goes, the streaks stay on the same line.
        let mid = summary(&d, &Painter::plain(), 45, today);
        assert_eq!(mid.len(), 1);
        assert!(!mid[0].text.contains("last year") && mid[0].text.contains("streak"));
        for width in [8, 12, 16, 20, 30] {
            let lines = summary(&d, &Painter::plain(), width, today);
            let all: String = lines.iter().map(|l| l.text.as_str()).collect();
            assert!(all.contains("best"), "width {}: {:?}", width, all);
            for l in &lines {
                assert!(l.width <= width, "width {}: {:?}", width, l.text);
            }
        }
    }
}
