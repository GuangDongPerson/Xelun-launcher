//! Real game-process playtime tracking, persisted by local calendar day.
//!
//! Durations come from each Java process's creation timestamp (`GetProcessTimes`) and the moment
//! it exits, not from UI activity. Cross-midnight intervals are split at the local midnight before
//! being added to daily totals.
//!
//! 按本地自然日持久化真实游戏进程游玩时长。
//!
//! 时长来自 Java 进程的创建时间（`GetProcessTimes`）到退出时间，而不是 UI 活跃时间。跨午夜的区间
//! 会先按本地午夜拆分，再计入各自日期。

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, FILETIME, SYSTEMTIME};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
    TzSpecificLocalTimeToSystemTime,
};

const WINDOWS_EPOCH_DIFFERENCE_100NS: u64 = 116_444_736_000_000_000;
const POLL_INTERVAL: Duration = Duration::from_secs(1);
const FLUSH_INTERVAL: Duration = Duration::from_secs(5);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn playtime_path(local: &Path) -> PathBuf {
    local.join("playtime.json")
}

fn load_days(local: &Path) -> HashMap<String, u64> {
    let Ok(text) = fs::read_to_string(playtime_path(local)) else {
        return HashMap::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return HashMap::new();
    };
    value["days"]
        .as_object()
        .map(|days| {
            days.iter()
                .filter_map(|(date, ms)| ms.as_u64().map(|ms| (date.clone(), ms)))
                .collect()
        })
        .unwrap_or_default()
}

fn save_days(local: &Path, days: &HashMap<String, u64>) -> bool {
    let mut ordered: Vec<_> = days.iter().collect();
    ordered.sort_by(|left, right| left.0.cmp(right.0));
    let object: Map<String, Value> = ordered
        .into_iter()
        .map(|(date, ms)| (date.clone(), json!(ms)))
        .collect();
    let _ = fs::create_dir_all(local);
    let path = playtime_path(local);
    let temporary = path.with_extension(format!("json.tmp.{}", std::process::id()));
    let text = serde_json::to_string_pretty(&json!({
        "schema": 1,
        "days": Value::Object(object)
    }))
    .unwrap_or_default();
    if fs::write(&temporary, text).is_err() {
        return false;
    }
    if fs::rename(&temporary, &path).is_err() {
        let _ = fs::remove_file(&path);
        if fs::rename(&temporary, &path).is_err() {
            return false;
        }
    }
    true
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += if month <= 2 { 1 } else { 0 };
    (year as i32, month as u32, day as u32)
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let mut year = year as i64;
    let month = month as i64;
    let day = day as i64;
    year -= if month <= 2 { 1 } else { 0 };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn date_key(year: i32, month: u32, day: u32) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(windows)]
fn unix_ms_to_filetime(ms: u64) -> FILETIME {
    let ticks = WINDOWS_EPOCH_DIFFERENCE_100NS.saturating_add(ms.saturating_mul(10_000));
    FILETIME {
        dwLowDateTime: (ticks & 0xFFFF_FFFF) as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    }
}

#[cfg(windows)]
fn filetime_to_unix_ms(filetime: FILETIME) -> u64 {
    let ticks = ((filetime.dwHighDateTime as u64) << 32) | filetime.dwLowDateTime as u64;
    ticks
        .saturating_sub(WINDOWS_EPOCH_DIFFERENCE_100NS)
        .checked_div(10_000)
        .unwrap_or(0)
}

#[cfg(windows)]
fn local_system_time_for_ms(ms: u64) -> Option<SYSTEMTIME> {
    unsafe {
        let filetime = unix_ms_to_filetime(ms);
        let mut utc = SYSTEMTIME::default();
        FileTimeToSystemTime(&filetime, &mut utc).ok()?;
        let mut local = SYSTEMTIME::default();
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
        Some(local)
    }
}

#[cfg(windows)]
fn local_date_for_ms(ms: u64) -> String {
    local_system_time_for_ms(ms)
        .map(|time| date_key(time.wYear as i32, time.wMonth as u32, time.wDay as u32))
        .unwrap_or_else(|| "1970-01-01".into())
}

#[cfg(windows)]
fn next_local_midnight_ms(ms: u64) -> Option<u64> {
    let local = local_system_time_for_ms(ms)?;
    let next_day = days_from_civil(local.wYear as i32, local.wMonth as u32, local.wDay as u32) + 1;
    let (year, month, day) = civil_from_days(next_day);
    let local_midnight = SYSTEMTIME {
        wYear: year as u16,
        wMonth: month as u16,
        wDay: day as u16,
        ..Default::default()
    };
    unsafe {
        let mut utc_midnight = SYSTEMTIME::default();
        TzSpecificLocalTimeToSystemTime(None, &local_midnight, &mut utc_midnight).ok()?;
        let mut filetime = FILETIME::default();
        SystemTimeToFileTime(&utc_midnight, &mut filetime).ok()?;
        Some(filetime_to_unix_ms(filetime))
    }
}

#[cfg(not(windows))]
fn local_date_for_ms(ms: u64) -> String {
    let days = (ms / 86_400_000) as i64;
    let (year, month, day) = civil_from_days(days);
    date_key(year, month, day)
}

#[cfg(not(windows))]
fn next_local_midnight_ms(ms: u64) -> Option<u64> {
    Some((ms / 86_400_000 + 1) * 86_400_000)
}

