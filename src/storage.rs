//! التخزين المحلي الآمن (كتابة ذرّية، سجل الإملاءات، التصحيح، الاختصارات، الملاحظات).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::commands::normalize;
use crate::json::Json;

pub const HISTORY_LIMIT: usize = 20;
pub const NOTES_FILENAME: &str = "notes.txt";
pub const LOG_FILENAME: &str = "mumli.log";
const LOG_MAX_BYTES: u64 = 2 * 1024 * 1024;

static LOG_PATH: OnceLock<Mutex<PathBuf>> = OnceLock::new();

pub fn init_log(dir: &Path) -> PathBuf {
    let _ = fs::create_dir_all(dir);
    let path = dir.join(LOG_FILENAME);
    if let Some(m) = LOG_PATH.get() {
        if let Ok(mut g) = m.lock() {
            *g = path.clone();
        }
    } else {
        let _ = LOG_PATH.set(Mutex::new(path.clone()));
    }
    path
}

pub fn log_line(msg: &str) {
    let Some(m) = LOG_PATH.get() else {
        return;
    };
    let Ok(path) = m.lock().map(|g| g.clone()) else {
        return;
    };
    if let Ok(meta) = fs::metadata(&path)
        && meta.len() > LOG_MAX_BYTES
    {
        let old = path.with_file_name("mumli.log.old");
        let _ = fs::remove_file(&old);
        let _ = fs::rename(&path, &old);
    }
    let (date, time, _, _, _, _, _) = local_stamp();
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{} {}] {}", date, time, msg);
    }
}

pub fn atomic_write_text(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = path.with_file_name(format!(
        ".{}.{}.tmp",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("mumli"),
        nanos
    ));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(content.as_bytes())?;
        f.flush()?;
        let _ = f.sync_all();
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

pub fn writable_data_dir(preferred: &Path) -> PathBuf {
    if fs::create_dir_all(preferred).is_ok() {
        let probe = preferred.join(".mumli_write_test");
        if fs::write(&probe, b"ok").is_ok() {
            let _ = fs::remove_file(&probe);
            return preferred.to_path_buf();
        }
    }
    #[cfg(windows)]
    if let Some(base) = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA")) {
        let alt = PathBuf::from(base).join("Mumli");
        let _ = fs::create_dir_all(&alt);
        return alt;
    }
    #[cfg(not(windows))]
    if let Some(home) = std::env::var_os("HOME") {
        let alt = PathBuf::from(home).join(".local/share/mumli");
        let _ = fs::create_dir_all(&alt);
        return alt;
    }
    preferred.to_path_buf()
}

pub fn local_stamp() -> (String, String, String, String, String, String, &'static str) {
    const WEEKDAYS_SUN0: [&str; 7] = [
        "الأحد",
        "الإثنين",
        "الثلاثاء",
        "الأربعاء",
        "الخميس",
        "الجمعة",
        "السبت",
    ];
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTimeWin {
            w_year: u16,
            w_month: u16,
            w_day_of_week: u16,
            w_day: u16,
            w_hour: u16,
            w_minute: u16,
            w_second: u16,
            w_milliseconds: u16,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLocalTime(st: *mut SystemTimeWin);
        }
        let mut st = SystemTimeWin {
            w_year: 0,
            w_month: 0,
            w_day_of_week: 0,
            w_day: 0,
            w_hour: 0,
            w_minute: 0,
            w_second: 0,
            w_milliseconds: 0,
        };
        unsafe { GetLocalTime(&mut st) };
        let ys = format!("{:04}", st.w_year);
        let ms = format!("{:02}", st.w_month);
        let ds = format!("{:02}", st.w_day);
        let date = format!("{}-{}-{}", ys, ms, ds);
        let time = format!("{:02}:{:02}", st.w_hour, st.w_minute);
        let datetime = format!("{} {}", date, time);
        let wday = WEEKDAYS_SUN0[(st.w_day_of_week as usize) % 7];
        return (date, time, datetime, ys, ms, ds, wday);
    }
    #[cfg(not(windows))]
    {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let days = secs.div_euclid(86_400);
        let sod = secs.rem_euclid(86_400);
        let hour = sod / 3600;
        let min = (sod % 3600) / 60;
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = (z - era * 146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe as i64 + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = y + if m <= 2 { 1 } else { 0 };
        // 1970-01-01 was Thursday (index 4 in Sun=0..Sat=6)
        let wday = ((days + 4).rem_euclid(7)) as usize;
        let ys = format!("{:04}", year);
        let ms = format!("{:02}", m);
        let ds = format!("{:02}", d);
        let date = format!("{}-{}-{}", ys, ms, ds);
        let time = format!("{:02}:{:02}", hour, min);
        let datetime = format!("{} {}", date, time);
        (date, time, datetime, ys, ms, ds, WEEKDAYS_SUN0[wday])
    }
}

