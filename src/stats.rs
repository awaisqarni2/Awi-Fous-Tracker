//! Permanent daily focus history and insights persisted per month.
//!
//! Each calendar month is stored locally under
//! `%APPDATA%\taskbar-focus\history\YYYY-MM.toml` (never in a temporary
//! directory). Active running time from both Focus sessions and Timer mode is
//! saved atomically to the current month's file so past months stay intact
//! indefinitely until the user explicitly deletes an old month.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

const HISTORY_DIR: &str = "history";
const LEGACY_FILE: &str = "stats.toml";

/// Tracked focus work for a single local calendar day.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DayRecord {
    /// Local calendar date in `YYYY-MM-DD` format.
    pub date: String,
    /// Active seconds spent in Focus intervals on this day.
    pub focus_secs: f64,
    /// Active seconds spent in Timer (stopwatch) mode on this day.
    pub timer_secs: f64,
    /// Number of Focus sessions run to completion on this day.
    pub completed_sessions: u32,
}

impl DayRecord {
    fn has_activity(&self) -> bool {
        self.focus_secs > 0.0 || self.timer_secs > 0.0 || self.completed_sessions > 0
    }

    fn total_secs_u64(&self) -> u64 {
        (self.focus_secs + self.timer_secs).max(0.0) as u64
    }
}

/// On-disk per-month archive stored at `history/YYYY-MM.toml`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct MonthFile {
    pub month: String,
    pub days: Vec<DayRecord>,
}

/// Legacy single-file layout migrated seamlessly into per-month archives.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct LegacyStats {
    pub today: DayRecord,
    pub history: Vec<DayRecord>,
}

/// Per-day summary used by 7-day and monthly insight views.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DaySummary {
    pub date: String,
    pub weekday: &'static str,
    pub short_date: String,
    pub is_today: bool,
    pub focus_secs: u64,
    pub timer_secs: u64,
    pub total_secs: u64,
    pub completed_sessions: u32,
}

/// Aggregated insights across the last 7 local calendar days ending today.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeekInsights {
    pub days: Vec<DaySummary>,
    pub total_secs: u64,
    pub avg_secs: u64,
    pub active_days: u32,
    pub best_day_secs: u64,
    pub completed_sessions: u32,
}

/// Per-day slot inside a month's daily bar strip (`day` is `1..=days_in_month`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonthDaySlot {
    pub day: u32,
    pub date: String,
    pub short_label: String,
    pub focus_secs: u64,
    pub timer_secs: u64,
    pub total_secs: u64,
    pub completed_sessions: u32,
}

/// Aggregated insights for a single `YYYY-MM` calendar month.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonthInsights {
    pub month: String,
    pub label: String,
    pub is_current_month: bool,
    pub days_in_month: u32,
    pub daily_slots: Vec<MonthDaySlot>,
    pub total_secs: u64,
    pub focus_secs: u64,
    pub timer_secs: u64,
    pub active_days: u32,
    pub avg_active_day_secs: u64,
    pub completed_sessions: u32,
    pub best_day: Option<(String, u64)>,
    pub storage_bytes: u64,
}

/// Disk footprint and activity totals for one stored month.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonthStorage {
    pub month: String,
    pub label: String,
    pub bytes: u64,
    pub total_secs: u64,
    pub active_days: u32,
    pub is_current: bool,
}

/// Overview of permanent local storage used by all saved monthly history files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageSummary {
    pub dir_display: String,
    pub total_bytes: u64,
    pub month_count: usize,
    pub recorded_days: usize,
    pub months: Vec<MonthStorage>,
}

/// Permanent daily focus tracker backed by per-month TOML files in AppData.
#[derive(Clone, Debug, Default)]
pub struct DailyStats {
    today_date: String,
    days: BTreeMap<String, DayRecord>,
    history_dir: Option<PathBuf>,
}

/// Current local calendar date as `YYYY-MM-DD`.
pub fn today_date() -> String {
    #[cfg(windows)]
    unsafe {
        let t = windows::Win32::System::SystemInformation::GetLocalTime();
        format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
    }
    #[cfg(not(windows))]
    String::from("2026-12-12")
}

