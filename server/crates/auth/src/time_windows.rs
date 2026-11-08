//! When a profile may be used (SRV-037): its time windows, read on the server's clock in the server's
//! time zone.
//!
//! **Which time zone.** `server.time_zone`, an IANA name such as `Europe/London`, and the computer's
//! own zone when that's left empty. The server sits in the home, so its zone is the household's, and
//! a parent's "bedtime at 8 pm" means 8 pm there, in summer and in winter. A device's own clock or zone
//! is never asked: a child can change those. Every profile on one server shares the zone.
//!
//! **What a window is.** Some days of the week, and a start and end on the wall clock of each of those
//! days, from `00:00` up to `24:00`. A window can't cross midnight: one from 7 pm to 1 am is two
//! windows, the second on the next day. A profile with windows may be used only inside one of them. A
//! profile with an empty list may never be used, and one with no list has no time limit.
//!
//! The windows are stored on the profile as JSON in this module's own form, and a stored form that
//! can't be read blocks the profile (fail closed).

use std::sync::{Arc, RwLock};

use jiff::Timestamp;
use jiff::civil::Weekday;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

use crate::AuthError;
use crate::service::invalid;

/// The most windows one profile may have.
pub const MAX_WINDOWS: usize = 28;
const MINUTES_PER_DAY: u16 = 24 * 60;

/// The days, Monday first, as the API names them.
pub const DAY_NAMES: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// One window: on these days, from `from` up to but not including `until`, in minutes after midnight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeWindow {
    /// Monday is 0 and Sunday 6. Each day once, in order.
    pub days: Vec<u8>,
    /// Minutes after midnight, 0 to 1439.
    pub from: u16,
    /// Minutes after midnight, after `from`, up to 1440 (midnight at the day's end).
    pub until: u16,
}

impl TimeWindow {
    /// Reads a window as the API sends it: day names, and `HH:MM` times.
    pub fn parse(days: &[String], from: &str, until: &str) -> Result<TimeWindow, AuthError> {
        let mut numbers = Vec::new();
        for day in days {
            let Some(n) = DAY_NAMES.iter().position(|d| d == day) else {
                return Err(invalid(
                    "time_windows",
                    "REQUEST.OUT_OF_RANGE",
                    format!("`{day}` isn't a day. Use monday to sunday, in lower case."),
                ));
            };
            numbers.push(n as u8);
        }
        numbers.sort_unstable();
        numbers.dedup();
        if numbers.is_empty() {
            return Err(invalid(
                "time_windows",
                "REQUEST.MISSING",
                "Each time window needs at least one day.".to_owned(),
            ));
        }
        let from = clock_minutes(from, false)?;
        let until = clock_minutes(until, true)?;
        if until <= from {
            return Err(invalid(
                "time_windows",
                "REQUEST.OUT_OF_RANGE",
                "A time window has to end after it starts, on the same day. For one past midnight, \
                 add a second window on the next day."
                    .to_owned(),
            ));
        }
        Ok(TimeWindow {
            days: numbers,
            from,
            until,
        })
    }

    /// The day names, for the API.
    pub fn day_names(&self) -> Vec<String> {
        self.days
            .iter()
            .map(|d| DAY_NAMES[usize::from(*d)].to_owned())
            .collect()
    }

    /// `from` as `HH:MM`.
    pub fn from_text(&self) -> String {
        clock_text(self.from)
    }

    /// `until` as `HH:MM`, where the day's end is `24:00`.
    pub fn until_text(&self) -> String {
        clock_text(self.until)
    }

    fn holds(&self, day: u8, minute: u16) -> bool {
        self.days.contains(&day) && self.from <= minute && minute < self.until
    }
}