pub fn expand_placeholders(text: &str, clipboard: Option<&str>) -> String {
    if !text.contains('{') {
        return text.to_string();
    }
    let (date, time, datetime, year, month, day, weekday) = local_stamp();
    let mut out = text.to_string();
    if out.contains("{date}") {
        out = out.replace("{date}", &date);
    }
    if out.contains("{time}") {
        out = out.replace("{time}", &time);
    }
    if out.contains("{datetime}") {
        out = out.replace("{datetime}", &datetime);
    }
    if out.contains("{year}") {
        out = out.replace("{year}", &year);
    }
    if out.contains("{month}") {
        out = out.replace("{month}", &month);
    }
    if out.contains("{day}") {
        out = out.replace("{day}", &day);
    }
    if out.contains("{weekday}") {
        out = out.replace("{weekday}", weekday);
    }
    if out.contains("{clipboard}") {
        out = out.replace("{clipboard}", clipboard.unwrap_or(""));
    }
    out
}

pub fn append_note(base: &Path, note: &str) -> Option<PathBuf> {
    let clean = note.trim();
    if clean.is_empty() {
        return None;
    }
    let _ = fs::create_dir_all(base);
    let p = base.join(NOTES_FILENAME);
    let (_, _, datetime, _, _, _, _) = local_stamp();
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&p)
        .ok()?;
    writeln!(f, "- {} — {}", datetime, clean).ok()?;
    Some(p)
}

pub fn parse_snippets(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let sep = if line.contains('=') {
            '='
        } else if line.contains(':') {
            ':'
        } else {
            continue;
        };
        if let Some((k, v)) = line.split_once(sep) {
            let nk = normalize(k);
            let val = v.trim();
            if !nk.is_empty() && !val.is_empty() {
                out.push((nk, val.to_string()));
            }
        }
    }
    out
}

pub fn parse_replacements(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((w, r)) = line.split_once('=') {
            let w = w.trim();
            if !w.is_empty() {
                out.push((w.to_string(), r.trim().to_string()));
            }
        }
    }
    out.sort_by(|a, b| b.0.chars().count().cmp(&a.0.chars().count()));
    out
}

pub fn apply_replacements(text: &str, rules: &[(String, String)]) -> String {
    if text.is_empty() || rules.is_empty() {
        return text.to_string();
    }
    let mut out = text.to_string();
    for (wrong, right) in rules {
        if out.contains(wrong.as_str()) {
            out = out.replace(wrong.as_str(), right.as_str());
        }
    }
    out
}

pub fn load_history(base: &Path) -> Vec<(String, String)> {
    let path = base.join("history.json");
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let Ok(Json::Arr(items)) = Json::parse(&raw) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|it| {
            let tm = it.get("time")?.as_str()?.to_string();
            let txt = it.get("text")?.as_str()?.to_string();
            if txt.is_empty() {
                None
            } else {
                Some((tm, txt))
            }
        })
        .take(HISTORY_LIMIT)
        .collect()
}

pub fn append_history(base: &Path, text: &str) {
    let clean = text.trim();
    if clean.is_empty() {
        return;
    }
    let path = base.join("history.json");
    let mut items: Vec<Json> = fs::read_to_string(&path)
        .ok()
        .and_then(|s| Json::parse(&s).ok())
        .and_then(|j| match j {
            Json::Arr(a) => Some(a),
            _ => None,
        })
        .unwrap_or_default();
    let (_, time, _, _, _, _, _) = local_stamp();
    items.insert(
        0,
        Json::Obj(vec![
            ("time".into(), Json::Str(time)),
            ("text".into(), Json::Str(clean.to_string())),
        ]),
    );
    items.truncate(HISTORY_LIMIT);
    let _ = atomic_write_text(&path, &Json::Arr(items).to_json_string(true));
}

pub fn clear_history(base: &Path) {
    let path = base.join("history.json");
    let _ = atomic_write_text(&path, "[]\n");
}
