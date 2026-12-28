#[cfg(feature = "timezone")]
use chrono::{Offset, TimeZone};

use crate::aes::Aesthetic;
use crate::data::Value;

use super::Scale;

/// A break interval for a date/time axis.
#[derive(Clone, Copy, Debug)]
enum DateBreak {
    /// A fixed number of seconds (seconds/minutes/hours/days/weeks).
    Secs(f64),
    /// A number of whole calendar months (years = 12 × n).
    Months(u32),
}

/// Date/time scale — maps epoch seconds to [0, 1] and formats axis labels as dates.
#[derive(Clone, Debug)]
pub struct ScaleDateTime {
    aesthetic: Aesthetic,
    name: String,
    min: f64,
    max: f64,
    trained: bool,
    expand: (f64, f64),
    date_breaks: Option<DateBreak>,
    date_labels: Option<String>,
    /// IANA zone for labels and calendar breaks (`timezone` feature).
    #[cfg(feature = "timezone")]
    timezone: chrono_tz::Tz,
    /// About this many breaks (an automatic step), else about five.
    n_breaks: Option<usize>,
    /// Locale for month/weekday names and default date formats.
    locale: Option<crate::locale::Locale>,
}

/// Decomposed UTC date/time.
struct DateParts {
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
}

/// Days since 1970-01-01 for a civil (Y, M, D) date — Howard Hinnant's algorithm.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn secs_from_civil(y: i64, m: u32, d: u32) -> i64 {
    days_from_civil(y, m, d) * 86_400
}