fn clock_minutes(text: &str, may_be_day_end: bool) -> Result<u16, AuthError> {
    let bad = || {
        invalid(
            "time_windows",
            "REQUEST.OUT_OF_RANGE",
            format!("`{text}` isn't a time. Write it as HH:MM, from 00:00 to 24:00."),
        )
    };
    let (hours, minutes) = text.split_once(':').ok_or_else(bad)?;
    if hours.len() != 2 || minutes.len() != 2 {
        return Err(bad());
    }
    let hours: u16 = hours.parse().map_err(|_| bad())?;
    let minutes: u16 = minutes.parse().map_err(|_| bad())?;
    if minutes > 59 {
        return Err(bad());
    }
    let total = hours * 60 + minutes;
    match total.cmp(&MINUTES_PER_DAY) {
        std::cmp::Ordering::Less => Ok(total),
        std::cmp::Ordering::Equal if may_be_day_end => Ok(total),
        _ => Err(bad()),
    }
}

fn clock_text(minutes: u16) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Checks a whole list from the API.
pub fn check_list(windows: &[TimeWindow]) -> Result<(), AuthError> {
    if windows.len() > MAX_WINDOWS {
        return Err(invalid(
            "time_windows",
            "REQUEST.OUT_OF_RANGE",
            format!("A profile can have at most {MAX_WINDOWS} time windows."),
        ));
    }
    Ok(())
}

/// The stored form.
pub fn to_stored(windows: &[TimeWindow]) -> String {
    Value::Array(
        windows
            .iter()
            .map(|w| json!({"days": w.days, "from": w.from, "until": w.until}))
            .collect(),
    )
    .to_string()
}

/// Reads the stored form. `None` if it can't be read.
pub fn from_stored(text: &str) -> Option<Vec<TimeWindow>> {
    let list: Vec<Value> = serde_json::from_str(text).ok()?;
    list.iter()
        .map(|w| {
            let days: Vec<u8> = w["days"]
                .as_array()?
                .iter()
                .map(|d| d.as_u64().filter(|d| *d < 7).map(|d| d as u8))
                .collect::<Option<_>>()?;
            let from = u16::try_from(w["from"].as_u64()?).ok()?;
            let until = u16::try_from(w["until"].as_u64()?).ok()?;
            (from < until && until <= MINUTES_PER_DAY && !days.is_empty()).then_some(TimeWindow {
                days,
                from,
                until,
            })
        })
        .collect()
}

/// Whether a profile with these stored windows may be used at this moment in this zone. No windows
/// stored means no limit. Windows that can't be read allow nothing.
pub fn allows(stored: Option<&str>, at: Timestamp, zone: &TimeZone) -> bool {
    let Some(text) = stored else {
        return true;
    };
    let Some(windows) = from_stored(text) else {
        tracing::warn!("a profile's time windows couldn't be read, so it's blocked");
        return false;
    };
    let local = at.to_zoned(zone.clone());
    let day = match local.weekday() {
        Weekday::Monday => 0,
        Weekday::Tuesday => 1,
        Weekday::Wednesday => 2,
        Weekday::Thursday => 3,
        Weekday::Friday => 4,
        Weekday::Saturday => 5,
        Weekday::Sunday => 6,
    };
    let minute = local.hour() as u16 * 60 + local.minute() as u16;
    windows.iter().any(|w| w.holds(day, minute))
}

/// Reads a `server.time_zone` value: an IANA name, or empty for the computer's own zone.
pub fn zone_named(name: &str) -> Result<TimeZone, String> {
    if name.trim().is_empty() {
        return Ok(TimeZone::system());
    }
    TimeZone::get(name.trim()).map_err(|e| e.to_string())
}

/// The server's time zone, shared by every clone of [`crate::Auth`]. A config change swaps it.
#[derive(Clone)]
pub struct ServerZone(Arc<RwLock<TimeZone>>);

impl ServerZone {
    /// The computer's own zone, until told otherwise.
    pub fn system() -> Self {
        Self(Arc::new(RwLock::new(TimeZone::system())))
    }

