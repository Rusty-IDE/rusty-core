//! When an entry of a log was written.

use std::sync::LazyLock;

use chrono::DateTime;
use regex::Regex;
use serde_json::Value;

use crate::tools::built_in::patterns::pattern;

/// How far into a line its time is looked for, in characters.
const START: usize = 120;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

static TIME: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        // 2026-12-31T14:05:09 and 2026/12/31 14:05:09
        r"(?P<year>\d{4})[-/](?P<month>\d\d)[-/](?P<day>\d\d)[T ](?P<time>\d\d:\d\d:\d\d)",
        // 31/Dec/2026:14:05:09
        r"|(?P<day2>\d\d)/(?P<month2>[A-Z][a-z]{2})/(?P<year2>\d{4}):(?P<time2>\d\d:\d\d:\d\d)",
        // Dec 31 14:05:09
        r"|\b(?P<month3>[A-Z][a-z]{2}) {1,2}(?P<day3>\d{1,2}) (?P<time3>\d\d:\d\d:\d\d)",
        r"|\b(?P<time4>\d\d:\d\d:\d\d)\b",
    ))
});

/// What the user of the tool can write.
static BOUND: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(?:\d{4}-\d\d(?:-\d\d)?(?: \d\d(?::\d\d(?::\d\d)?)?)?|\d\d:\d\d(?::\d\d)?)$")
});

/// The time in a line, as `2026-12-31 14:05:09`, or without the year or the date when the log does not say them.
pub(super) fn time_in(line: &str) -> Option<String> {
    let end = line
        .char_indices()
        .nth(START)
        .map_or(line.len(), |(end, _)| end);
    let found = TIME.captures(&line[..end])?;
    let part = |names: [&str; 3]| {
        let mut parts = names.iter().filter_map(|name| found.name(name));
        parts.next().map(|part| part.as_str())
    };
    let month = part(["month", "month2", "month3"]).map(|month| {
        let number = MONTHS.iter().position(|name| *name == month);
        number.map_or(month.to_owned(), |number| format!("{:02}", number + 1))
    });
    let time =
        part(["time", "time2", "time3"]).or(found.name("time4").map(|time| time.as_str()))?;
    let year = part(["year", "year2", "year2"]);
    let day = part(["day", "day2", "day3"]);
    Some(match (year, month, day) {
        (Some(year), Some(month), Some(day)) => format!("{year}-{month}-{day} {time}"),
        (None, Some(month), Some(day)) => format!("{month}-{day:0>2} {time}"),
        _ => time.into(),
    })
}

/// The time in a field of a JSON log: a text, or the seconds or milliseconds since 1970, which become a time in UTC.
pub(super) fn time_of(value: &Value) -> Option<String> {
    if let Some(text) = value.as_str() {
        return time_in(text);
    }
    let number = value.as_f64()?;
    let seconds = if number > 1e11 {
        number / 1000.0
    } else {
        number
    };
    let time = DateTime::from_timestamp(seconds as i64, 0)?;
    Some(time.format("%Y-%m-%d %H:%M:%S").to_string())
}

/// Between which times.
#[derive(Debug, Default)]
pub(super) struct Between {
    from: Option<String>,
    to: Option<String>,
}

impl Between {
    /// Both can be left out. They are written like `2026-12-31 14:05`, or `14:05` for every day.
    pub fn new(from: Option<String>, to: Option<String>) -> Result<Self, String> {
        let bound = |bound: Option<String>| {
            let bound = bound.map(|bound| bound.trim().replace('T', " "));
            match bound {
                Some(bound) if !BOUND.is_match(&bound) => Err(format!(
                    "{bound} is no time. Write it like 2026-12-31 14:05, or only 14:05, as the clock of the log goes."
                )),
                bound => Ok(bound),
            }
        };
        Ok(Self {
            from: bound(from)?,
            to: bound(to)?,
        })
    }

    /// Whether an entry of this time is wanted. One without a time is, unless there is a limit.
    pub fn holds(&self, time: Option<&str>) -> bool {
        let Some(time) = time else {
            return self.from.is_none() && self.to.is_none();
        };
        let after = |from: &String| {
            let (time, from) = alike(time, from);
            time >= from
        };
        let before = |to: &String| {
            let (time, to) = alike(time, to);
            // All of a minute belongs to it when no seconds were given.
            time.get(..to.len()).unwrap_or(time) <= to
        };
        self.from.as_ref().is_none_or(after) && self.to.as_ref().is_none_or(before)
    }
}

/// Both with the parts that both have.
fn alike<'a>(time: &'a str, bound: &'a str) -> (&'a str, &'a str) {
    let clock = |text: &'a str| text.split_once(' ').map_or(text, |(_, clock)| clock);
    let has_year = |text: &str| text.as_bytes().get(4) == Some(&b'-');
    if bound.as_bytes().get(2) == Some(&b':') || time.len() == 8 {
        (clock(time), clock(bound))
    } else if has_year(bound) && !has_year(time) {
        (time, bound.get(5..).unwrap_or_default())
    } else {
        (time, bound)
    }
}
