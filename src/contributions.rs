//! GitHub-style contribution calendar.

use crate::github::ContributionData;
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

fn level_glyph(p: &Painter, level: u8) -> &'static str {
    if p.has_color() {
        "■"
    } else {
        ["·", "░", "▒", "▓", "█"][level.min(4) as usize]
    }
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

/// Number of weeks that fit in `width` cells (two cells per week).
pub fn weeks_that_fit(width: usize) -> usize {
    width.saturating_sub(DAY_LABEL_W).div_ceil(2)
}

/// Renders the calendar (month row, 7 day rows, legend) for the most recent
/// weeks that fit in `width`. Returns nothing if fewer than 4 weeks fit.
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
    let mut lines = Vec::with_capacity(10);

    // Month labels, placed where a new month starts and never overlapping.
    let mut months = Line::new();
    months.pad(DAY_LABEL_W);
    let mut prev_month: Option<u32> = None;
    let mut cursor = 0usize; // columns used after the day-label gutter
    for (wi, date) in first_dates.iter().enumerate() {
        let Some(date) = date else { continue };
        let month = date.month0();
        let x = wi * 2;
        let starts = prev_month.is_some_and(|m| m != month);
        // The first column only gets a label if its month has room to show.
        let first_ok = prev_month.is_none() && date.day() <= 7;
        prev_month = Some(month);
        if (starts || first_ok) && x >= cursor && x + 3 <= n * 2 {
            months.pad(x - cursor);
            months.push(p, gray, MONTHS[month as usize]);
            cursor = x + 3 + 1;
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
            let mut run = String::with_capacity((j - i) * 4);
            for k in i..j {
                if k > 0 {
                    run.push(' ');
                }
                run.push_str(match lvl {
                    Some(l) => level_glyph(p, l),
                    None => " ",
                });
            }
            match lvl {
                Some(l) => line.push(p, Style::fg(level_color(l)), &run),
                None => line.push(p, Style::PLAIN, &run),
            };
            i = j;
        }
        lines.push(line);
    }

    // Legend, right-aligned under the grid.
    let mut legend = Line::new();
    legend.push(p, gray, "Less ");
    for l in 0..=4u8 {
        legend.push(p, Style::fg(level_color(l)), level_glyph(p, l));
        legend.pad(1);
    }
    legend.push(p, gray, "More");
    let grid_w = DAY_LABEL_W + n * 2 - 1;
    let mut aligned = Line::new();
    aligned.pad(grid_w.saturating_sub(legend.width));
    aligned.append(&legend);
    lines.push(aligned);
    lines
}

/// "3,052 contributions in the last year", plus streaks when they fit.
/// Wraps instead of overflowing on narrow terminals.
pub fn summary(data: &ContributionData, p: &Painter, width: usize, today: NaiveDate) -> Vec<Line> {
    let gray = Style::fg(pal::GRAY);
    let number = thousands(data.total as u64);
    let noun = if data.total == 1 {
        "contribution"
    } else {
        "contributions"
    };
    let rest = format!(" {} in the last year", noun);
    let (current, longest) = streaks(data, today);
    let extra = format!(" · streak {}d · best {}d", current, longest);

    let mut line = Line::styled(p, Style::fg(pal::YELLOW).bold(), &number);
    if line.width + display_width(&rest) <= width {
        line.push(p, gray, &rest);
        if line.width + display_width(&extra) <= width {
            line.push(p, gray, &extra);
        }
        return vec![line];
    }
    let mut lines = vec![line];
    let text = format!("{} in the last year", noun);
    for part in wrap(&text, width.saturating_sub(number.len() + 1).max(1)) {
        let last = lines.last_mut().expect("non-empty");
        if last.width + 1 + display_width(&part) <= width {
            last.pad(1);
            last.push(p, gray, &part);
        } else {
            lines.push(Line::styled(p, gray, &part));
        }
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
                if width < DAY_LABEL_W + 7 {
                    assert!(lines.is_empty(), "width {}", width);
                    continue;
                }
                assert_eq!(lines.len(), 9, "width {}", width);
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
        assert_eq!(lines[1].width, DAY_LABEL_W + 10 * 2 - 1);
    }

    #[test]
    fn plain_grid_uses_level_glyphs() {
        let lines = render_grid(&year(), &Painter::plain(), 60, 53);
        assert!(lines.iter().all(|l| !l.text.contains('\x1b')));
        assert!(lines[1..8].iter().any(|l| l.text.contains('█')));
    }

    #[test]
    fn summary_uses_real_total() {
        let d = year();
        let today = NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
        let s = summary(&d, &Painter::plain(), 200, today);
        assert_eq!(s.len(), 1);
        assert!(s[0].text.starts_with(&thousands(d.total as u64)));
        assert!(s[0].text.contains("streak"));
        let narrow = summary(&d, &Painter::plain(), 40, today);
        assert!(!narrow[0].text.contains("streak"));
        for width in [8, 12, 16, 20] {
            for l in summary(&d, &Painter::plain(), width, today) {
                assert!(l.width <= width, "width {}: {:?}", width, l.text);
            }
        }
    }
}
