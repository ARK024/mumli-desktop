//! أوامر المستخدم الخاصة + حزم الأوامر الذكية حسب البرنامج النشط + أمان فتح البرامج/الروابط.

#[cfg(not(windows))]
use std::process::Command;

use crate::commands::{edit_distance, normalize};
use crate::storage::{append_note, expand_placeholders};
use crate::talon_rules::split_actions;
use crate::win32;

const SAFE_APPS: &[(&str, &str)] = &[
    ("notepad", "notepad.exe"),
    ("المفكرة", "notepad.exe"),
    ("مفكرة", "notepad.exe"),
    ("calc", "calc.exe"),
    ("الحاسبة", "calc.exe"),
    ("آلة حاسبة", "calc.exe"),
    ("explorer", "explorer.exe"),
    ("الملفات", "explorer.exe"),
    ("paint", "mspaint.exe"),
    ("الرسام", "mspaint.exe"),
    ("code", "code"),
    ("chrome", "chrome.exe"),
    ("edge", "msedge.exe"),
    ("firefox", "firefox.exe"),
];

const DANGEROUS_EXTS: &[&str] = &[
    ".bat", ".cmd", ".ps1", ".vbs", ".js", ".jse", ".wsf", ".hta", ".msi", ".reg",
];

pub struct AppCmd {
    pub label: &'static str,
    pub aliases: &'static [&'static str],
    pub actions: &'static [&'static str],
}

pub struct AppProfile {
    pub name: &'static str,
    pub keywords: &'static [&'static str],
    pub cmds: &'static [AppCmd],
}

pub const APP_PROFILES: &[AppProfile] = &[
    AppProfile {
        name: "متصفح",
        keywords: &["chrome", "edge", "firefox", "brave", "opera", "كروم", "إيدج", "فايرفوكس"],
        cmds: &[
            AppCmd { label: "🆕 تبويب جديد", aliases: &["تبويب جديد", "افتح تبويب"], actions: &["@ctrl+t"] },
            AppCmd { label: "❎ اقفل التبويب", aliases: &["اقفل التبويب", "إغلاق التبويب", "اقفل تبويب"], actions: &["@ctrl+w"] },
            AppCmd { label: "↩ رجوع للخلف", aliases: &["ارجع صفحة", "صفحة ورا"], actions: &["@alt+left"] },
            AppCmd { label: "↪ صفحة قدام", aliases: &["صفحة قدام", "للامام"], actions: &["@alt+right"] },
            AppCmd { label: "🔄 حدّث الصفحة", aliases: &["حدث الصفحة", "تحديث الصفحة"], actions: &["@f5"] },
            AppCmd { label: "🔍 شريط العنوان", aliases: &["شريط العنوان", "اكتب رابط"], actions: &["@ctrl+l"] },
            AppCmd { label: "↩ رجّع التبويب", aliases: &["رجع التبويب", "افتح التبويب المقفول"], actions: &["@ctrl+shift+t"] },
        ],
    },
    AppProfile {
        name: "جداول",
        keywords: &["excel", "إكسل", "اكسل", "libreoffice calc", "google sheets", "sheets"],
        cmds: &[
            AppCmd { label: "💾 حفظ", aliases: &["احفظ", "احفظ الملف", "حفظ"], actions: &["@ctrl+s"] },
            AppCmd { label: "✏ تعديل الخلية", aliases: &["عدل الخلية", "تعديل الخلية"], actions: &["@f2"] },
            AppCmd { label: "∑ جمع تلقائي", aliases: &["جمع تلقائي", "احسب المجموع"], actions: &["@alt+="] },
            AppCmd { label: "🔽 تصفية", aliases: &["تصفية", "فلتر"], actions: &["@ctrl+shift+l"] },
            AppCmd { label: "🎨 تنسيق الخلايا", aliases: &["تنسيق الخلايا", "نسق الخلية"], actions: &["@ctrl+1"] },
            AppCmd { label: "✓ تدقيق إملائي", aliases: &["تدقيق إملائي"], actions: &["@f7"] },
        ],
    },
    AppProfile {
        name: "عروض",
        keywords: &["powerpoint", "باوربوينت", "libreoffice impress", "impress", "slides"],
        cmds: &[
            AppCmd { label: "➕ شريحة جديدة", aliases: &["شريحة جديدة", "ضيف شريحة"], actions: &["@ctrl+m"] },
            AppCmd { label: "▶ ابدأ العرض", aliases: &["ابدأ العرض", "عرض الشرائح"], actions: &["@f5"] },
            AppCmd { label: "⎋ انهاء العرض", aliases: &["اقفل العرض", "انهاء العرض"], actions: &["@esc"] },
            AppCmd { label: "↔ توسيط", aliases: &["توسيط", "في المنتصف", "محاذاة وسط"], actions: &["@ctrl+e"] },
        ],
    },
    AppProfile {
        name: "مستندات",
        keywords: &["word", "وورد", "docs", "libreoffice", "writer", "notepad", "مفكرة", "المفكرة"],
        cmds: &[
            AppCmd { label: "💾 حفظ", aliases: &["احفظ", "احفظ الملف", "حفظ"], actions: &["@ctrl+s"] },
            AppCmd { label: "B خط عريض", aliases: &["خط عريض", "تخين", "بولد"], actions: &["@ctrl+b"] },
            AppCmd { label: "I خط مائل", aliases: &["خط مائل", "مائل"], actions: &["@ctrl+i"] },
            AppCmd { label: "U تحته خط", aliases: &["تحته خط"], actions: &["@ctrl+u"] },
            AppCmd { label: "↔ توسيط", aliases: &["توسيط", "في المنتصف", "محاذاة وسط", "محاذاة للمنتصف"], actions: &["@ctrl+e"] },
            AppCmd { label: "H1 عنوان رئيسي", aliases: &["عنوان رئيسي", "عنوان واحد"], actions: &["@ctrl+alt+1"] },
            AppCmd { label: "• قائمة نقطية", aliases: &["قائمة نقطية", "نقاط"], actions: &["@ctrl+shift+l"] },
            AppCmd { label: "🖨 طباعة", aliases: &["اطبع", "طباعة"], actions: &["@ctrl+p"] },
        ],
    },
    AppProfile {
        name: "برمجة",
        keywords: &["visual studio code", "vscode", "code", "pycharm", "intellij", "cursor", "sublime"],
        cmds: &[
            AppCmd { label: "💾 حفظ", aliases: &["احفظ", "احفظ الملف", "حفظ"], actions: &["@ctrl+s"] },
            AppCmd { label: "💾 حفظ الكل", aliases: &["احفظ الكل", "حفظ الكل"], actions: &["@ctrl+k", "@s"] },
            AppCmd { label: "💬 تعليق", aliases: &["علق السطر", "تعليق"], actions: &["@ctrl+/"] },
            AppCmd { label: "✨ نسق الكود", aliases: &["نسق الكود", "رتب الكود"], actions: &["@shift+alt+f"] },
            AppCmd { label: "🎯 اذهب للتعريف", aliases: &["اذهب للتعريف", "روح للتعريف"], actions: &["@f12"] },
            AppCmd { label: "▶ شغّل", aliases: &["شغل", "شغل الكود", "ران"], actions: &["@f5"] },
            AppCmd { label: "● نقطة توقف", aliases: &["نقطة توقف"], actions: &["@f9"] },
            AppCmd { label: "⌨ طرفية جديدة", aliases: &["طرفية جديدة", "تيرمينال"], actions: &["@ctrl+shift+`"] },
        ],
    },
];

