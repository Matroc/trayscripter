//! Five-field cron expressions from `<swiftbar.schedule>`.
//!
//! Supported syntax is the Vixie subset SwiftBar documents: `*`, `?` in the
//! day fields, numbers, three-letter month and weekday names, comma lists,
//! ranges and `/step` suffixes. Occurrences are computed in the offset of the
//! instant passed to [`Schedule::next_after`], so a schedule follows the
//! user's local wall clock.

use std::time::Duration;

use time::{Date, OffsetDateTime, PrimitiveDateTime};

/// Calendar days searched for a matching occurrence: eight years plus slack,
/// enough to cross the Gregorian leap-day gap around a non-leap century
/// (2096-02-29 to 2104-02-29 is 2920 days).
const MAX_DAYS: u32 = 2922;

const MONTH_NAMES: [(&str, u32); 12] = [
    ("JAN", 1),
    ("FEB", 2),
    ("MAR", 3),
    ("APR", 4),
    ("MAY", 5),
    ("JUN", 6),
    ("JUL", 7),
    ("AUG", 8),
    ("SEP", 9),
    ("OCT", 10),
    ("NOV", 11),
    ("DEC", 12),
];

const WEEKDAY_NAMES: [(&str, u32); 7] = [
    ("SUN", 0),
    ("MON", 1),
    ("TUE", 2),
    ("WED", 3),
    ("THU", 4),
    ("FRI", 5),
    ("SAT", 6),
];

/// One cron field as a bit set offset by the field minimum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Field {
    bits: u64,
    min: u32,
    /// True for a raw field that starts with `*`, or is `?`. Vixie cron gives
    /// the day-of-month and day-of-week fields star semantics separately from
    /// their value sets, and `*/2` counts as a star.
    star: bool,
}

impl Field {
    fn set(&mut self, value: u32) {
        self.bits |= 1 << (value - self.min);
    }

    fn matches(&self, value: u32) -> bool {
        value >= self.min && (self.bits >> (value - self.min)) & 1 == 1
    }

    /// Every allowed value in ascending order.
    fn values(&self) -> impl Iterator<Item = u32> {
        let bits = self.bits;
        let min = self.min;
        (0..64u32)
            .filter(move |bit| (bits >> bit) & 1 == 1)
            .map(move |bit| min + bit)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    minute: Field,
    hour: Field,
    dom: Field,
    month: Field,
    dow: Field,
}

impl Schedule {
    /// Parse a five-field expression: minute, hour, day-of-month, month,
    /// day-of-week.
    pub fn parse(text: &str) -> Result<Schedule, String> {
        let tokens: Vec<&str> = text.split_ascii_whitespace().collect();
        if tokens.len() != 5 {
            return Err(format!("expected 5 fields, got {}", tokens.len()));
        }
        let minute = parse_field(tokens[0], 0, 59, &[], "minute", false)?;
        let hour = parse_field(tokens[1], 0, 23, &[], "hour", false)?;
        let dom = parse_field(tokens[2], 1, 31, &[], "day-of-month", true)?;
        let month = parse_field(tokens[3], 1, 12, &MONTH_NAMES, "month", false)?;
        let mut dow = parse_field(tokens[4], 0, 7, &WEEKDAY_NAMES, "day-of-week", true)?;
        // 7 is Sunday, the same day as 0.
        if dow.bits & (1 << 7) != 0 {
            dow.bits &= !(1 << 7);
            dow.bits |= 1;
        }
        Ok(Schedule {
            minute,
            hour,
            dom,
            month,
            dow,
        })
    }

    /// The first occurrence strictly after `after`, in `after`'s offset.
    pub fn next_after(&self, after: OffsetDateTime) -> Option<OffsetDateTime> {
        let minute = after.replace_second(0).ok()?.replace_nanosecond(0).ok()?;
        let start = minute + Duration::from_secs(60);
        let offset = start.offset();
        let mut date = start.date();
        for day_index in 0..MAX_DAYS {
            if self.month.matches(u32::from(date.month() as u8)) && self.day_matches(date) {
                if let Some(candidate) = self.first_time_on(date, start, offset) {
                    return Some(candidate);
                }
            }
            if day_index + 1 == MAX_DAYS {
                break;
            }
            date = date.next_day()?;
        }
        None
    }

    fn day_matches(&self, date: Date) -> bool {
        let dom = self.dom.matches(u32::from(date.day()));
        let dow = self
            .dow
            .matches(u32::from(date.weekday().number_days_from_sunday()));
        if self.dom.star || self.dow.star {
            // Vixie cron: a star day field narrows the other to an intersection.
            dom && dow
        } else {
            // Two restricted day fields select the union.
            dom || dow
        }
    }

