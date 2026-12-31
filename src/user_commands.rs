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
    ("terminal", "wt.exe"),
    ("الطرفية", "wt.exe"),
    ("cmd", "cmd.exe"),
    ("code", "code"),
    ("كود", "code"),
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
            AppCmd { label: "🆕 تبويب جديد", aliases: &["تبويب جديد", "افتح تبويب", "new tab"], actions: &["@ctrl+t"] },
            AppCmd { label: "🕵 تبويب خفي", aliases: &["تبويب خفي", "تصفح خفي", "incognito", "private tab"], actions: &["@ctrl+shift+n"] },
            AppCmd { label: "❎ اقفل التبويب", aliases: &["اقفل التبويب", "إغلاق التبويب", "اقفل تبويب", "close tab"], actions: &["@ctrl+w"] },
            AppCmd { label: "↩ رجّع التبويب", aliases: &["رجع التبويب", "افتح التبويب المقفول", "reopen tab"], actions: &["@ctrl+shift+t"] },
            AppCmd { label: "➡ التبويب التالي", aliases: &["التبويب اللي بعده", "التبويب التالي", "next tab"], actions: &["@ctrl+tab"] },
            AppCmd { label: "⬅ التبويب السابق", aliases: &["التبويب اللي قبله", "التبويب السابق", "prev tab", "previous tab"], actions: &["@ctrl+shift+tab"] },
            AppCmd { label: "⇥ آخر تبويب", aliases: &["اخر تبويب", "last tab"], actions: &["@ctrl+9"] },
            AppCmd { label: "↩ رجوع للخلف", aliases: &["ارجع صفحة", "صفحة ورا", "go back"], actions: &["@alt+left"] },
            AppCmd { label: "↪ صفحة قدام", aliases: &["صفحة قدام", "للامام", "go forward"], actions: &["@alt+right"] },
            AppCmd { label: "🔄 حدّث الصفحة", aliases: &["حدث الصفحة", "تحديث الصفحة", "refresh page", "reload"], actions: &["@f5"] },
            AppCmd { label: "🔍 شريط العنوان", aliases: &["شريط العنوان", "اكتب رابط", "address bar", "go address"], actions: &["@ctrl+l"] },
            AppCmd { label: "⭐ المفضلة", aliases: &["المفضلة", "احفظ الصفحة", "bookmark"], actions: &["@ctrl+d"] },
            AppCmd { label: "⬇ التنزيلات", aliases: &["التنزيلات", "downloads"], actions: &["@ctrl+j"] },
            AppCmd { label: "🕘 السجل", aliases: &["السجل", "الهستوري", "history"], actions: &["@ctrl+h"] },
            AppCmd { label: "⛶ ملء الشاشة", aliases: &["ملء الشاشة", "فول سكرين", "full screen", "fullscreen"], actions: &["@f11"] },
        ],
    },
    AppProfile {
        name: "محادثة",
        keywords: &["whatsapp", "telegram", "discord", "teams", "slack", "واتساب", "تليجرام", "ديسكورد"],
        cmds: &[
            AppCmd { label: "📨 إرسال", aliases: &["ابعت", "ارسل", "send message"], actions: &["@enter"] },
            AppCmd { label: "⏎ سطر بدون إرسال", aliases: &["سطر بدون ارسال", "سطر جديد بدون ارسال", "soft line"], actions: &["@shift+enter"] },
            AppCmd { label: "🔍 بحث في الشات", aliases: &["ابحث في الشات", "بحث في المحادثة", "search chat"], actions: &["@ctrl+f"] },
            AppCmd { label: "😊 إيموجي", aliases: &["حط ايموجي", "ايموجي", "emoji"], actions: &["@win+."] },
        ],
    },
    AppProfile {
        name: "ملفات",
        keywords: &["file explorer", "مستكشف الملفات", "this pc", "هذا الكمبيوتر", "explorer"],
        cmds: &[
            AppCmd { label: "📁 مجلد جديد", aliases: &["مجلد جديد", "فولدر جديد", "new folder"], actions: &["@ctrl+shift+n"] },
            AppCmd { label: "✏ إعادة تسمية", aliases: &["غير الاسم", "اعد التسمية", "rename"], actions: &["@f2"] },
            AppCmd { label: "🗑 حذف الملف", aliases: &["حذف الملف", "امسح الملف", "delete file"], actions: &["@delete"] },
            AppCmd { label: "ℹ خصائص الملف", aliases: &["خصائص الملف", "الخصائص", "properties"], actions: &["@alt+enter"] },
            AppCmd { label: "📍 مسار المجلد", aliases: &["مسار المجلد", "شريط المسار", "path bar"], actions: &["@alt+d"] },
            AppCmd { label: "🔄 تحديث المجلد", aliases: &["تحديث المجلد", "حدث المجلد", "refresh folder"], actions: &["@f5"] },
        ],
    },
    AppProfile {
        name: "PDF",
        keywords: &["acrobat", "sumatrapdf", "foxit", ".pdf"],
        cmds: &[
            AppCmd { label: "⬇ صفحة تالية", aliases: &["صفحة تالية", "الصفحة التالية", "next page"], actions: &["@pgdn"] },
            AppCmd { label: "⬆ صفحة سابقة", aliases: &["صفحة سابقة", "الصفحة السابقة", "prev page"], actions: &["@pgup"] },
            AppCmd { label: "🔎 تكبير", aliases: &["كبر الصفحة", "zoom in"], actions: &["@ctrl+plus"] },
            AppCmd { label: "🔎 تصغير", aliases: &["صغر الصفحة", "zoom out"], actions: &["@ctrl+minus"] },
            AppCmd { label: "⤢ ملاءمة الصفحة", aliases: &["ملاءمة الصفحة", "fit page"], actions: &["@ctrl+0"] },
            AppCmd { label: "🔍 بحث", aliases: &["ابحث", "find"], actions: &["@ctrl+f"] },
            AppCmd { label: "🖨 طباعة", aliases: &["اطبع", "print"], actions: &["@ctrl+p"] },
        ],
    },
    AppProfile {
        name: "جداول",
        keywords: &["excel", "إكسل", "اكسل", "libreoffice calc", "google sheets", "sheets"],
        cmds: &[
            AppCmd { label: "💾 حفظ", aliases: &["احفظ", "احفظ الملف", "حفظ", "save"], actions: &["@ctrl+s"] },
            AppCmd { label: "✏ تعديل الخلية", aliases: &["عدل الخلية", "تعديل الخلية", "edit cell"], actions: &["@f2"] },
            AppCmd { label: "∑ جمع تلقائي", aliases: &["جمع تلقائي", "احسب المجموع", "auto sum"], actions: &["@alt+="] },
            AppCmd { label: "🔽 تصفية", aliases: &["تصفية", "فلتر", "toggle filter"], actions: &["@ctrl+shift+l"] },
            AppCmd { label: "🎨 تنسيق الخلايا", aliases: &["تنسيق الخلايا", "نسق الخلية", "format cells"], actions: &["@ctrl+1"] },
            AppCmd { label: "➡ الشيت التالي", aliases: &["الشيت اللي بعده", "شيت تالي", "next sheet"], actions: &["@ctrl+pgdn"] },
            AppCmd { label: "⬅ الشيت السابق", aliases: &["الشيت اللي قبله", "شيت سابق", "prev sheet"], actions: &["@ctrl+pgup"] },
            AppCmd { label: "⌫ مسح الخلية", aliases: &["امسح الخلية", "clear cell"], actions: &["@delete"] },
            AppCmd { label: "✓ تدقيق إملائي", aliases: &["تدقيق إملائي", "spell check"], actions: &["@f7"] },
        ],
    },
    AppProfile {
        name: "عروض",
        keywords: &["powerpoint", "باوربوينت", "libreoffice impress", "impress", "slides"],
        cmds: &[
            AppCmd { label: "➕ شريحة جديدة", aliases: &["شريحة جديدة", "ضيف شريحة", "new slide"], actions: &["@ctrl+m"] },
            AppCmd { label: "▶ ابدأ العرض", aliases: &["ابدأ العرض", "عرض الشرائح", "start show"], actions: &["@f5"] },
            AppCmd { label: "⎋ انهاء العرض", aliases: &["اقفل العرض", "انهاء العرض", "end show"], actions: &["@esc"] },
            AppCmd { label: "↔ توسيط", aliases: &["توسيط", "في المنتصف", "محاذاة وسط", "align center"], actions: &["@ctrl+e"] },
        ],
    },
    AppProfile {
        name: "مستندات",
        keywords: &["word", "وورد", "docs", "libreoffice", "writer", "notepad", "مفكرة", "المفكرة"],
        cmds: &[
            AppCmd { label: "💾 حفظ", aliases: &["احفظ", "احفظ الملف", "حفظ", "save"], actions: &["@ctrl+s"] },
            AppCmd { label: "B خط عريض", aliases: &["خط عريض", "تخين", "بولد", "bold"], actions: &["@ctrl+b"] },
            AppCmd { label: "I خط مائل", aliases: &["خط مائل", "مائل", "italic"], actions: &["@ctrl+i"] },
            AppCmd { label: "U تحته خط", aliases: &["تحته خط", "underline"], actions: &["@ctrl+u"] },
            AppCmd { label: "↔ توسيط", aliases: &["توسيط", "في المنتصف", "محاذاة وسط", "محاذاة للمنتصف", "align center"], actions: &["@ctrl+e"] },
            AppCmd { label: "➡ محاذاة يمين", aliases: &["محاذاة يمين", "على اليمين", "align right"], actions: &["@ctrl+r"] },
            AppCmd { label: "⬅ محاذاة يسار", aliases: &["محاذاة يسار", "على اليسار", "align left"], actions: &["@ctrl+l"] },
            AppCmd { label: "☰ ضبط النص", aliases: &["ضبط النص", "محاذاة كاملة", "justify"], actions: &["@ctrl+j"] },
            AppCmd { label: "H1 عنوان رئيسي", aliases: &["عنوان رئيسي", "عنوان واحد", "heading one"], actions: &["@ctrl+alt+1"] },
            AppCmd { label: "• قائمة نقطية", aliases: &["قائمة نقطية", "نقاط", "bullet list"], actions: &["@ctrl+shift+l"] },
            AppCmd { label: "🖨 طباعة", aliases: &["اطبع", "طباعة", "print"], actions: &["@ctrl+p"] },
        ],
    },
    AppProfile {
        name: "برمجة",
        keywords: &["visual studio code", "vscode", "code", "pycharm", "intellij", "cursor", "sublime"],
        cmds: &[
            AppCmd { label: "💾 حفظ", aliases: &["احفظ", "احفظ الملف", "حفظ", "save"], actions: &["@ctrl+s"] },
            AppCmd { label: "💾 حفظ الكل", aliases: &["احفظ الكل", "حفظ الكل", "save all"], actions: &["@ctrl+k", "@s"] },
            AppCmd { label: "⚡ لوحة الأوامر", aliases: &["لوحة الأوامر", "command palette"], actions: &["@ctrl+shift+p"] },
            AppCmd { label: "📂 دور على ملف", aliases: &["دور على ملف", "quick open", "find file"], actions: &["@ctrl+p"] },
            AppCmd { label: "🔎 بحث في المشروع", aliases: &["ابحث في المشروع", "search project"], actions: &["@ctrl+shift+f"] },
            AppCmd { label: "◧ الشريط الجانبي", aliases: &["الشريط الجانبي", "toggle sidebar"], actions: &["@ctrl+b"] },
            AppCmd { label: "💬 تعليق", aliases: &["علق السطر", "تعليق", "comment"], actions: &["@ctrl+/"] },
            AppCmd { label: "✨ نسق الكود", aliases: &["نسق الكود", "رتب الكود", "format code"], actions: &["@shift+alt+f"] },
            AppCmd { label: "⧉ كرر السطر", aliases: &["كرر السطر", "duplicate line"], actions: &["@shift+alt+down"] },
            AppCmd { label: "⬆ نقل السطر فوق", aliases: &["انقل السطر فوق", "move line up"], actions: &["@alt+up"] },
            AppCmd { label: "⬇ نقل السطر تحت", aliases: &["انقل السطر تحت", "move line down"], actions: &["@alt+down"] },
            AppCmd { label: "🎯 التكرار التالي", aliases: &["حدد التكرار الجاي", "next match"], actions: &["@ctrl+d"] },
            AppCmd { label: "◫ اقسم الشاشة", aliases: &["اقسم الشاشة", "split editor"], actions: &["@ctrl+\\"] },
            AppCmd { label: "🎯 اذهب للتعريف", aliases: &["اذهب للتعريف", "روح للتعريف", "go definition"], actions: &["@f12"] },
            AppCmd { label: "▶ شغّل", aliases: &["شغل", "شغل الكود", "ران", "run"], actions: &["@f5"] },
            AppCmd { label: "● نقطة توقف", aliases: &["نقطة توقف", "breakpoint"], actions: &["@f9"] },
            AppCmd { label: "⌨ طرفية جديدة", aliases: &["طرفية جديدة", "تيرمينال", "new terminal"], actions: &["@ctrl+shift+`"] },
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
        let clip = if act.contains("{clipboard}") {
            win32::clipboard_get_text()
        } else {
            None
        };
        let expanded = expand_placeholders(act, clip.as_deref());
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