/// Inverse of `days_from_civil`, plus the intra-day time.
fn civil_from_secs(secs: i64) -> DateParts {
    let (mut days, rem) = if secs >= 0 {
        (secs / 86_400, secs % 86_400)
    } else {
        let d = (secs - 86_400 + 1) / 86_400;
        (d, secs - d * 86_400)
    };
    let hour = (rem / 3600) as u32;
    let minute = ((rem % 3600) / 60) as u32;
    let second = (rem % 60) as u32;

    days += 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let doe = (days - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    DateParts {
        year,
        month,
        day,
        hour,
        minute,
        second,
    }
}

const MONTHS_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MONTHS_LONG: [&str; 12] = [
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
const DAYS_SHORT: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const DAYS_LONG: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// Format a timestamp with a strftime-style subset:
/// `%Y %y %m %-m %b %B %d %-d %e %a %A %H %M %S %z %Z %%`.
#[cfg(test)]
fn strftime(secs: f64, fmt: &str) -> String {
    strftime_locale(secs, fmt, None)
}

/// [`strftime`] with the month / weekday names of `locale` (English without).
pub(crate) fn strftime_locale(
    secs: f64,
    fmt: &str,
    locale: Option<&crate::locale::Locale>,
) -> String {
    format_civil_time(secs, fmt, locale, None)
}

fn format_civil_time(
    secs: f64,
    fmt: &str,
    locale: Option<&crate::locale::Locale>,
    // The `%z` offset and `%Z` abbreviation; `None` means UTC.
    zone: Option<&(String, String)>,
) -> String {
    let p = civil_from_secs(secs as i64);
    let mi = (p.month.clamp(1, 12) - 1) as usize;
    // 1970-01-01 was a Thursday (index 4, Sunday = 0).
    let wd = ((secs as i64).div_euclid(86_400) + 4).rem_euclid(7) as usize;
    let month_short = locale.map_or(MONTHS_SHORT[mi], |l| l.months_short[mi].as_str());
    let month_long = locale.map_or(MONTHS_LONG[mi], |l| l.months_long[mi].as_str());
    let day_short = locale.map_or(DAYS_SHORT[wd], |l| l.days_short[wd].as_str());
    let day_long = locale.map_or(DAYS_LONG[wd], |l| l.days_long[wd].as_str());
    let mut out = String::new();
    let mut chars = fmt.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('Y') => out.push_str(&format!("{:04}", p.year)),
            Some('y') => out.push_str(&format!("{:02}", p.year.rem_euclid(100))),
            Some('m') => out.push_str(&format!("{:02}", p.month)),
            Some('b') => out.push_str(month_short),
            Some('B') => out.push_str(month_long),
            Some('a') => out.push_str(day_short),
            Some('A') => out.push_str(day_long),
            Some('d') => out.push_str(&format!("{:02}", p.day)),
            Some('e') => out.push_str(&format!("{:2}", p.day)),
            Some('H') => out.push_str(&format!("{:02}", p.hour)),
            Some('M') => out.push_str(&format!("{:02}", p.minute)),
            Some('S') => out.push_str(&format!("{:02}", p.second)),
            Some('z') => out.push_str(zone.map_or("+0000", |z| z.0.as_str())),
            Some('Z') => out.push_str(zone.map_or("UTC", |z| z.1.as_str())),
            Some('%') => out.push('%'),
            // glibc's "no padding" flag: %-d, %-m.
            Some('-') if matches!(chars.peek(), Some('d' | 'm')) => match chars.next() {
                Some('d') => out.push_str(&p.day.to_string()),
                _ => out.push_str(&p.month.to_string()),
            },
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    out
}

/// Parse an R-style break spec like "1 month", "3 months", "2 weeks", "1 year".
fn parse_date_break(spec: &str) -> Option<DateBreak> {
    let spec = spec.trim().to_lowercase();
    let mut parts = spec.split_whitespace();
    let first = parts.next()?;
    let (n, unit) = match first.parse::<f64>() {
        Ok(n) => (n, parts.next()?.to_string()),
        Err(_) => (1.0, first.to_string()),
    };
    let unit = unit.trim_end_matches('s');
    let secs = |s: f64| Some(DateBreak::Secs(n * s));
    match unit {
        "sec" | "second" => secs(1.0),
        "min" | "minute" => secs(60.0),
        "hour" => secs(3600.0),
        "day" => secs(86_400.0),
        "week" => secs(604_800.0),
        "month" => Some(DateBreak::Months(n.max(1.0) as u32)),
        "year" => Some(DateBreak::Months((n.max(1.0) as u32) * 12)),
        _ => None,
    }
}

impl ScaleDateTime {
    pub fn new() -> Self {
        ScaleDateTime {
            aesthetic: Aesthetic::X,
            name: String::new(),
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            trained: false,
            expand: (0.05, 0.0),
            date_breaks: None,
            date_labels: None,
            #[cfg(feature = "timezone")]
            timezone: chrono_tz::UTC,
            n_breaks: None,
            locale: None,
        }
    }

    pub fn for_aesthetic(mut self, aes: Aesthetic) -> Self {
        self.aesthetic = aes;
        self
    }

    pub fn with_name(mut self, name: &str) -> Self {
        self.name = name.to_string();
        self
    }

    /// Calendar-aware break interval, R-style: `"1 month"`, `"3 months"`,
    /// `"2 weeks"`, `"1 year"`, `"6 hours"`, … Unrecognised specs are ignored.
    pub fn with_date_breaks(mut self, spec: &str) -> Self {
        self.date_breaks = parse_date_break(spec);
        self
    }

    /// About `n` breaks (`n.breaks`): the automatic step is chosen for that
    /// many instead of about five. An explicit `date_breaks` wins.
    pub fn with_n_breaks(mut self, n: usize) -> Self {
        self.n_breaks = Some(n.max(1));
        self
    }

    /// strftime-style label format, e.g. `"%b %Y"` or `"%Y-%m-%d"`.
    /// Supported: `%Y %y %m %-m %b %B %d %-d %e %a %A %H %M %S %z %Z %%`; month and
    /// weekday names follow the scale's locale (English without one).
    pub fn with_date_labels(mut self, fmt: &str) -> Self {
        self.date_labels = Some(fmt.to_string());
        self
    }

    /// Localise month / weekday names and the default date labels: with
    /// de-DE, monthly breaks read `Okt. 2026` (instead of `2026-10`) and daily
    /// breaks `15. Okt. 2026` (instead of `2026-10-15`). Overrides the plot
    /// locale ([`GGPlot::locale`](crate::GGPlot::locale)).
    pub fn with_locale(mut self, locale: crate::locale::Locale) -> Self {
        self.locale = Some(locale);
        self
    }

    /// Select an IANA time zone (e.g. `"America/New_York"`) for axis labels
    /// and calendar breaks, as ggplot2's `scale_x_datetime(timezone = )`.
    /// Needs the `timezone` feature.
    #[cfg(feature = "timezone")]
    pub fn with_timezone(mut self, name: &str) -> Result<Self, chrono_tz::ParseError> {
        self.timezone = name.parse()?;
        Ok(self)
    }

    #[cfg(feature = "timezone")]
    fn instant(&self, secs: f64) -> Option<chrono::DateTime<chrono_tz::Tz>> {
        self.timezone.timestamp_opt(secs.floor() as i64, 0).single()
    }

    /// The `%z` / `%Z` strings at `secs` (`None` = UTC).
    #[cfg(feature = "timezone")]
    fn zone(&self, secs: f64) -> Option<(String, String)> {
        self.instant(secs)
            .map(|t| (t.format("%z").to_string(), t.format("%Z").to_string()))
    }
    #[cfg(not(feature = "timezone"))]
    fn zone(&self, _secs: f64) -> Option<(String, String)> {
        None
    }

    #[cfg(feature = "timezone")]
    fn is_utc(&self) -> bool {
        self.timezone == chrono_tz::UTC
    }
    #[cfg(not(feature = "timezone"))]
    fn is_utc(&self) -> bool {
        true
    }

    #[cfg(feature = "timezone")]
    fn local_seconds(&self, secs: f64) -> f64 {
        let offset = self
            .instant(secs)
            .map_or(0, |t| t.offset().fix().local_minus_utc());
        secs + f64::from(offset)
    }
    #[cfg(not(feature = "timezone"))]
    fn local_seconds(&self, secs: f64) -> f64 {
        secs
    }

    // Convert a local calendar boundary to an instant. Some zones skip midnight.
    #[cfg(feature = "timezone")]
    fn calendar_instant(&self, wall: i64) -> f64 {
        let Some(start) = chrono::DateTime::from_timestamp(wall, 0) else {
            return wall as f64;
        };
        let local = start.naive_utc();
        self.timezone
            .from_local_datetime(&local)
            .earliest()
            .or_else(|| chrono_tz::GapInfo::new(&local, &self.timezone)?.end)
            .map_or(wall as f64, |t| t.timestamp() as f64)
    }
    #[cfg(not(feature = "timezone"))]
    fn calendar_instant(&self, wall: i64) -> f64 {
        wall as f64
    }

    fn label(&self, secs: f64, step: f64) -> String {
        let zone = self.zone(secs);
        let secs = self.local_seconds(secs);
        match (&self.date_labels, &self.locale) {
            (Some(fmt), loc) => format_civil_time(secs, fmt, loc.as_ref(), zone.as_ref()),
            (None, Some(loc)) => loc.format_datetime(secs as i64),
            (None, None) => Self::format_datetime(secs, step),
        }
    }

    /// Default label of an auto month-step break (`2026-10`, or the locale's
    /// [`month_format`](crate::locale::Locale::month_format)).
    fn month_label(&self, y: i64, m: u32, secs: f64) -> String {
        if self.date_labels.is_some() {
            return self.label(secs, 0.);
        }
        match &self.locale {
            Some(loc) => strftime_locale(self.local_seconds(secs), &loc.month_format, Some(loc)),
            None => format!("{y:04}-{m:02}"),
        }
    }

    /// Label of an auto year-step break: `with_date_labels` when set, else `2026`.
    fn year_label(&self, y: i64, secs: f64) -> String {
        match &self.date_labels {
            Some(_) => self.label(secs, 0.),
            None => format!("{y}"),
        }
    }

    fn expanded_range(&self) -> (f64, f64) {
        let range = self.max - self.min;
        let mult = self.expand.0;
        let add = self.expand.1;
        (self.min - range * mult - add, self.max + range * mult + add)
    }

    /// Choose a "nice" step size in seconds for date/time breaks.
    fn nice_datetime_step(range_secs: f64, n: usize) -> f64 {
        const MINUTE: f64 = 60.0;
        const HOUR: f64 = 3600.0;
        const DAY: f64 = 86400.0;
        const WEEK: f64 = 7.0 * DAY;
        const MONTH: f64 = 30.0 * DAY;
        const YEAR: f64 = 365.25 * DAY;

        let candidates = [
            1.0,
            5.0,
            10.0,
            30.0,
            MINUTE,
            5.0 * MINUTE,
            10.0 * MINUTE,
            30.0 * MINUTE,
            HOUR,
            3.0 * HOUR,
            6.0 * HOUR,
            12.0 * HOUR,
            DAY,
            2.0 * DAY,
            WEEK,
            2.0 * WEEK,
            MONTH,
            3.0 * MONTH,
            6.0 * MONTH,
            YEAR,
            2.0 * YEAR,
            5.0 * YEAR,
            10.0 * YEAR,
            20.0 * YEAR,
            50.0 * YEAR,
            100.0 * YEAR,
        ];

        let target = range_secs / n.max(1) as f64;
        for &c in &candidates {
            if c >= target {
                return c;
            }
        }
        // For very large ranges, use multiples of 100 years
        let n = (target / (100.0 * YEAR)).ceil();
        n * 100.0 * YEAR
    }

    /// Format a timestamp (epoch seconds) as a human-readable label,
    /// adapting precision to the break step size.
    fn format_datetime(secs: f64, _step: f64) -> String {
        let epoch_secs = secs as i64;
        crate::data::format_epoch_secs(epoch_secs)
    }
}

impl Default for ScaleDateTime {
    fn default() -> Self {
        Self::new()
    }
}

impl Scale for ScaleDateTime {
    fn set_default_locale(&mut self, locale: &crate::locale::Locale) {
        if self.locale.is_none() {
            self.locale = Some(locale.clone());
        }
    }

    fn locale(&self) -> Option<&crate::locale::Locale> {
        self.locale.as_ref()
    }

    fn format_value(&self, value: &Value) -> Option<String> {
        let f = value.as_f64()?;
        if !f.is_finite() {
            return None;
        }
        // Review PR#141 finding 5: honour `with_date_labels` (and locale)
        // the same way the axis break labels already do, via the shared
        // `label` helper — not just the bare ISO/locale-date fallback.
        // `label`'s `step` parameter only affects the no-format/no-locale
        // branch's precision choice, which is irrelevant for a single
        // point value, so 0.0 is fine.
        Some(self.label(f, 0.0))
    }

    fn aesthetic(&self) -> Aesthetic {
        self.aesthetic.clone()
    }

    fn train(&mut self, values: &[Value]) {
        for v in values {
            if let Some(f) = v.as_f64() {
                if f.is_finite() {
                    if f < self.min {
                        self.min = f;
                    }
                    if f > self.max {
                        self.max = f;
                    }
                }
            }
        }
        self.trained = true;
    }

    fn map(&self, value: &Value) -> f64 {
        let f = match value.as_f64() {
            Some(f) => f,
            None => return 0.0,
        };
        // ±Inf means "panel edge" (ggplot2): -Inf → lower edge, +Inf → upper.
        if f == f64::INFINITY {
            return 1.0;
        }
        if f == f64::NEG_INFINITY {
            return 0.0;
        }
        // An untrained scale (empty data) has no domain — centre everything
        // rather than producing NaN.
        if !self.trained || !self.min.is_finite() || !self.max.is_finite() {
            return 0.5;
        }
        let (emin, emax) = self.expanded_range();
        let range = emax - emin;
        if range.abs() < f64::EPSILON {
            0.5
        } else {
            (f - emin) / range
        }
    }

    fn domain(&self) -> Option<(f64, f64)> {
        if self.trained && self.min.is_finite() && self.max.is_finite() {
            Some((self.min, self.max))
        } else {
            None
        }
    }

    fn expanded_domain(&self) -> Option<(f64, f64)> {
        if !self.trained || !self.min.is_finite() || !self.max.is_finite() {
            return None;
        }
        let (a, b) = self.expanded_range();
        if !(a.is_finite() && b.is_finite()) {
            return None;
        }
        if (b - a).abs() < f64::EPSILON {
            // A degenerate domain maps everything to the panel centre.
            return Some((a - 0.5, b + 0.5));
        }
        Some((a, b))
    }

    fn breaks(&self) -> Vec<(f64, String)> {
        if !self.trained || self.min > self.max {
            return vec![];
        }

        let range = self.max - self.min;
        if super::util::is_degenerate_range(self.min, self.max) {
            return vec![(0.5, self.label(self.min, 1.0))];
        }

        let (emin, emax) = self.expanded_range();
        // Beyond ~±31,700 years the civil-calendar arithmetic below would
        // overflow i64; such values are corrupt data, so draw no breaks.
        const MAX_ABS_SECS: f64 = 1e12;
        if !(emin.abs() <= MAX_ABS_SECS && emax.abs() <= MAX_ABS_SECS) {
            return vec![];
        }

        // Calendar-month breaks snap to the first of the month, on months that
        // are multiples of `n` counted from January (so "1 year" / "12 months"
        // lands on 1 January and "3 months" on quarters), as R's
        // scales::breaks_width does.
        if let Some(DateBreak::Months(n)) = self.date_breaks {
            let n = n.max(1) as i64;
            let start = civil_from_secs(self.local_seconds(emin).ceil() as i64);
            // Months since year 0, aligned down to a multiple of n.
            let mut tm = (start.year * 12 + (start.month as i64 - 1)).div_euclid(n) * n;
            let first = |tm: i64| {
                self.calendar_instant(secs_from_civil(
                    tm.div_euclid(12),
                    tm.rem_euclid(12) as u32 + 1,
                    1,
                ))
            };
            while first(tm) < emin {
                tm += n;
            }
            let mut breaks = Vec::new();
            let mut guard = 0;
            loop {
                let secs = first(tm);
                if secs > emax + 1.0 || guard > 10_000 {
                    break;
                }
                breaks.push((self.map(&Value::Float(secs)), self.label(secs, 0.0)));
                tm += n;
                guard += 1;
            }
            return breaks;
        }

        let explicit_secs = matches!(self.date_breaks, Some(DateBreak::Secs(s)) if s > 0.0);
        let step = match self.date_breaks {
            Some(DateBreak::Secs(s)) if s > 0.0 => s,
            _ => Self::nice_datetime_step(range, self.n_breaks.unwrap_or(5)),
        };

        // For month-or-larger auto steps, snap breaks to calendar boundaries with
        // clean year / year-month labels (ggplot2-style) instead of fixed-second
        // timestamps that drift off midnight (e.g. "2012-01-01 12:00:00").
        const DAY: f64 = 86_400.0;
        const MONTH: f64 = 30.0 * DAY;
        const YEAR: f64 = 365.25 * DAY;
        if !explicit_secs && step >= 0.9 * YEAR {
            let n = ((step / YEAR).round() as i64).max(1);
            let mut y = civil_from_secs(self.local_seconds(emin).ceil() as i64)
                .year
                .div_euclid(n)
                * n;
            while self.calendar_instant(secs_from_civil(y, 1, 1)) < emin {
                y += n;
            }
            let mut breaks = Vec::new();
            while self.calendar_instant(secs_from_civil(y, 1, 1)) <= emax + 1.0 {
                let secs = self.calendar_instant(secs_from_civil(y, 1, 1));
                breaks.push((self.map(&Value::Float(secs)), self.year_label(y, secs)));
                y += n;
            }
            return breaks;
        }
        if !explicit_secs && step >= 0.9 * MONTH {
            let n = ((step / MONTH).round() as i64).max(1);
            let start = civil_from_secs(self.local_seconds(emin).ceil() as i64);
            let mut tm = start.year * 12 + (start.month as i64 - 1); // months since year 0
            while self.calendar_instant(secs_from_civil(
                tm.div_euclid(12),
                tm.rem_euclid(12) as u32 + 1,
                1,
            )) < emin
            {
                tm += 1;
            }
            let mut breaks = Vec::new();
            let mut guard = 0;
            loop {
                let (y, m) = (tm.div_euclid(12), tm.rem_euclid(12) as u32 + 1);
                let secs = self.calendar_instant(secs_from_civil(y, m, 1));
                if secs > emax + 1.0 || guard > 10_000 {
                    break;
                }
                breaks.push((self.map(&Value::Float(secs)), self.month_label(y, m, secs)));
                tm += n;
                guard += 1;
            }
            return breaks;
        }

        if !self.is_utc() && step >= DAY {
            let start = (self.local_seconds(emin) / step).ceil() * step;
            return super::util::stepped_breaks(start, self.local_seconds(emax), step)
                .into_iter()
                .map(|v| self.calendar_instant(v as i64))
                .filter(|v| *v >= emin && *v <= emax)
                .map(|v| (self.map(&Value::Float(v)), self.label(v, step)))
                .collect();
        }
        let offset = self.local_seconds(emin) - emin;
        let start = ((emin + offset) / step).ceil() * step - offset;
        super::util::stepped_breaks(start, emax, step)
            .into_iter()
            .map(|v| (self.map(&Value::Float(v)), self.label(v, step)))
            .collect()
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn set_name(&mut self, name: &str) {
        self.name = name.to_string();
    }

    fn set_limits(&mut self, min: f64, max: f64) {
        self.min = min;
        self.max = max;
        self.trained = true;
    }

    fn clone_box(&self) -> Box<dyn Scale> {
        Box::new(self.clone())
    }

    fn reset_training(&mut self) {
        self.min = f64::INFINITY;
        self.max = f64::NEG_INFINITY;
        self.trained = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_value_is_plain_iso_without_a_locale_and_locale_formatted_with_one() {
        let s = ScaleDateTime::new();
        // 2026-10-12T00:00:00Z.
        assert_eq!(
            s.format_value(&Value::Float(1_791_763_200.0)),
            Some("2026-10-12".to_string())
        );
        assert_eq!(s.format_value(&Value::Float(f64::NAN)), None);

        let mut with_locale = ScaleDateTime::new();
        with_locale.set_default_locale(&crate::locale::Locale::de_de());
        let formatted = with_locale
            .format_value(&Value::Float(1_791_763_200.0))
            .unwrap();
        assert_ne!(formatted, "2026-10-12");
    }

    #[test]
    fn format_value_honours_with_date_labels() {
        // Review PR#141 finding 5: format_value ignored with_date_labels
        // entirely, always falling back to ISO/locale — the axis break
        // labels (via the private `label` helper) already honoured it.
        let s = ScaleDateTime::new().with_date_labels("%d.%m.%Y");
        assert_eq!(
            s.format_value(&Value::Float(1_791_763_200.0)), // 2026-10-12
            Some("12.10.2026".to_string())
        );
    }

    #[test]
    fn auto_month_and_year_breaks_honour_with_date_labels() {
        // #352: the calendar-aware month/year branches labelled breaks
        // themselves and ignored `with_date_labels`.
        let monthly = |fmt: Option<&str>| {
            let mut s = ScaleDateTime::new();
            if let Some(f) = fmt {
                s = s.with_date_labels(f);
            }
            // 18 monthly dates, 2025-01 … 2026-06.
            let vals: Vec<Value> = (0..18)
                .map(
                    |i| Value::Float(secs_from_civil(2025 + i / 12, (i % 12) as u32 + 1, 1) as f64),
                )
                .collect();
            s.train(&vals);
            s.breaks().into_iter().map(|(_, l)| l).collect::<Vec<_>>()
        };
        assert_eq!(monthly(None), vec!["2025-01", "2025-07", "2026-01"]);
        assert_eq!(
            monthly(Some("%b %Y")),
            vec!["Jan 2025", "Jul 2025", "Jan 2026"]
        );
        assert_eq!(monthly(Some("%b")), vec!["Jan", "Jul", "Jan"]);

        let yearly = |fmt: Option<&str>| {
            let mut s = ScaleDateTime::new();
            if let Some(f) = fmt {
                s = s.with_date_labels(f);
            }
            let vals: Vec<Value> = (2010..2021)
                .map(|y| Value::Float(secs_from_civil(y, 1, 1) as f64))
                .collect();
            s.train(&vals);
            s.breaks().into_iter().map(|(_, l)| l).collect::<Vec<_>>()
        };
        let plain = yearly(None);
        assert!(
            !plain.is_empty() && plain.iter().all(|l| l.len() == 4),
            "{plain:?}"
        );
        assert_eq!(yearly(Some("%Y")), plain);
        assert_eq!(
            yearly(Some("%b %Y")),
            plain.iter().map(|y| format!("Jan {y}")).collect::<Vec<_>>()
        );
    }

    #[test]
    fn civil_roundtrip() {
        // 2021-03-15 12:30:45 UTC = 1615811445
        let p = civil_from_secs(1_615_811_445);
        assert_eq!((p.year, p.month, p.day), (2021, 3, 15));
        assert_eq!((p.hour, p.minute, p.second), (12, 30, 45));
        assert_eq!(secs_from_civil(2021, 3, 15), 1_615_766_400); // midnight
    }

    #[test]
    fn multiyear_default_breaks_are_clean_years() {
        // A multi-year range with no explicit date_breaks should snap to calendar
        // year boundaries and label with plain years (not drifting timestamps).
        let mut s = ScaleDateTime::new();
        s.train(&[
            Value::DateTime(secs_from_civil(2011, 2, 1)),
            Value::DateTime(secs_from_civil(2016, 4, 1)),
        ]);
        let labels: Vec<String> = s.breaks().into_iter().map(|(_, l)| l).collect();
        assert!(!labels.is_empty());
        for l in &labels {
            assert!(
                l.len() == 4 && l.chars().all(|c| c.is_ascii_digit()),
                "expected a bare year label, got {l:?}"
            );
        }
        assert!(labels.contains(&"2014".to_string()));
    }

    #[test]
    fn strftime_subset() {
        let s = 1_615_766_400.0; // 2021-03-15 00:00
        assert_eq!(strftime(s, "%Y-%m-%d"), "2021-03-15");
        assert_eq!(strftime(s, "%b %Y"), "Mar 2021");
        assert_eq!(strftime(s, "%B"), "March");
        assert_eq!(strftime(s, "100%%"), "100%");
    }

    #[test]
    fn strftime_weekdays_and_unpadded() {
        let s = 1_615_766_400.0; // 2021-03-15 00:00, a Monday
        assert_eq!(strftime(s, "%a %A"), "Mon Monday");
        assert_eq!(strftime(s - 86_400.0 * 10.0, "%-d.%-m. %d"), "5.3. 05");
        assert_eq!(strftime(s, "%-x"), "%-x");
        assert_eq!(strftime(-86_400.0, "%a"), "Wed"); // 1969-12-31
    }

    #[test]
    fn locale_month_and_day_labels() {
        let de = crate::locale::Locale::de_de();
        // Auto monthly breaks: "Okt. 2026" instead of "2026-10".
        let mut s = ScaleDateTime::new().with_locale(de.clone());
        s.set_limits(
            secs_from_civil(2026, 7, 1) as f64,
            secs_from_civil(2027, 2, 1) as f64,
        );
        let labels: Vec<String> = s.breaks().into_iter().map(|(_, l)| l).collect();
        assert!(labels.contains(&"Okt. 2026".to_string()), "{labels:?}");
        assert!(labels.contains(&"Jan. 2027".to_string()), "{labels:?}");
        // Same scale without locale: unchanged ISO labels.
        let mut plain = ScaleDateTime::new();
        plain.set_limits(
            secs_from_civil(2026, 7, 1) as f64,
            secs_from_civil(2027, 2, 1) as f64,
        );
        let labels: Vec<String> = plain.breaks().into_iter().map(|(_, l)| l).collect();
        assert!(labels.contains(&"2026-10".to_string()), "{labels:?}");
        // Explicit format: localized names.
        let mut f = ScaleDateTime::new()
            .with_date_labels("%B")
            .with_date_breaks("1 month");
        f.set_default_locale(&de);
        f.set_limits(
            secs_from_civil(2026, 2, 20) as f64,
            secs_from_civil(2026, 4, 2) as f64,
        );
        let labels: Vec<String> = f.breaks().into_iter().map(|(_, l)| l).collect();
        assert_eq!(labels, ["März", "April"]);
        // Day-level default labels.
        let mut d = ScaleDateTime::new().with_locale(de);
        d.set_limits(
            secs_from_civil(2026, 10, 12) as f64,
            secs_from_civil(2026, 10, 16) as f64,
        );
        let labels: Vec<String> = d.breaks().into_iter().map(|(_, l)| l).collect();
        assert!(labels.contains(&"15. Okt. 2026".to_string()), "{labels:?}");
        // A scale's own locale beats the plot default.
        let mut own = ScaleDateTime::new().with_locale(crate::locale::Locale::fr_fr());
        own.set_default_locale(&crate::locale::Locale::de_de());
        assert_eq!(own.locale().unwrap().tag, "fr-FR");
    }

    #[test]
    fn parse_specs() {
        assert!(matches!(
            parse_date_break("1 month"),
            Some(DateBreak::Months(1))
        ));
        assert!(matches!(
            parse_date_break("3 months"),
            Some(DateBreak::Months(3))
        ));
        assert!(matches!(
            parse_date_break("1 year"),
            Some(DateBreak::Months(12))
        ));
        assert!(
            matches!(parse_date_break("2 weeks"), Some(DateBreak::Secs(s)) if s == 1_209_600.0)
        );
        assert!(matches!(
            parse_date_break("month"),
            Some(DateBreak::Months(1))
        ));
        assert!(parse_date_break("fortnight").is_none());
    }

    #[test]
    fn monthly_breaks_land_on_first_of_month() {
        let mut s = ScaleDateTime::new()
            .with_date_breaks("1 month")
            .with_date_labels("%Y-%m-%d");
        // Jan 10 2021 .. Apr 20 2021
        s.set_limits(
            secs_from_civil(2021, 1, 10) as f64,
            secs_from_civil(2021, 4, 20) as f64,
        );
        let labels: Vec<String> = s.breaks().into_iter().map(|(_, l)| l).collect();
        assert!(labels.iter().all(|l| l.ends_with("-01")), "{labels:?}");
        assert!(labels.contains(&"2021-02-01".to_string()));
    }

    #[test]
    fn multi_month_breaks_align_to_january() {
        // #660: "1 year" / "12 months" landed on 1 December, one month early.
        for spec in ["1 year", "12 months"] {
            let mut s = ScaleDateTime::new()
                .with_date_breaks(spec)
                .with_date_labels("%Y-%m-%d");
            s.set_limits(
                secs_from_civil(2020, 3, 15) as f64,
                secs_from_civil(2024, 6, 1) as f64,
            );
            let labels: Vec<String> = s.breaks().into_iter().map(|(_, l)| l).collect();
            assert!(
                labels.iter().all(|l| l.ends_with("-01-01")),
                "{spec}: {labels:?}"
            );
            assert!(
                labels.contains(&"2022-01-01".to_string()),
                "{spec}: {labels:?}"
            );
        }
        // Quarterly breaks fall on Jan/Apr/Jul/Oct.
        let mut q = ScaleDateTime::new()
            .with_date_breaks("3 months")
            .with_date_labels("%m");
        q.set_limits(
            secs_from_civil(2021, 2, 10) as f64,
            secs_from_civil(2021, 12, 20) as f64,
        );
        let labels: Vec<String> = q.breaks().into_iter().map(|(_, l)| l).collect();
        assert!(
            labels
                .iter()
                .all(|l| ["01", "04", "07", "10"].contains(&l.as_str())),
            "{labels:?}"
        );
        assert!(labels.contains(&"04".to_string()), "{labels:?}");
    }
}