    /// The zone now.
    pub fn get(&self) -> TimeZone {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Changes it. Every request after this reads windows in the new zone.
    pub fn set(&self, zone: TimeZone) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = zone;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(days: &[&str], from: &str, until: &str) -> TimeWindow {
        let days: Vec<String> = days.iter().map(|d| (*d).to_owned()).collect();
        TimeWindow::parse(&days, from, until).unwrap()
    }

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn windows_read_and_write_back() {
        let w = window(&["sunday", "monday", "monday"], "07:30", "24:00");
        assert_eq!(w.days, vec![0, 6]);
        assert_eq!((w.from, w.until), (450, 1440));
        assert_eq!(w.day_names(), vec!["monday", "sunday"]);
        assert_eq!(
            (w.from_text(), w.until_text()),
            ("07:30".into(), "24:00".into())
        );
        let stored = to_stored(std::slice::from_ref(&w));
        assert_eq!(from_stored(&stored), Some(vec![w]));
    }

    #[test]
    fn bad_windows_are_refused() {
        let days = vec!["monday".to_owned()];
        for (from, until) in [
            ("19:00", "07:00"),
            ("08:00", "08:00"),
            ("24:00", "24:00"),
            ("7:00", "08:00"),
            ("07:60", "08:00"),
            ("07:00", "24:01"),
            ("07:00", "25:00"),
            ("noon", "13:00"),
        ] {
            assert!(
                TimeWindow::parse(&days, from, until).is_err(),
                "{from}-{until}"
            );
        }
        assert!(TimeWindow::parse(&[], "07:00", "08:00").is_err());
        assert!(TimeWindow::parse(&["Monday".to_owned()], "07:00", "08:00").is_err());
        assert!(
            check_list(&vec![
                window(&["monday"], "07:00", "08:00");
                MAX_WINDOWS + 1
            ])
            .is_err()
        );
    }

    #[test]
    fn a_window_holds_from_its_start_up_to_its_end_in_the_servers_zone() {
        let london = TimeZone::get("Europe/London").unwrap();
        // Weekdays 07:00 to 19:30.
        let stored = to_stored(&[window(
            &["monday", "tuesday", "wednesday", "thursday", "friday"],
            "07:00",
            "19:30",
        )]);
        let stored = Some(stored.as_str());
        // Wednesday 2026-01-14, winter: London is UTC.
        assert!(allows(stored, at("2026-01-14T07:00:00Z"), &london));
        assert!(allows(stored, at("2026-01-14T19:29:59Z"), &london));
        assert!(!allows(stored, at("2026-01-14T19:30:00Z"), &london));
        assert!(!allows(stored, at("2026-01-14T06:59:59Z"), &london));
        // Wednesday 2026-07-15, summer: London is UTC+1, so 19:30 there is 18:30 UTC.
        assert!(allows(stored, at("2026-07-15T18:29:00Z"), &london));
        assert!(!allows(stored, at("2026-07-15T18:30:00Z"), &london));
        // Saturday isn't in it.
        assert!(!allows(stored, at("2026-01-17T12:00:00Z"), &london));
        // Auckland is UTC+13 in January: midday Friday UTC is 1 am Saturday there, and midnight
        // Wednesday UTC is 1 pm Wednesday.
        let auckland = TimeZone::get("Pacific/Auckland").unwrap();
        assert!(!allows(stored, at("2026-01-16T12:00:00Z"), &auckland));
        assert!(allows(stored, at("2026-01-14T00:00:00Z"), &auckland));
    }

    #[test]
    fn no_windows_is_no_limit_and_an_empty_or_unreadable_list_allows_nothing() {
        let utc = TimeZone::UTC;
        let now = Timestamp::now();
        assert!(allows(None, now, &utc));
        assert!(!allows(Some("[]"), now, &utc));
        assert!(!allows(Some("not json"), now, &utc));
        assert!(!allows(
            Some(r#"[{"days":[9],"from":0,"until":1440}]"#),
            now,
            &utc
        ));
        assert!(allows(
            Some(r#"[{"days":[0,1,2,3,4,5,6],"from":0,"until":1440}]"#),
            now,
            &utc
        ));
    }

    #[test]
    fn a_zone_is_read_by_name_or_is_the_computers_own() {
        assert!(zone_named("Europe/Berlin").is_ok());
        assert!(zone_named("").is_ok());
        assert!(zone_named("Mars/Olympus").is_err());
    }
}
