//! ثوابت وإعدادات ومسارات مُملي (Rust).

use std::env;
use std::path::PathBuf;

use crate::json::Json;
use crate::storage;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const SAMPLE_RATE: u32 = 16_000;
#[allow(dead_code)]
pub const MAIN_TITLE: &str = "مُملي للكمبيوتر — تفريغ صوتي دون إنترنت";

pub const LANG_MODELS: &[(&str, &str)] = &[("ar", "ar.tzf"), ("en", "en-ru-uk.tzf")];

pub const AR_DIALECTS: &[(&str, &str)] = &[
    ("ar", "فصحى (قياسية)"),
    ("ar-EG", "مصري (يفهم الفصحى أيضًا — الأسرع)"),
    ("ar,ar-EG", "فصحى + مصري (تلقائي)"),
    ("ar-Levantine", "شامي"),
    ("ar-Gulf", "خليجي"),
    ("ar-IQ", "عراقي"),
];

pub fn lib_name() -> &'static str {
    if cfg!(windows) {
        "tinyasr.dll"
    } else if cfg!(target_os = "macos") {
        "libtinyasr.dylib"
    } else {
        "libtinyasr.so"
    }
}

pub fn base_dir() -> PathBuf {
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        return dir.to_path_buf();
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn data_dir() -> PathBuf {
    storage::writable_data_dir(&base_dir())
}

pub fn default_threads() -> u32 {
    if let Ok(env_val) = env::var("MUMLI_THREADS")
        && let Ok(n) = env_val.trim().parse::<u32>()
    {
        return n.clamp(1, 16);
    }
    let n = std::thread::available_parallelism()
        .map(|p| p.get() as u32)
        .unwrap_or(2);
    if n <= 3 { n } else { (n / 2).max(2) }
}

pub fn default_low_cpu(speed: &str) -> i32 {
    if let Ok(env_val) = env::var("MUMLI_LOW_CPU")
        && let Ok(n) = env_val.trim().parse::<i32>()
    {
        return n.clamp(0, 2);
    }
    match speed {
        "accurate" => 0,
        "balanced" => 1,
        _ => 2,
    }
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub lang: String,
    pub dialect: String,
    pub mode: String,
    pub speed: String,
    pub hotkey: String,
    pub ptt: bool,
    pub beep: bool,
    pub dark: bool,
    pub start_minimized: bool,
    pub auto_copy_file: bool,
    pub noise_suppress: bool,
    pub overlay_x: i32,
    pub overlay_y: i32,
    pub hotwords: String,
    pub snippets: String,
    pub user_commands: String,
    pub autofix: String,
    pub mic: String,
    pub seen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: "ar".into(),
            dialect: "ar".into(),
            mode: "dictate".into(),
            speed: "fast".into(),
            hotkey: "ctrl+alt+m".into(),
            ptt: false,
            beep: true,
            dark: true,
            start_minimized: false,
            auto_copy_file: false,
            noise_suppress: true,
            overlay_x: -1,
            overlay_y: -1,
            hotwords: String::new(),
            snippets: String::new(),
            user_commands: String::new(),
            autofix: String::new(),
            mic: String::new(),
            seen: false,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let path = data_dir().join("settings.json");
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let Ok(j) = Json::parse(&raw) else {
            return Self::default();
        };
        let mut s = Self::default();
        if let Some(v) = j.get("lang").and_then(Json::as_str)
            && LANG_MODELS.iter().any(|(k, _)| *k == v)
        {
            s.lang = v.to_string();
        }
        if let Some(v) = j.get("dialect").and_then(Json::as_str)
            && AR_DIALECTS.iter().any(|(k, _)| *k == v)
        {
            s.dialect = v.to_string();
        }
        if let Some(v) = j.get("mode").and_then(Json::as_str)
            && matches!(v, "dictate" | "command" | "code")
        {
            s.mode = v.to_string();
        }
        if let Some(v) = j.get("speed").and_then(Json::as_str)
            && matches!(v, "fast" | "balanced" | "accurate")
        {
            s.speed = v.to_string();
        }
        if let Some(v) = j.get("hotkey").and_then(Json::as_str) {
            s.hotkey = v.to_string();
        }
        if let Some(v) = j.get("ptt").and_then(Json::as_bool) {
            s.ptt = v;
        }
        if let Some(v) = j.get("beep").and_then(Json::as_bool) {
            s.beep = v;
        }
        if let Some(v) = j.get("dark").and_then(Json::as_bool) {
            s.dark = v;
        }
        if let Some(v) = j.get("start_minimized").and_then(Json::as_bool) {
            s.start_minimized = v;
        }
        if let Some(v) = j.get("auto_copy_file").and_then(Json::as_bool) {
            s.auto_copy_file = v;
        }
        if let Some(v) = j.get("noise_suppress").and_then(Json::as_bool) {
            s.noise_suppress = v;
        }
        if let Some(v) = j.get("overlay_x").and_then(Json::as_f64) {
            s.overlay_x = v as i32;
        }
        if let Some(v) = j.get("overlay_y").and_then(Json::as_f64) {
            s.overlay_y = v as i32;
        }
        if let Some(v) = j.get("hotwords").and_then(Json::as_str) {
            s.hotwords = v.trim().to_string();
        }
        if let Some(v) = j.get("snippets").and_then(Json::as_str) {
            s.snippets = v.trim().to_string();
        }
        if let Some(v) = j.get("user_commands").and_then(Json::as_str) {
            s.user_commands = v.trim().to_string();
        }
        if let Some(v) = j.get("autofix").and_then(Json::as_str) {
            s.autofix = v.trim().to_string();
        }
        if let Some(v) = j.get("mic").and_then(Json::as_str) {
            s.mic = v.trim().to_string();
        }
        if let Some(v) = j.get("seen").and_then(Json::as_bool) {
            s.seen = v;
        }
        s
    }

    pub fn save_patch(&self) {
        let path = data_dir().join("settings.json");
        let mut obj = std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| Json::parse(&raw).ok())
            .filter(|j| matches!(j, Json::Obj(_)))
            .unwrap_or_else(|| Json::Obj(Vec::new()));
        obj.set_obj("lang", Json::Str(self.lang.clone()));
        obj.set_obj("dialect", Json::Str(self.dialect.clone()));
        obj.set_obj("mode", Json::Str(self.mode.clone()));
        obj.set_obj("speed", Json::Str(self.speed.clone()));
        obj.set_obj("hotkey", Json::Str(self.hotkey.clone()));
        obj.set_obj("ptt", Json::Bool(self.ptt));
        obj.set_obj("beep", Json::Bool(self.beep));
        obj.set_obj("dark", Json::Bool(self.dark));
        obj.set_obj("start_minimized", Json::Bool(self.start_minimized));
        obj.set_obj("auto_copy_file", Json::Bool(self.auto_copy_file));
        obj.set_obj("noise_suppress", Json::Bool(self.noise_suppress));
        obj.set_obj("overlay_x", Json::Num(self.overlay_x as f64));
        obj.set_obj("overlay_y", Json::Num(self.overlay_y as f64));
        obj.set_obj("hotwords", Json::Str(self.hotwords.clone()));
        obj.set_obj("snippets", Json::Str(self.snippets.clone()));
        obj.set_obj("user_commands", Json::Str(self.user_commands.clone()));
        obj.set_obj("autofix", Json::Str(self.autofix.clone()));
        obj.set_obj("mic", Json::Str(self.mic.clone()));
        obj.set_obj("seen", Json::Bool(self.seen));
        let _ = storage::atomic_write_text(&path, &obj.to_json_string(true));
    }
}
