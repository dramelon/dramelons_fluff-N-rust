//! Calendar dates for the about-me event calendar.
//!
//! Dates are plain days (no time of day) in the owner's time zone, which is
//! fixed at UTC+7 (Asia/Bangkok, no daylight saving), the same zone the
//! about-me page clock uses. Date keys are `YYYY-MM-DD`, as stored in
//! `about_me.json` `calendarEvents`.

use std::{
    fmt,
    time::{SystemTime, UNIX_EPOCH},
};

/// The owner's offset from UTC, in seconds.
const OWNER_UTC_OFFSET_SECS: i64 = 7 * 60 * 60;
const SECS_PER_DAY: i64 = 24 * 60 * 60;
/// Days in the editor's calendar: four weeks, Sunday to Saturday.
pub const WINDOW_DAYS: i64 = 28;

const WEEKDAY_NAMES: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A day in the proleptic Gregorian calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    year: i64,
    month: u32,
    day: u32,
}

impl Date {
    /// Today in the owner's time zone.
    pub fn today() -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| {
                i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
            });
        Self::from_days(
            now.saturating_add(OWNER_UTC_OFFSET_SECS)
                .div_euclid(SECS_PER_DAY),
        )
    }

    /// Parses a `YYYY-MM-DD` key, accepting only real dates in years
    /// 1000 to 9999.
    pub fn parse(key: &str) -> Option<Self> {
        let bytes = key.as_bytes();
        let well_formed = bytes.len() == 10
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && bytes
                .iter()
                .enumerate()
                .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());
        if !well_formed {
            return None;
        }
        let year: i64 = key[0..4].parse().ok()?;
        let month: u32 = key[5..7].parse().ok()?;
        let day: u32 = key[8..10].parse().ok()?;
        let valid = year >= 1000
            && (1..=12).contains(&month)
            && (1..=days_in_month(year, month)).contains(&day);
        valid.then_some(Self { year, month, day })
    }

    pub fn day(self) -> u32 {
        self.day
    }

    pub fn month(self) -> u32 {
        self.month
    }

    /// 0 = Sunday ... 6 = Saturday.
    pub fn weekday(self) -> u32 {
        // 1970-01-01 was a Thursday.
        let weekday = (self.to_days() + 4).rem_euclid(7);
        u32::try_from(weekday).unwrap_or(0)
    }

    /// For example `Monday, December 7, 2026`.
    pub fn label(self) -> String {
        format!(
            "{}, {} {}, {}",
            WEEKDAY_NAMES[self.weekday() as usize],
            MONTH_NAMES[self.month as usize - 1],
            self.day,
            self.year
        )
    }

    /// The date `days` days later (or earlier, when negative).
    pub fn add_days(self, days: i64) -> Self {
        Self::from_days(self.to_days() + days)
    }

    /// The editor's four-week window: from the Sunday of last week through
    /// the Saturday two weeks from now.
    pub fn window(self) -> Vec<Self> {
        let start = self.add_days(-i64::from(self.weekday()) - 7);
        (0..WINDOW_DAYS)
            .map(|offset| start.add_days(offset))
            .collect()
    }

    /// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
    fn to_days(self) -> i64 {
        let year = if self.month <= 2 {
            self.year - 1
        } else {
            self.year
        };
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let month = i64::from(self.month);
        let shifted_month = if month > 2 { month - 3 } else { month + 9 };
        let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(self.day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    /// Inverse of `to_days` (Howard Hinnant's `civil_from_days`).
    fn from_days(days: i64) -> Self {
        let days = days + 719_468;
        let era = days.div_euclid(146_097);
        let day_of_era = days.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted_month = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
        let month = if shifted_month < 10 {
            shifted_month + 3
        } else {
            shifted_month - 9
        };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        Self {
            year,
            month: u32::try_from(month).unwrap_or(1),
            day: u32::try_from(day).unwrap_or(1),
        }
    }
}

/// Formats as the `YYYY-MM-DD` key.
impl fmt::Display for Date {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:04}-{:02}-{:02}",
            self.year, self.month, self.day
        )
    }
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(key: &str) -> Date {
        Date::parse(key).unwrap()
    }

    #[test]
    fn parses_only_real_dates() {
        assert_eq!(date("2026-12-07").to_string(), "2026-12-07");
        assert!(Date::parse("2024-02-29").is_some());
        assert!(Date::parse("2026-02-29").is_none());
        assert!(Date::parse("1900-02-29").is_none());
        assert!(Date::parse("2000-02-29").is_some());
        assert!(Date::parse("2026-13-01").is_none());
        assert!(Date::parse("2026-04-31").is_none());
        assert!(Date::parse("2026-1-01").is_none());
        assert!(Date::parse("+026-01-01").is_none());
        assert!(Date::parse("2026-01-01 ").is_none());
        assert!(Date::parse("0999-01-01").is_none());
    }

    #[test]
    fn converts_days_both_ways() {
        assert_eq!(date("1970-01-01").to_days(), 0);
        assert_eq!(Date::from_days(0), date("1970-01-01"));
        assert_eq!(date("2000-03-01").to_days(), 11_017);
        for key in ["1969-12-31", "2000-02-29", "2026-12-31", "2100-03-01"] {
            assert_eq!(Date::from_days(date(key).to_days()), date(key));
        }
        assert_eq!(date("2026-12-31").add_days(1), date("2027-01-01"));
        assert_eq!(date("2024-03-01").add_days(-1), date("2024-02-29"));
    }

    #[test]
    fn names_weekdays_and_labels() {
        assert_eq!(date("1970-01-01").weekday(), 4);
        assert_eq!(date("2026-12-06").weekday(), 0);
        assert_eq!(date("2026-12-07").label(), "Monday, December 7, 2026");
    }

    #[test]
    fn window_starts_on_the_sunday_of_last_week() {
        let days = date("2026-12-07").window();
        assert_eq!(days.len(), 28);
        assert_eq!(days[0], date("2026-11-29"));
        assert_eq!(days[0].weekday(), 0);
        assert_eq!(days[27], date("2026-12-26"));

        let sunday = date("2026-12-06").window();
        assert_eq!(sunday[0], date("2026-11-29"));
    }
}