    fn first_time_on(
        &self,
        date: Date,
        start: OffsetDateTime,
        offset: time::UtcOffset,
    ) -> Option<OffsetDateTime> {
        let first_day = date == start.date();
        let first_hour = start.hour();
        for hour in self
            .hour
            .values()
            .filter(|hour| !first_day || *hour >= u32::from(first_hour))
        {
            let first_minute = if first_day && hour == u32::from(first_hour) {
                u32::from(start.minute())
            } else {
                0
            };
            for minute in self
                .minute
                .values()
                .filter(|minute| *minute >= first_minute)
            {
                let candidate = PrimitiveDateTime::new(
                    date,
                    time::Time::from_hms(hour as u8, minute as u8, 0).ok()?,
                )
                .assume_offset(offset);
                if candidate >= start {
                    return Some(candidate);
                }
            }
        }
        None
    }
}

/// Split a `<swiftbar.schedule>` value on `|`, trim, drop empty parts. Valid
/// expressions are returned parsed; each invalid one as `"<expr>: <error>"`.
pub fn parse_alternatives(text: &str) -> (Vec<Schedule>, Vec<String>) {
    let mut schedules = Vec::new();
    let mut errors = Vec::new();
    for part in text.split('|') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        match Schedule::parse(part) {
            Ok(schedule) => schedules.push(schedule),
            Err(e) => errors.push(format!("{part}: {e}")),
        }
    }
    (schedules, errors)
}

fn parse_field(
    raw: &str,
    min: u32,
    max: u32,
    names: &[(&str, u32)],
    name: &str,
    allow_question: bool,
) -> Result<Field, String> {
    let text = raw.trim();
    let star = text == "?" || text.starts_with('*');
    if text == "?" || text == "*" {
        if text == "?" && !allow_question {
            return Err(format!(
                "{name}: ? is only valid for day-of-month and day-of-week"
            ));
        }
        return Ok(Field {
            bits: all_bits(min, max),
            min,
            star,
        });
    }
    if text.is_empty() {
        return Err(format!("{name}: empty field"));
    }
    let mut field = Field { bits: 0, min, star };
    for term in text.split(',') {
        let term = term.trim();
        if term.is_empty() {
            return Err(format!("{name}: empty list entry"));
        }
        let (base, step) = match term.split_once('/') {
            Some((base, step)) => {
                let step: u32 = step
                    .trim()
                    .parse()
                    .map_err(|_| format!("{name}: invalid step {step:?}"))?;
                if step == 0 {
                    return Err(format!("{name}: step must be at least 1"));
                }
                (base.trim(), Some(step))
            }
            None => (term, None),
        };
        if base == "*" {
            set_stepped(&mut field, min, max, step.unwrap_or(1));
            continue;
        }
        if let Some((low, high)) = base.split_once('-') {
            let low = field_value(low.trim(), min, max, names, name)?;
            let high = field_value(high.trim(), min, max, names, name)?;
            if low > high {
                return Err(format!("{name}: range {low}-{high} is reversed"));
            }
            set_stepped(&mut field, low, high, step.unwrap_or(1));
            continue;
        }
        if step.is_some() {
            return Err(format!("{name}: a step needs a range or *"));
        }
        let value = field_value(base, min, max, names, name)?;
        field.set(value);
    }
    Ok(field)
}

fn all_bits(min: u32, max: u32) -> u64 {
    let mut bits = 0;
    for value in min..=max {
        bits |= 1 << (value - min);
    }
    bits
}

fn set_stepped(field: &mut Field, low: u32, high: u32, step: u32) {
    let mut value = low;
    loop {
        field.set(value);
        match value.checked_add(step) {
            Some(next) if next <= high => value = next,
            _ => break,
        }
    }
}