/// Format a duration as `HH:MM:SS` for dashboard readouts.
pub fn format_hms(d: Duration) -> String {
    let total = d.as_secs();
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    format!("{h:02}:{m:02}:{s:02}")
}

/// Format a duration compactly for chart labels (e.g., `2h 15m`, `45m`, `0m`).
pub fn format_compact_duration(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    if h > 0 && m > 0 {
        format!("{h}h {m}m")
    } else if h > 0 {
        format!("{h}h")
    } else if m > 0 {
        format!("{m}m")
    } else if secs > 0 {
        "<1m".into()
    } else {
        "0m".into()
    }
}

/// Format a byte count into a human-readable storage label (`B`, `KB`, `MB`).
pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Parse a strict `YYYY-MM-DD` string into `(year, month, day)`.
pub fn parse_ymd(s: &str) -> Option<(i32, u32, u32)> {
    let bytes = s.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let y: i32 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    let d: u32 = s[8..10].parse().ok()?;
    if !(1..=12).contains(&m) || d == 0 || d > days_in_month(y, m) {
        return None;
    }
    Some((y, m, d))
}

/// Parse a strict `YYYY-MM` month key into `(year, month)`.
pub fn parse_ym(s: &str) -> Option<(i32, u32)> {
    let bytes = s.as_bytes();
    if bytes.len() != 7 || bytes[4] != b'-' {
        return None;
    }
    let y: i32 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    if !(1..=12).contains(&m) {
        return None;
    }
    Some((y, m))
}

/// Whether `ym` is a strictly valid `YYYY-MM` key safe to use as a filename.
pub fn is_valid_month_key(ym: &str) -> bool {
    parse_ym(ym).is_some()
}

/// Extract the `YYYY-MM` prefix from a valid `YYYY-MM-DD` date string.
fn month_of_date(ymd: &str) -> Option<String> {
    let (y, m, _) = parse_ymd(ymd)?;
    Some(format!("{y:04}-{m:02}"))
}

/// Number of calendar days in `(year, month)` under the Gregorian calendar.
pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Days since 1970-01-01 using Howard Hinnant's Gregorian civil algorithm.
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = year as i64 - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let d = day as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Inverse of [`days_from_civil`]: convert days since 1970-01-01 to `(year, month, day)`.
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year as i32, m as u32, d as u32)
}

/// Shift a `YYYY-MM-DD` date by `delta_days` (positive or negative).
pub fn date_offset(ymd: &str, delta_days: i64) -> Option<String> {
    let (y, m, d) = parse_ymd(ymd)?;
    let (ny, nm, nd) = civil_from_days(days_from_civil(y, m, d) + delta_days);
    Some(format!("{ny:04}-{nm:02}-{nd:02}"))
}

/// Short English weekday name (`Mon`..`Sun`) for a `YYYY-MM-DD` date.
pub fn weekday_short(ymd: &str) -> &'static str {
    const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let Some((y, m, d)) = parse_ymd(ymd) else {
        return "---";
    };
    let idx = (days_from_civil(y, m, d) + 3).rem_euclid(7) as usize;
    NAMES[idx]
}

fn month_short_name(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        12 => "Dec",
        _ => "---",
    }
}

/// Human-readable month heading (e.g., `"2026-12"` -> `"December 2026"`).
pub fn month_label(ym: &str) -> String {
    let Some((y, m)) = parse_ym(ym) else {
        return ym.to_string();
    };
    let name = match m {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "Unknown",
    };
    format!("{name} {y}")
}

fn short_month_day(ymd: &str) -> String {
    match parse_ymd(ymd) {
        Some((_, m, d)) => format!("{} {:02}", month_short_name(m), d),
        None => ymd.to_string(),
    }
}

fn default_history_dir() -> Option<PathBuf> {
    crate::config::app_dir().map(|d| d.join(HISTORY_DIR))
}

fn default_legacy_path() -> Option<PathBuf> {
    crate::config::app_dir().map(|d| d.join(LEGACY_FILE))
}

fn month_file_path(dir: &Path, month_key: &str) -> Option<PathBuf> {
    if !is_valid_month_key(month_key) {
        return None;
    }
    Some(dir.join(format!("{month_key}.toml")))
}