/// Add a wall-clock interval to local daily buckets, splitting at every midnight.
/// 将一段墙钟时间计入本地每日桶，并在每个午夜处拆分。
fn add_interval(days: &mut HashMap<String, u64>, start_ms: u64, end_ms: u64) {
    let mut cursor = start_ms;
    while cursor < end_ms {
        let date = local_date_for_ms(cursor);
        let boundary = next_local_midnight_ms(cursor)
            .filter(|boundary| *boundary > cursor)
            .unwrap_or(end_ms)
            .min(end_ms);
        if boundary <= cursor {
            break;
        }
        *days.entry(date).or_insert(0) += boundary - cursor;
        cursor = boundary;
    }
}

fn recent_dates() -> Vec<String> {
    let today_ms = now_ms();
    let today = local_system_time_for_ms(today_ms);
    let today_days = today
        .map(|time| days_from_civil(time.wYear as i32, time.wMonth as u32, time.wDay as u32))
        .unwrap_or(0);
    (-6..=0)
        .map(|offset| {
            let (year, month, day) = civil_from_days(today_days + offset);
            date_key(year, month, day)
        })
        .collect()
}

/// Display-ready snapshot: today's duration and seven local calendar days.
/// 可供界面显示的快照：今日时长与最近七个本地自然日。
pub fn snapshot(local: &Path) -> Value {
    let days = load_days(local);
    let dates = recent_dates();
    let today = dates.last().cloned().unwrap_or_default();
    let recent: Vec<Value> = dates
        .iter()
        .map(|date| {
            json!({
                "date": date,
                "ms": days.get(date).copied().unwrap_or(0)
            })
        })
        .collect();
    json!({
        "today": days.get(&today).copied().unwrap_or(0),
        "todayDate": today,
        "days": recent
    })
}

#[cfg(windows)]
fn process_creation_ms(pid: u32) -> Option<u64> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let result = GetProcessTimes(process, &mut creation, &mut exit, &mut kernel, &mut user);
        let _ = CloseHandle(process);
        result.ok()?;
        Some(filetime_to_unix_ms(creation))
    }
}

#[cfg(not(windows))]
fn process_creation_ms(_pid: u32) -> Option<u64> {
    None
}

fn live_game_processes() -> HashSet<u32> {
    crate::inject::scan()
        .into_iter()
        .filter(|target| {
            matches!(
                target["client"].as_str(),
                Some("Lunar" | "Badlion" | "Minecraft")
            )
        })
        .filter_map(|target| target["pid"].as_u64().map(|pid| pid as u32))
        .collect()
}

/// Start the background process monitor. It samples every second, persists at least every five
/// seconds while a game is active, and emits a fresh snapshot whenever persistent values change.
/// 启动后台进程监控。每秒采样；游戏活跃时至少每五秒落盘一次；持久值变化时推送新快照。
pub fn start(local: PathBuf, emit: impl Fn(Value) + Send + 'static) {
    std::thread::Builder::new()
        .name("xelun-playtime".into())
        .spawn(move || {
            let mut days = load_days(&local);
            let mut active: HashMap<u32, u64> = HashMap::new();
            let mut last_flush = Instant::now();
            let mut emitted_initial = false;
            loop {
                let now = now_ms();
                let live = live_game_processes();
                let mut changed = false;
                let mut process_exited = false;

                for &pid in live.iter() {
                    if !active.contains_key(&pid) {
                        let started = process_creation_ms(pid).unwrap_or(now);
                        add_interval(&mut days, started, now);
                        active.insert(pid, now);
                        changed = true;
                    } else if let Some(last) = active.get_mut(&pid) {
                        if now > *last {
                            add_interval(&mut days, *last, now);
                            *last = now;
                            changed = true;
                        }
                    }
                }

                let exited: Vec<u32> = active
                    .keys()
                    .copied()
                    .filter(|pid| !live.contains(pid))
                    .collect();
                for pid in exited {
                    if let Some(last) = active.remove(&pid) {
                        if now > last {
                            add_interval(&mut days, last, now);
                            changed = true;
                        }
                    }
                    process_exited = true;
                }

                let due = !emitted_initial
                    || process_exited
                    || (changed && last_flush.elapsed() >= FLUSH_INTERVAL);
                if due {
                    if changed && !save_days(&local, &days) {
                        std::thread::sleep(POLL_INTERVAL);
                        continue;
                    }
                    last_flush = Instant::now();
                    emitted_initial = true;
                    emit(snapshot(&local));
                }
                std::thread::sleep(POLL_INTERVAL);
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::{add_interval, civil_from_days, days_from_civil};
    use std::collections::HashMap;

    #[test]
    fn civil_date_round_trip() {
        let days = days_from_civil(2026, 12, 19);
        assert_eq!(civil_from_days(days), (2026, 12, 19));
    }

    #[test]
    fn interval_is_assigned_to_a_local_date() {
        let mut days = HashMap::new();
        let start = 1_700_000_000_000u64;
        add_interval(&mut days, start, start + 65_000);
        let date = super::local_date_for_ms(start);
        assert_eq!(days.get(&date), Some(&65_000));
    }

    #[cfg(windows)]
    #[test]
    fn interval_crossing_local_midnight_is_split_between_days() {
        let tomorrow = super::next_local_midnight_ms(super::now_ms()).expect("next midnight");
        let start = tomorrow - 1_000;
        let end = tomorrow + 1_000;
        let mut days = HashMap::new();
        add_interval(&mut days, start, end);
        assert_eq!(days.len(), 2);
        assert!(days.values().all(|value| *value == 1_000));
    }
}
