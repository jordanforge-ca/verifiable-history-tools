//! Times as the specifications write them.

use chrono::{DateTime, Days, Months, NaiveDate, TimeDelta, Utc};

pub type Time = DateTime<Utc>;

/// Parses a `versionTime`: UTC, whole seconds, `Z` or `+00:00`.
pub fn parse_version_time(text: &str) -> Option<Time> {
    let body = text
        .strip_suffix('Z')
        .or_else(|| text.strip_suffix("+00:00"))?;
    if body.len() != 19 || body.as_bytes()[10] != b'T' {
        return None;
    }
    chrono::NaiveDateTime::parse_from_str(body, "%Y-%m-%dT%H:%M:%S")
        .ok()
        .map(|t| t.and_utc())
}

/// Parses a date a reader asks about. A date with no time means the end of
/// that day in UTC.
pub fn parse_reader_date(text: &str) -> Option<Time> {
    if let Ok(time) = DateTime::parse_from_rfc3339(text) {
        return Some(time.with_timezone(&Utc));
    }
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .ok()?
        .and_hms_opt(23, 59, 59)
        .map(|t| t.and_utc())
}

pub fn format(time: Time) -> String {
    time.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// A `heartbeat` duration, as in RFC 3339 appendix A.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Duration {
    months: u32,
    days: u64,
    seconds: i64,
}

impl Duration {
    pub fn parse(text: &str) -> Option<Self> {
        let rest = text.strip_prefix('P')?;
        let (date, time) = match rest.split_once('T') {
            Some((date, time)) => (date, Some(time)),
            None => (rest, None),
        };
        let mut out = Duration {
            months: 0,
            days: 0,
            seconds: 0,
        };
        if let Some(weeks) = date.strip_suffix('W') {
            if time.is_some() {
                return None;
            }
            out.days = weeks.parse::<u32>().ok()? as u64 * 7;
        } else {
            for (unit, value) in components(date, "YMD")? {
                match unit {
                    'Y' => out.months = out.months.checked_add(value.checked_mul(12)?)?,
                    'M' => out.months = out.months.checked_add(value)?,
                    _ => out.days = u64::from(value),
                }
            }
            if let Some(time) = time {
                if time.is_empty() {
                    return None;
                }
                for (unit, value) in components(time, "HMS")? {
                    let scale = match unit {
                        'H' => 3600,
                        'M' => 60,
                        _ => 1,
                    };
                    out.seconds += i64::from(value) * scale;
                }
            } else if date.is_empty() {
                return None;
            }
        }
        (out.months > 0 || out.days > 0 || out.seconds > 0).then_some(out)
    }

    pub fn add_to(&self, time: Time) -> Option<Time> {
        time.checked_add_months(Months::new(self.months))?
            .checked_add_days(Days::new(self.days))?
            .checked_add_signed(TimeDelta::try_seconds(self.seconds)?)
    }
}

/// Splits `1Y2M3D` into units, which must be consecutive members of `order`.
fn components(text: &str, order: &str) -> Option<Vec<(char, u32)>> {
    let mut out = Vec::new();
    let mut digits = String::new();
    let mut next: Option<usize> = None;
    for c in text.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        let index = order.find(c)?;
        if next.is_some_and(|expected| expected != index) {
            return None;
        }
        next = Some(index + 1);
        out.push((c, digits.parse().ok()?));
        digits.clear();
    }
    digits.is_empty().then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_time_needs_utc_whole_seconds() {
        assert!(parse_version_time("2026-12-01T09:00:00Z").is_some());
        assert!(parse_version_time("2026-12-01T09:00:00+00:00").is_some());
        assert!(parse_version_time("2026-12-01T09:00:00.123Z").is_none());
        assert!(parse_version_time("2026-12-01T09:00:00+01:00").is_none());
        assert!(parse_version_time("2026-12-01T09:00:00").is_none());
    }

    #[test]
    fn heartbeat_durations() {
        let month = Duration::parse("P1M").unwrap();
        let from = parse_version_time("2027-01-31T09:00:00Z").unwrap();
        assert_eq!(format(month.add_to(from).unwrap()), "2027-02-28T09:00:00Z");
        for good in ["P30D", "PT12H", "P1Y", "P1W", "P1Y0M2D", "PT1H0M5S"] {
            assert!(Duration::parse(good).is_some(), "{good}");
        }
        for bad in [
            "P", "PT", "P0D", "P1Y2D", "PT1H5S", "PT0.5S", "1D", "P1WT1H",
        ] {
            assert!(Duration::parse(bad).is_none(), "{bad}");
        }
    }
}