impl DailyStats {
    /// Load all saved monthly archives from `%APPDATA%\taskbar-focus\history`.
    pub fn load() -> Self {
        Self::load_from_dir(
            default_history_dir(),
            default_legacy_path().as_deref(),
            &today_date(),
        )
    }

    /// Testable core of [`Self::load`] using an explicit storage directory.
    pub fn load_from_dir(
        history_dir: Option<PathBuf>,
        legacy_file: Option<&Path>,
        today: &str,
    ) -> Self {
        let mut stats = DailyStats {
            today_date: today.to_string(),
            days: BTreeMap::new(),
            history_dir,
        };

        if let Some(dir) = stats.history_dir.clone() {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                        continue;
                    }
                    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                        continue;
                    };
                    if !is_valid_month_key(stem) {
                        continue;
                    }
                    if let Ok(raw) = std::fs::read_to_string(&path) {
                        if let Ok(mf) = toml::from_str::<MonthFile>(&raw) {
                            for rec in mf.days {
                                stats.merge_record(rec);
                            }
                        }
                    }
                }
            }
        }

        if let Some(legacy_path) = legacy_file {
            if let Ok(raw) = std::fs::read_to_string(legacy_path) {
                if let Ok(legacy) = toml::from_str::<LegacyStats>(&raw) {
                    let mut touched = BTreeSet::new();
                    for rec in legacy.history.into_iter().chain(std::iter::once(legacy.today)) {
                        if let Some(ym) = month_of_date(&rec.date) {
                            if rec.has_activity() {
                                stats.merge_record(rec);
                                touched.insert(ym);
                            }
                        }
                    }
                    for ym in touched {
                        stats.save_month(&ym);
                    }
                    let _ = std::fs::remove_file(legacy_path);
                }
            }
        }

        stats
    }

    fn merge_record(&mut self, rec: DayRecord) {
        if parse_ymd(&rec.date).is_none() || !rec.has_activity() {
            return;
        }
        let entry = self
            .days
            .entry(rec.date.clone())
            .or_insert_with(|| DayRecord {
                date: rec.date.clone(),
                ..Default::default()
            });
        entry.focus_secs += rec.focus_secs.max(0.0);
        entry.timer_secs += rec.timer_secs.max(0.0);
        entry.completed_sessions = entry
            .completed_sessions
            .saturating_add(rec.completed_sessions);
    }

    /// Current month key (`YYYY-MM`) derived from `today_date`.
    pub fn current_month(&self) -> String {
        month_of_date(&self.today_date).unwrap_or_else(|| "0000-00".into())
    }

    /// Persist the current month's archive atomically on disk.
    pub fn save(&self) {
        if let Some(ym) = month_of_date(&self.today_date) {
            self.save_month(&ym);
        }
    }

    /// Persist a specific `YYYY-MM` archive atomically into `history/YYYY-MM.toml`.
    pub fn save_month(&self, month_key: &str) {
        let Some(dir) = self.history_dir.as_deref() else {
            return;
        };
        let Some(target) = month_file_path(dir, month_key) else {
            return;
        };
        let prefix = format!("{month_key}-");
        let days: Vec<DayRecord> = self
            .days
            .iter()
            .filter(|(k, v)| k.starts_with(&prefix) && v.has_activity())
            .map(|(_, v)| v.clone())
            .collect();

        if days.is_empty() && month_key != self.current_month() {
            let _ = std::fs::remove_file(&target);
            return;
        }

        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
        let archive = MonthFile {
            month: month_key.to_string(),
            days,
        };
        if let Ok(text) = toml::to_string_pretty(&archive) {
            let tmp = target.with_extension("toml.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, &target);
            }
        }
    }

    /// Advance the active date when the local calendar rolls over at midnight.
    ///
    /// Returns `true` when the active date changed.
    pub fn rollover_to(&mut self, date: &str) -> bool {
        if self.today_date == date {
            return false;
        }
        let old_month = month_of_date(&self.today_date);
        let new_month = month_of_date(date);
        if let Some(om) = old_month.as_deref() {
            if new_month.as_deref() != Some(om) {
                self.save_month(om);
            }
        }
        self.today_date = date.to_string();
        true
    }

    /// Add active Focus session time to today's total.
    pub fn record_focus(&mut self, dt: Duration, today: &str) {
        self.rollover_to(today);
        let secs = dt.as_secs_f64();
        if secs.is_finite() && secs > 0.0 {
            let entry = self.today_record_mut();
            entry.focus_secs += secs;
        }
    }

    /// Add active Timer (stopwatch) time to today's total.
    pub fn record_timer(&mut self, dt: Duration, today: &str) {
        self.rollover_to(today);
        let secs = dt.as_secs_f64();
        if secs.is_finite() && secs > 0.0 {
            let entry = self.today_record_mut();
            entry.timer_secs += secs;
        }
    }

    /// Increment today's completed Focus sessions count.
    pub fn record_completed_focus(&mut self, today: &str) {
        self.rollover_to(today);
        let entry = self.today_record_mut();
        entry.completed_sessions = entry.completed_sessions.saturating_add(1);
    }

    /// Clear today's tracked totals while keeping all other days and months intact.
    pub fn reset_today(&mut self, today: &str) {
        self.rollover_to(today);
        self.days.remove(&self.today_date);
    }

    /// Permanently delete an older month's stored file and in-memory records.
    ///
    /// Refuses to delete the active current month or an invalid month key.
    pub fn delete_month(&mut self, month_key: &str) -> bool {
        if !is_valid_month_key(month_key) || month_key == self.current_month() {
            return false;
        }
        let prefix = format!("{month_key}-");
        let had_days = self.days.keys().any(|k| k.starts_with(&prefix));
        self.days.retain(|k, _| !k.starts_with(&prefix));

        let mut removed_file = false;
        if let Some(dir) = self.history_dir.as_deref() {
            if let Some(target) = month_file_path(dir, month_key) {
                if target.exists() {
                    removed_file = std::fs::remove_file(&target).is_ok();
                }
            }
        }
        had_days || removed_file
    }

    fn today_record_mut(&mut self) -> &mut DayRecord {
        let key = self.today_date.clone();
        self.days.entry(key.clone()).or_insert_with(|| DayRecord {
            date: key,
            ..Default::default()
        })
    }

    fn today_record(&self) -> Option<&DayRecord> {
        self.days.get(&self.today_date)
    }

    pub fn date(&self) -> &str {
        &self.today_date
    }

    pub fn total_today(&self) -> Duration {
        let secs = self
            .today_record()
            .map_or(0.0, |r| (r.focus_secs + r.timer_secs).max(0.0));
        Duration::from_secs_f64(secs)
    }

    pub fn focus_today(&self) -> Duration {
        let secs = self.today_record().map_or(0.0, |r| r.focus_secs.max(0.0));
        Duration::from_secs_f64(secs)
    }

    pub fn timer_today(&self) -> Duration {
        let secs = self.today_record().map_or(0.0, |r| r.timer_secs.max(0.0));
        Duration::from_secs_f64(secs)
    }

    pub fn completed_sessions(&self) -> u32 {
        self.today_record().map_or(0, |r| r.completed_sessions)
    }

    /// Build 7-day rolling week insights (`today - 6` through `today`).
    pub fn week_insights(&self) -> WeekInsights {
        let mut days = Vec::with_capacity(7);
        let mut total_secs = 0u64;
        let mut active_days = 0u32;
        let mut best_day_secs = 0u64;
        let mut completed_sessions = 0u32;

        for offset in -6..=0 {
            let date = date_offset(&self.today_date, offset)
                .unwrap_or_else(|| self.today_date.clone());
            let rec = self.days.get(&date);
            let focus_secs = rec.map_or(0, |r| r.focus_secs.max(0.0) as u64);
            let timer_secs = rec.map_or(0, |r| r.timer_secs.max(0.0) as u64);
            let day_total = rec.map_or(0, DayRecord::total_secs_u64);
            let sessions = rec.map_or(0, |r| r.completed_sessions);
            if day_total > 0 {
                active_days += 1;
            }
            best_day_secs = best_day_secs.max(day_total);
            total_secs = total_secs.saturating_add(day_total);
            completed_sessions = completed_sessions.saturating_add(sessions);

            let short_date = match parse_ymd(&date) {
                Some((_, m, d)) => format!("{m:02}/{d:02}"),
                None => date.clone(),
            };
            days.push(DaySummary {
                weekday: weekday_short(&date),
                short_date,
                is_today: offset == 0,
                date,
                focus_secs,
                timer_secs,
                total_secs: day_total,
                completed_sessions: sessions,
            });
        }

        WeekInsights {
            days,
            total_secs,
            avg_secs: total_secs / 7,
            active_days,
            best_day_secs,
            completed_sessions,
        }
    }

    /// All stored months sorted newest-first, always including the current month.
    pub fn available_months(&self) -> Vec<String> {
        let mut set = BTreeSet::new();
        let cur = self.current_month();
        if is_valid_month_key(&cur) {
            set.insert(cur);
        }
        for date in self.days.keys() {
            if let Some(ym) = month_of_date(date) {
                set.insert(ym);
            }
        }
        if let Some(dir) = self.history_dir.as_deref() {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("toml") {
                        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                            if is_valid_month_key(stem) {
                                set.insert(stem.to_string());
                            }
                        }
                    }
                }
            }
        }
        set.into_iter().rev().collect()
    }

    /// Exact byte size on disk for a specific month's `YYYY-MM.toml` file.
    pub fn month_file_bytes(&self, month_key: &str) -> u64 {
        let Some(dir) = self.history_dir.as_deref() else {
            return 0;
        };
        let Some(target) = month_file_path(dir, month_key) else {
            return 0;
        };
        std::fs::metadata(target).map(|m| m.len()).unwrap_or(0)
    }

    /// Detailed insights for a selected `YYYY-MM` calendar month.
    pub fn month_insights(&self, month_key: &str) -> MonthInsights {
        let (year, month) = parse_ym(month_key).unwrap_or((2026, 1));
        let dim = days_in_month(year, month);
        let mut daily_slots = Vec::with_capacity(dim as usize);
        let mut total_secs = 0u64;
        let mut focus_secs = 0u64;
        let mut timer_secs = 0u64;
        let mut active_days = 0u32;
        let mut completed_sessions = 0u32;
        let mut best_day: Option<(String, u64)> = None;

        for day in 1..=dim {
            let date = format!("{year:04}-{month:02}-{day:02}");
            let rec = self.days.get(&date);
            let f = rec.map_or(0, |r| r.focus_secs.max(0.0) as u64);
            let t = rec.map_or(0, |r| r.timer_secs.max(0.0) as u64);
            let total = rec.map_or(0, DayRecord::total_secs_u64);
            let sessions = rec.map_or(0, |r| r.completed_sessions);
            if total > 0 {
                active_days += 1;
                if best_day.as_ref().is_none_or(|(_, best)| total > *best) {
                    best_day = Some((short_month_day(&date), total));
                }
            }
            total_secs = total_secs.saturating_add(total);
            focus_secs = focus_secs.saturating_add(f);
            timer_secs = timer_secs.saturating_add(t);
            completed_sessions = completed_sessions.saturating_add(sessions);

            daily_slots.push(MonthDaySlot {
                day,
                short_label: short_month_day(&date),
                date,
                focus_secs: f,
                timer_secs: t,
                total_secs: total,
                completed_sessions: sessions,
            });
        }

        let avg_active_day_secs = if active_days > 0 {
            total_secs / active_days as u64
        } else {
            0
        };

        MonthInsights {
            month: month_key.to_string(),
            label: month_label(month_key),
            is_current_month: month_key == self.current_month(),
            days_in_month: dim,
            daily_slots,
            total_secs,
            focus_secs,
            timer_secs,
            active_days,
            avg_active_day_secs,
            completed_sessions,
            best_day,
            storage_bytes: self.month_file_bytes(month_key),
        }
    }

    /// Real disk usage and per-month breakdown of permanent focus history files.
    pub fn storage_summary(&self) -> StorageSummary {
        let current = self.current_month();
        let months_list = self.available_months();
        let mut total_bytes = 0u64;
        let mut months = Vec::with_capacity(months_list.len());

        for ym in months_list {
            let prefix = format!("{ym}-");
            let mut m_secs = 0u64;
            let mut m_days = 0u32;
            for (k, r) in &self.days {
                if k.starts_with(&prefix) {
                    let s = r.total_secs_u64();
                    if s > 0 {
                        m_secs = m_secs.saturating_add(s);
                        m_days += 1;
                    }
                }
            }
            let bytes = self.month_file_bytes(&ym);
            total_bytes = total_bytes.saturating_add(bytes);
            months.push(MonthStorage {
                label: month_label(&ym),
                is_current: ym == current,
                month: ym,
                bytes,
                total_secs: m_secs,
                active_days: m_days,
            });
        }

        let dir_display = self
            .history_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "%APPDATA%\\taskbar-focus\\history".into());

        let recorded_days = self.days.values().filter(|r| r.has_activity()).count();

        StorageSummary {
            dir_display,
            total_bytes,
            month_count: months.len(),
            recorded_days,
            months,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_date_offset_and_weekday_handle_leap_and_year_rollover() {
        assert_eq!(weekday_short("1970-01-01"), "Thu");
        assert_eq!(weekday_short("2026-12-12"), "Sat");
        assert_eq!(date_offset("2024-03-01", -1), Some("2024-02-29".into()));
        assert_eq!(date_offset("2026-01-02", -5), Some("2025-12-28".into()));
        assert_eq!(month_label("2026-12"), "December 2026");
        assert!(!is_valid_month_key("../2026"));
        assert!(is_valid_month_key("2026-11"));
    }

    #[test]
    fn week_insights_computes_each_day_total_and_average() {
        let mut s = DailyStats::load_from_dir(None, None, "2026-11-30");
        s.record_focus(Duration::from_secs(9999), "2026-11-30");
        s.record_focus(Duration::from_secs(3600), "2026-12-06");
        s.record_timer(Duration::from_secs(1800), "2026-12-10");
        s.record_focus(Duration::from_secs(1600), "2026-12-12");
        s.record_completed_focus("2026-12-12");

        let w = s.week_insights();
        assert_eq!(w.days.len(), 7);
        assert_eq!(w.days[0].date, "2026-12-06");
        assert_eq!(w.days[0].total_secs, 3600);
        assert_eq!(w.days[4].date, "2026-12-10");
        assert_eq!(w.days[4].timer_secs, 1800);
        assert_eq!(w.days[6].date, "2026-12-12");
        assert!(w.days[6].is_today);
        assert_eq!(w.total_secs, 7000);
        assert_eq!(w.avg_secs, 1000);
        assert_eq!(w.active_days, 3);
        assert_eq!(w.completed_sessions, 1);
    }

    #[test]
    fn month_insights_and_deleting_old_month_on_disk() {
        let unique = format!(
            "awi_focus_stats_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let dir = std::env::temp_dir().join(unique);

        let mut s = DailyStats::load_from_dir(Some(dir.clone()), None, "2026-11-28");
        s.record_focus(Duration::from_secs(3000), "2026-11-28");
        s.record_completed_focus("2026-11-28");
        s.save();

        assert!(s.rollover_to("2026-12-12"));
        s.record_timer(Duration::from_secs(1200), "2026-12-12");
        s.save();

        let reloaded = DailyStats::load_from_dir(Some(dir.clone()), None, "2026-12-12");
        assert_eq!(reloaded.available_months(), vec!["2026-12", "2026-11"]);

        let nov = reloaded.month_insights("2026-11");
        assert_eq!(nov.total_secs, 3000);
        assert_eq!(nov.active_days, 1);
        assert_eq!(nov.completed_sessions, 1);
        assert!(nov.storage_bytes > 0);

        let storage_before = reloaded.storage_summary();
        assert_eq!(storage_before.month_count, 2);
        assert!(storage_before.total_bytes > 0);

        let mut s2 = reloaded;
        assert!(!s2.delete_month("2026-12"));
        assert!(s2.delete_month("2026-11"));
        assert_eq!(s2.available_months(), vec!["2026-12"]);
        assert!(!dir.join("2026-11.toml").exists());
        assert_eq!(s2.total_today(), Duration::from_secs(1200));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