fn field_value(
    raw: &str,
    min: u32,
    max: u32,
    names: &[(&str, u32)],
    name: &str,
) -> Result<u32, String> {
    if let Ok(value) = raw.parse::<u32>() {
        if value < min || value > max {
            return Err(format!("{name}: {raw} is out of range {min}-{max}"));
        }
        return Ok(value);
    }
    for (candidate, value) in names {
        if candidate.eq_ignore_ascii_case(raw) {
            return Ok(*value);
        }
    }
    Err(format!("{name}: unknown value {raw:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after_2026_11_06() -> OffsetDateTime {
        // A Friday, 10:03:30, two hours east of UTC.
        PrimitiveDateTime::new(
            Date::from_calendar_date(2026, time::Month::November, 6).unwrap(),
            time::Time::from_hms(10, 3, 30).unwrap(),
        )
        .assume_offset(time::UtcOffset::from_hms(2, 0, 0).unwrap())
    }

    fn stamp(text: &str) -> String {
        let schedule = Schedule::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        schedule
            .next_after(after_2026_11_06())
            .unwrap_or_else(|| panic!("{text}: no occurrence"))
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap()
    }

    #[test]
    fn steps_and_next_daily_run() {
        assert_eq!(stamp("*/15 * * * *"), "2026-11-06T10:15:00+02:00");
        assert_eq!(stamp("0 0 * * *"), "2026-11-07T00:00:00+02:00");
    }

    #[test]
    fn weekday_ranges_skip_the_weekend() {
        assert_eq!(stamp("0 9 * * 1-5"), "2026-11-09T09:00:00+02:00");
    }

    #[test]
    fn lists_pick_the_next_entry() {
        assert_eq!(stamp("5,10,15 * * * *"), "2026-11-06T10:05:00+02:00");
    }

    #[test]
    fn month_names_roll_over_the_year() {
        assert_eq!(stamp("0 0 1 JAN *"), "2027-01-01T00:00:00+02:00");
    }

    #[test]
    fn leap_day_is_found_across_years() {
        assert_eq!(stamp("0 0 29 2 *"), "2028-02-29T00:00:00+02:00");
    }

    #[test]
    fn a_question_mark_matches_any_day_of_month() {
        assert_eq!(stamp("0 0 ? * MON"), "2026-11-09T00:00:00+02:00");
    }

    #[test]
    fn two_restricted_day_fields_select_either() {
        // Monday wins over the 1st here...
        assert_eq!(stamp("0 0 1 * MON"), "2026-11-09T00:00:00+02:00");
        // ...and the 1st wins here.
        let after = PrimitiveDateTime::new(
            Date::from_calendar_date(2026, time::Month::October, 30).unwrap(),
            time::Time::from_hms(10, 3, 30).unwrap(),
        )
        .assume_offset(time::UtcOffset::from_hms(2, 0, 0).unwrap());
        let schedule = Schedule::parse("0 0 1 * MON").unwrap();
        assert_eq!(
            schedule
                .next_after(after)
                .unwrap()
                .format(&time::format_description::well_known::Rfc3339)
                .unwrap(),
            "2026-11-01T00:00:00+02:00"
        );
    }

    #[test]
    fn sunday_is_zero_or_seven() {
        assert_eq!(stamp("0 0 * * 0"), "2026-11-08T00:00:00+02:00");
        assert_eq!(stamp("0 0 * * 7"), "2026-11-08T00:00:00+02:00");
    }

    #[test]
    fn a_stepped_day_field_intersects_the_weekday() {
        // `*/2` is a star field in Vixie cron, so the weekday must also match:
        // the next odd Monday, not the next odd day.
        let after = PrimitiveDateTime::new(
            Date::from_calendar_date(2026, time::Month::November, 9).unwrap(),
            time::Time::from_hms(10, 0, 0).unwrap(),
        )
        .assume_offset(time::UtcOffset::from_hms(2, 0, 0).unwrap());
        let schedule = Schedule::parse("0 0 */2 * MON").unwrap();
        assert_eq!(
            schedule
                .next_after(after)
                .unwrap()
                .format(&time::format_description::well_known::Rfc3339)
                .unwrap(),
            "2026-11-23T00:00:00+02:00"
        );
    }

    #[test]
    fn stepped_ranges_use_the_step() {
        assert_eq!(stamp("0 9-17/4 * * *"), "2026-11-06T13:00:00+02:00");
        assert_eq!(stamp("0 0 * JAN-MAR/2 *"), "2027-01-01T00:00:00+02:00");
    }

    #[test]
    fn a_leap_day_survives_a_non_leap_century() {
        let after = PrimitiveDateTime::new(
            Date::from_calendar_date(2096, time::Month::March, 1).unwrap(),
            time::Time::from_hms(0, 0, 0).unwrap(),
        )
        .assume_utc();
        let schedule = Schedule::parse("0 0 29 2 *").unwrap();
        assert_eq!(
            schedule
                .next_after(after)
                .unwrap()
                .format(&time::format_description::well_known::Rfc3339)
                .unwrap(),
            "2104-02-29T00:00:00Z"
        );
    }

    #[test]
    fn an_impossible_day_has_no_occurrence() {
        let schedule = Schedule::parse("0 0 30 2 *").unwrap();
        assert!(schedule.next_after(after_2026_11_06()).is_none());
    }

    #[test]
    fn invalid_expressions_are_rejected() {
        for (text, expected) in [
            ("* * *", "expected 5 fields, got 3"),
            ("60 * * * *", "minute: 60 is out of range 0-59"),
            ("* * * * 8", "day-of-week: 8 is out of range 0-7"),
            ("*/0 * * * *", "minute: step must be at least 1"),
            ("5-1 * * * *", "minute: range 5-1 is reversed"),
            (
                "* ? * * *",
                "hour: ? is only valid for day-of-month and day-of-week",
            ),
            ("* * * FOO *", "month: unknown value \"FOO\""),
        ] {
            assert_eq!(Schedule::parse(text).unwrap_err(), expected, "{text}");
        }
    }

    #[test]
    fn alternatives_are_split_and_reported() {
        let (schedules, errors) = parse_alternatives("* * * * * | 0 0 * * *");
        assert_eq!(schedules.len(), 2);
        assert!(errors.is_empty());

        let (schedules, errors) = parse_alternatives("*/15 * * * * | nope");
        assert_eq!(schedules.len(), 1);
        assert_eq!(errors, vec!["nope: expected 5 fields, got 1".to_string()]);

        let (schedules, errors) = parse_alternatives("   ");
        assert!(schedules.is_empty());
        assert!(errors.is_empty());
    }
}