fn keyword_in_title(kw: &str, title_low: &str) -> bool {
    if kw.is_ascii() && !kw.contains(' ') && kw.len() <= 6 && kw.chars().all(|c| c.is_ascii_alphabetic()) {
        let bytes = title_low.as_bytes();
        let kb = kw.as_bytes();
        let mut start = 0;
        while let Some(pos) = title_low[start..].find(kw) {
            let abs = start + pos;
            let before_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
            let end = abs + kb.len();
            let after_ok = end >= bytes.len() || !bytes[end].is_ascii_alphanumeric();
            if before_ok && after_ok {
                return true;
            }
            start = abs + 1;
        }
        return false;
    }
    title_low.contains(kw)
}

pub fn detect_profile(window_title: &str) -> Option<&'static AppProfile> {
    let t = window_title.to_lowercase();
    if t.is_empty() {
        return None;
    }
    APP_PROFILES
        .iter()
        .find(|p| p.keywords.iter().any(|kw| keyword_in_title(kw, &t)))
}

pub fn match_app_command(
    heard: &str,
    window_title: &str,
    allow_suffix: bool,
) -> Option<(&'static str, &'static str, &'static [&'static str])> {
    let prof = detect_profile(window_title)?;
    let buf = normalize(heard);
    if buf.is_empty() {
        return None;
    }
    for cmd in prof.cmds {
        for alias in cmd.aliases {
            let na = normalize(alias);
            if !na.is_empty() && (buf == na || (allow_suffix && buf.ends_with(&format!(" {}", na)))) {
                return Some((prof.name, cmd.label, cmd.actions));
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct UserCmd {
    pub scope: String,
    pub key: String,
    pub actions: Vec<String>,
}

pub fn parse_user_commands(raw: &str) -> Vec<UserCmd> {
    let mut out = Vec::new();
    let mut scope = String::new();
    for line in raw.lines() {
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        if s.starts_with('[') && s.ends_with(']') && s.len() > 2 {
            scope = s[1..s.len() - 1].trim().to_lowercase();
            continue;
        }
        if let Some((name, rhs)) = s.split_once('=') {
            let nk = normalize(name);
            let acts = split_actions(rhs);
            if !nk.is_empty() && !acts.is_empty() {
                out.push(UserCmd {
                    scope: scope.clone(),
                    key: nk,
                    actions: acts,
                });
            }
        }
    }
    out
}

pub fn match_user_command<'a>(
    heard: &str,
    cmds: &'a [UserCmd],
    allow_suffix: bool,
    window_title: &str,
) -> Option<(&'a str, &'a [String])> {
    if cmds.is_empty() {
        return None;
    }
    let buf = normalize(heard);
    if buf.is_empty() {
        return None;
    }
    let tlow = window_title.to_lowercase();
    for scoped in [true, false] {
        for c in cmds {
            if scoped {
                if c.scope.is_empty() || tlow.is_empty() || !tlow.contains(&c.scope) {
                    continue;
                }
            } else if !c.scope.is_empty() {
                continue;
            }
            if buf == c.key || (allow_suffix && buf.ends_with(&format!(" {}", c.key))) {
                return Some((c.key.as_str(), &c.actions));
            }
            if buf.split_whitespace().count() >= 2
                && buf.chars().count() >= 8
                && c.key.split_whitespace().count() >= 2
                && c.key.chars().count() >= 8
                && edit_distance(&buf, &c.key) == 1
            {
                return Some((c.key.as_str(), &c.actions));
            }
        }
    }
    None
}

pub fn open_url(url: &str) -> bool {
    let u = url.trim();
    if !(u.starts_with("https://") || u.starts_with("http://")) {
        eprintln!("[user-cmd] رابط مرفوض (مسموح http/https فقط): {:?}", u);
        return false;
    }
    #[cfg(windows)]
    {
        return win32::shell_open(u);
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open").arg(u).spawn().is_ok()
    }
}

pub fn open_app(spec: &str) -> bool {
    let key = spec.trim().to_lowercase();
    if key.is_empty() {
        return false;
    }
    let target = if let Some((_, exe)) = SAFE_APPS.iter().find(|(k, _)| *k == key) {
        *exe
    } else {
        let allow = std::env::var("MUMLI_ALLOW_CUSTOM_APPS").as_deref() == Ok("1");
        let raw = spec.trim();
        if !allow {
            eprintln!("[user-cmd] تم رفض برنامج غير مدرج في القائمة الآمنة: {:?}", raw);
            return false;
        }
        let low = raw.to_lowercase();
        if DANGEROUS_EXTS.iter().any(|ext| low.ends_with(ext)) || raw.contains("://") {
            eprintln!("[user-cmd] تم رفض امتداد/مسار غير آمن: {:?}", raw);
            return false;
        }
        raw
    };
    #[cfg(windows)]
    {
        return win32::shell_open(target);
    }
    #[cfg(not(windows))]
    {
        let _ = win32::supported();
        Command::new(target).spawn().is_ok()
    }
}

pub fn execute_user_actions(
    actions: &[String],
    mut write_fn: Option<&mut dyn FnMut(&str)>,
    notes_dir: &std::path::Path,
) -> bool {
    let mut ok = true;
    for act in actions {
        let expanded = expand_placeholders(act, None);
        let low = expanded.to_lowercase();
        if let Some(url) = expanded.get(4..).filter(|_| low.starts_with("url:")) {
            if !open_url(url) {
                ok = false;
            }
        } else if let Some(app) = expanded.get(4..).filter(|_| low.starts_with("app:")) {
            if !open_app(app) {
                ok = false;
            }
        } else if low.starts_with("sleep:") || low.starts_with("wait:") {
            if let Some((_, v)) = expanded.split_once(':')
                && let Ok(secs) = v.trim().parse::<f64>()
            {
                std::thread::sleep(std::time::Duration::from_secs_f64(secs.clamp(0.0, 2.0)));
            } else {
                ok = false;
            }
        } else if let Some(note) = expanded.get(5..).filter(|_| low.starts_with("note:")) {
            if append_note(notes_dir, note).is_none() {
                ok = false;
            }
        } else if let Some(spec) = expanded.strip_prefix('@') {
            let keys: Vec<String> = spec
                .split('+')
                .filter(|k| !k.is_empty())
                .map(|k| k.to_string())
                .collect();
            if !win32::send_chord(&keys) {
                ok = false;
            }
        } else if let Some(f) = write_fn.as_deref_mut() {
            f(&expanded);
        } else if !win32::type_text(&expanded) {
            ok = false;
        }
    }
    ok
}
