//! دليل الأوامر الشامل ونظام تعديل/تعطيل أي أمر (مدمج أو مخصّص).
//!
//! تُحفظ التعديلات في `command_overrides.json` وتُطبَّق بأولوية قصوى داخل `Router`
//! بحيث يستطيع المستخدم تغيير عبارة أي أمر أو إجراءه أو تعطيله أو إضافة أوامر جديدة
//! مباشرة من واجهة «الدليل» دون تعديل الكود أو فقدانها عند التحديث!

use std::path::Path;

use crate::commands::{self, normalize};
use crate::json::Json;
use crate::storage;
use crate::user_commands::{self, UserCmd};

pub const OVERRIDES_FILENAME: &str = "command_overrides.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOverride {
    pub id: String,
    pub label: Option<String>,
    pub aliases: Vec<String>,
    pub actions: Vec<String>,
    pub disabled: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CommandOverrides {
    pub items: Vec<CommandOverride>,
}

impl CommandOverrides {
    pub fn load(base: &Path) -> Self {
        let path = base.join(OVERRIDES_FILENAME);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let Ok(Json::Arr(arr)) = Json::parse(&raw) else {
            return Self::default();
        };
        let mut items = Vec::new();
        for it in arr {
            let Some(id) = it.get("id").and_then(Json::as_str).map(str::to_string) else {
                continue;
            };
            let label = it.get("label").and_then(Json::as_str).map(str::to_string);
            let aliases = it
                .get("aliases")
                .and_then(|v| match v {
                    Json::Arr(a) => Some(
                        a.iter()
                            .filter_map(Json::as_str)
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect(),
                    ),
                    _ => None,
                })
                .unwrap_or_default();
            let actions = it
                .get("actions")
                .and_then(|v| match v {
                    Json::Arr(a) => Some(
                        a.iter()
                            .filter_map(Json::as_str)
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect(),
                    ),
                    _ => None,
                })
                .unwrap_or_default();
            let disabled = it.get("disabled").and_then(Json::as_bool).unwrap_or(false);
            items.push(CommandOverride {
                id,
                label,
                aliases,
                actions,
                disabled,
            });
        }
        Self { items }
    }

    pub fn save(&self, base: &Path) -> Result<(), String> {
        let path = base.join(OVERRIDES_FILENAME);
        let arr: Vec<Json> = self
            .items
            .iter()
            .map(|o| {
                let mut fields = vec![
                    ("id".into(), Json::Str(o.id.clone())),
                    (
                        "aliases".into(),
                        Json::Arr(o.aliases.iter().cloned().map(Json::Str).collect()),
                    ),
                    (
                        "actions".into(),
                        Json::Arr(o.actions.iter().cloned().map(Json::Str).collect()),
                    ),
                    ("disabled".into(), Json::Bool(o.disabled)),
                ];
                if let Some(ref lbl) = o.label {
                    fields.push(("label".into(), Json::Str(lbl.clone())));
                }
                Json::Obj(fields)
            })
            .collect();
        storage::atomic_write_text(&path, &Json::Arr(arr).to_json_string(true))
            .map_err(|e| e.to_string())
    }

    #[allow(dead_code)]
    pub fn find(&self, id: &str) -> Option<&CommandOverride> {
        self.items.iter().find(|o| o.id == id)
    }

    pub fn upsert(&mut self, ov: CommandOverride) {
        if let Some(existing) = self.items.iter_mut().find(|o| o.id == ov.id) {
            *existing = ov;
        } else {
            self.items.push(ov);
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.items.retain(|o| o.id != id);
    }

    /// هل العبارة الأصلية تنتمي لأمر مدمج تم تعديله أو تعطيله؟
    /// (حتى لا يتنفّذ الإجراء القديم بعد ما يعدّل المستخدم الأمر أو يعطّله!)
    pub fn is_builtin_suppressed(&self, norm_phrase: &str, title: &str) -> bool {
        if norm_phrase.is_empty() {
            return false;
        }
        for ov in &self.items {
            if !ov.id.starts_with("cmd:")
                && !ov.id.starts_with("code:")
                && !ov.id.starts_with("sym:")
                && !ov.id.starts_with("meta:")
                && !ov.id.starts_with("app:")
            {
                continue;
            }
            if let Some(orig) = find_builtin_by_id(&ov.id) {
                if let Some(ref p) = orig.profile {
                    if user_commands::detect_profile(title).map(|x| x.name) != Some(p.as_str()) {
                        continue;
                    }
                }
                if orig.aliases.iter().any(|a| normalize(a) == norm_phrase) {
                    return true;
                }
            }
        }
        false
    }

    /// مطابقة الأوامر المعدَّلة أو الجديدة بأولوية قصوى.
    pub fn match_override(
        &self,
        heard: &str,
        mode: &str,
        title: &str,
        allow_endswith: bool,
    ) -> Option<(String, Vec<String>)> {
        let buf = normalize(heard);
        if buf.is_empty() {
            return None;
        }
        let prof_name = user_commands::detect_profile(title).map(|p| p.name);
        for ov in &self.items {
            if ov.disabled || ov.actions.is_empty() {
                continue;
            }
            if ov.id.starts_with("code:") && mode != "code" {
                continue;
            }
            if let Some(rest) = ov.id.strip_prefix("app:")
                && let Some((p, _)) = rest.split_once(':')
                && prof_name != Some(p)
            {
                continue;
            }
            for alias in &ov.aliases {
                let na = normalize(alias);
                if na.is_empty() {
                    continue;
                }
                if buf == na || (allow_endswith && buf.ends_with(&format!(" {}", na))) {
                    let lbl = ov
                        .label
                        .clone()
                        .unwrap_or_else(|| alias.clone());
                    return Some((lbl, ov.actions.clone()));
                }
            }
        }
        None
    }
}

#[derive(Debug, Clone)]
pub struct CatalogItem {
    pub id: String,
    pub category: &'static str,
    pub profile: Option<String>,
    pub label: String,
    pub aliases: Vec<String>,
    pub actions: Vec<String>,
    #[allow(dead_code)]
    pub builtin: bool,
    pub editable: bool,
    pub overridden: bool,
    pub disabled: bool,
}

pub const CATEGORIES: &[&str] = &[
    "الكل",
    "تحرير",
    "نوافذ",
    "ماوس وأزرار",
    "أوضاع",
    "رموز",
    "كود",
    "برامج",
    "مخصّصة",
];

fn classify_cmd(label: &str, aliases: &[&str], actions: &[&str]) -> &'static str {
    let all = format!(
        "{} {} {}",
        label,
        aliases.join(" "),
        actions.join(" ")
    )
    .to_lowercase();
    if all.contains("نافذ")
        || all.contains("window")
        || all.contains("snap")
        || all.contains("maximize")
        || all.contains("minimize")
        || all.contains("task")
        || all.contains("مهام")
        || all.contains("شاشة")
        || all.contains("سطح المكتب")
        || all.contains("desktop")
        || all.contains("app")
    {
        "نوافذ"
    } else if all.contains("ماوس")
        || all.contains("كليك")
        || all.contains("شبك")
        || all.contains("ارقام")
        || all.contains("ازرار")
        || all.contains("زر")
        || all.contains("click")
        || all.contains("scroll")
        || all.contains("drag")
        || all.contains("grid")
        || all.contains("hint")
        || all.contains("صوت")
        || all.contains("volume")
        || all.contains("mute")
        || all.contains("media")
        || all.contains("تراك")
        || all.contains("لقطة")
        || all.contains("قفل")
    {
        "ماوس وأزرار"
    } else {
        "تحرير"
    }
}

fn find_builtin_by_id(id: &str) -> Option<CatalogItem> {
    let empty = CommandOverrides::default();
    build_catalog(&empty, &[]).into_iter().find(|it| it.id == id)
}

pub fn build_catalog(overrides: &CommandOverrides, custom_cmds: &[UserCmd]) -> Vec<CatalogItem> {
    let mut out = Vec::new();

    // 1. الأوامر المغلقة القابلة للتعديل أولًا (تحرير، نوافذ، تنقل، ميديا)
    for (idx, c) in commands::COMMANDS.iter().enumerate() {
        let key = c.aliases.first().copied().unwrap_or("cmd");
        let id = format!("cmd:{}:{}", idx, normalize(key));
        let cat = classify_cmd(c.label, c.aliases, c.actions);
        out.push(CatalogItem {
            id,
            category: cat,
            profile: None,
            label: c.label.to_string(),
            aliases: c.aliases.iter().map(|s| s.to_string()).collect(),
            actions: c.actions.iter().map(|s| s.to_string()).collect(),
            builtin: true,
            editable: true,
            overridden: false,
            disabled: false,
        });
    }

    // 2. أوامر الأوضاع والتحكم العام
    for m in commands::META {
        let id = format!("meta:{}:{}", m.kind, m.value);
        out.push(CatalogItem {
            id,
            category: "أوضاع",
            profile: None,
            label: m.label.to_string(),
            aliases: m.aliases.iter().map(|s| s.to_string()).collect(),
            actions: vec![format!("[{}:{}]", m.kind, m.value)],
            builtin: true,
            editable: false,
            overridden: false,
            disabled: false,
        });
    }

    // 3. الأوامر الصوتية المدمجة للنظام والماوس والأزرار الذكية
    let builtins_sys: &[(&str, &str, &[&str], &[&str])] = &[
        ("sys:ui_hints", "🔢 أظهر أرقام الأزرار", &["ارقام", "ازرار", "أظهر الأزرار", "روابط", "show numbers", "click hints"], &["[شارات أرقام للأزرار]"]),
        ("sys:ui_click_name", "🖱 اضغط على زر بالاسم", &["اضغط على ...", "اضغط زر ...", "click button ..."], &["[نقر بالاسم في النافذة]"]),
        ("sys:mouse_grid", "🎯 شبكة الماوس 3×3", &["شبكة", "شبكة الماوس", "grid", "mouse grid"], &["[تقريب 1–9 ثم اضغط]"]),
        ("sys:click", "🖱 نقر أيسر / يمين / دبل", &["اضغط", "دوس", "كليك يمين", "دبل كليك", "click", "right click", "double click"], &["[نقر بالماوس الحالي]"]),
        ("sys:drag", "✊ امسك / سيب كليك", &["امسك كليك", "سيب كليك", "hold click", "release click"], &["[سحب وإفلات آمن]"]),
        ("sys:scroll", "↕ تمرير لأعلى / لأسفل", &["انزل", "اطلع", "scroll down", "scroll up"], &["[تمرير عجلة الماوس]"]),
        ("sys:sleep", "🌙 نوم / استيقاظ", &["نام", "اسكت", "اصحى", "sleep", "wake up"], &["[إيقاف مؤقت للاستماع]"]),
        ("sys:help", "❓ مساعدة سياقية", &["مساعدة", "الأوامر", "help"], &["[أوامر البرنامج الحالي]"]),
        ("sys:reload", "🔄 تحديث الأوامر", &["حدث الأوامر", "أعد تحميل الأوامر", "reload commands"], &["[إعادة تحميل الإعدادات]"]),
        ("sys:show_hide", "🪟 إظهار / إخفاء النافذة", &["اظهر النافذة", "اخفي النافذة", "show window", "hide window"], &["[إظهار/إخفاء مُملي]"]),
        ("sys:datetime", "📅 التاريخ والوقت", &["تاريخ النهارده", "الساعة كام", "يوم ايه النهارده", "date", "time"], &["[يكتب التاريخ أو الوقت]"]),
        ("sys:lock", "🔒 قفل الشاشة", &["اقفل الشاشة", "lock screen"], &["[قفل ويندوز بأمان]"]),
    ];
    for &(id, label, aliases, actions) in builtins_sys {
        out.push(CatalogItem {
            id: id.into(),
            category: if id.starts_with("sys:sleep") || id.starts_with("sys:help") || id.starts_with("sys:reload") || id.starts_with("sys:show") {
                "أوضاع"
            } else {
                "ماوس وأزرار"
            },
            profile: None,
            label: label.into(),
            aliases: aliases.iter().map(|s| s.to_string()).collect(),
            actions: actions.iter().map(|s| s.to_string()).collect(),
            builtin: true,
            editable: false,
            overridden: false,
            disabled: false,
        });
    }

    // 4. أوامر الكود
    for (idx, c) in commands::CODE.iter().enumerate() {
        let key = c.aliases.first().copied().unwrap_or("code");
        let id = format!("code:{}:{}", idx, normalize(key));
        out.push(CatalogItem {
            id,
            category: "كود",
            profile: None,
            label: c.label.to_string(),
            aliases: c.aliases.iter().map(|s| s.to_string()).collect(),
            actions: c.actions.iter().map(|s| s.to_string()).collect(),
            builtin: true,
            editable: true,
            overridden: false,
            disabled: false,
        });
    }

    // 5. الرموز وعلامات الترقيم
    for (idx, s) in commands::SYMBOLS.iter().enumerate() {
        let key = s.aliases.first().copied().unwrap_or("sym");
        let id = format!("sym:{}:{}", idx, normalize(key));
        out.push(CatalogItem {
            id,
            category: "رموز",
            profile: None,
            label: s.label.to_string(),
            aliases: s.aliases.iter().map(|a| a.to_string()).collect(),
            actions: s.actions.iter().map(|a| a.to_string()).collect(),
            builtin: true,
            editable: true,
            overridden: false,
            disabled: false,
        });
    }

    // 6. حزم البرامج الذكية الثمانية
    for prof in user_commands::APP_PROFILES {
        for c in prof.cmds {
            let key = c.aliases.first().copied().unwrap_or("app");
            let id = format!("app:{}:{}", prof.name, normalize(key));
            out.push(CatalogItem {
                id,
                category: "برامج",
                profile: Some(prof.name.to_string()),
                label: format!("[{}] {}", prof.name, c.label),
                aliases: c.aliases.iter().map(|s| s.to_string()).collect(),
                actions: c.actions.iter().map(|s| s.to_string()).collect(),
                builtin: true,
                editable: true,
                overridden: false,
                disabled: false,
            });
        }
    }

    // 7. أوامر المستخدم من settings.json و custom.mumli
    for (idx, u) in custom_cmds.iter().enumerate() {
        out.push(CatalogItem {
            id: format!("user:{}:{}", idx, normalize(&u.key)),
            category: "مخصّصة",
            profile: if u.scope.is_empty() { None } else { Some(u.scope.clone()) },
            label: u.key.clone(),
            aliases: vec![u.key.clone()],
            actions: u.actions.clone(),
            builtin: false,
            editable: true,
            overridden: false,
            disabled: false,
        });
    }

    // تطبيق التعديلات (overrides) على العناصر الموجودة + إضافة الجديدة كليًا
    for ov in &overrides.items {
        if let Some(it) = out.iter_mut().find(|x| x.id == ov.id) {
            if let Some(ref lbl) = ov.label
                && !lbl.trim().is_empty()
            {
                it.label = lbl.clone();
            }
            if !ov.aliases.is_empty() {
                it.aliases = ov.aliases.clone();
            }
            if !ov.actions.is_empty() {
                it.actions = ov.actions.clone();
            }
            it.overridden = true;
            it.disabled = ov.disabled;
        } else if ov.id.starts_with("custom:") {
            let label = ov
                .label
                .clone()
                .or_else(|| ov.aliases.first().cloned())
                .unwrap_or_else(|| ov.id.clone());
            out.push(CatalogItem {
                id: ov.id.clone(),
                category: "مخصّصة",
                profile: None,
                label,
                aliases: ov.aliases.clone(),
                actions: ov.actions.clone(),
                builtin: false,
                editable: true,
                overridden: true,
                disabled: ov.disabled,
            });
        }
    }

    out
}

pub fn filter_catalog<'a>(
    items: &'a [CatalogItem],
    category: &str,
    query: &str,
) -> Vec<&'a CatalogItem> {
    let q = normalize(query);
    items
        .iter()
        .filter(|it| category == "الكل" || it.category == category)
        .filter(|it| {
            if q.is_empty() {
                return true;
            }
            normalize(&it.label).contains(&q)
                || it.aliases.iter().any(|a| normalize(a).contains(&q))
                || it.actions.iter().any(|a| a.to_lowercase().contains(&q))
                || it.profile.as_deref().is_some_and(|p| normalize(p).contains(&q))
        })
        .collect()
}

/// تنسيق مختصر لأفعال الأمر لعرضه بوضوح داخل صفّ القائمة.
#[allow(dead_code)]
pub fn format_actions_preview(actions: &[String]) -> String {
    actions.join("  →  ")
}

/// تحليل سطر عبارات مفصولة بفواصل عربية أو إنجليزية.
pub fn parse_alias_list(raw: &str) -> Vec<String> {
    raw.split([',', '،', '\n'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// تحليل سطر أفعال مفصول بـ `|` أو `;;` أو فاصلة.
pub fn parse_action_list(raw: &str) -> Vec<String> {
    let sep_is_pipe = raw.contains('|') || raw.contains(";;");
    let parts: Vec<String> = if sep_is_pipe {
        raw.replace(";;", "|")
            .split('|')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        raw.split([',', '،'])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    };
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_all_groups_and_overrides_work() {
        let mut ov = CommandOverrides::default();
        let all = build_catalog(&ov, &[]);
        assert!(all.len() > 140, "expected full catalog > 140, got {}", all.len());
        assert!(all.iter().any(|c| c.category == "برامج"));
        assert!(all.iter().any(|c| c.category == "رموز"));
        assert!(all.iter().any(|c| c.category == "كود"));
        assert!(all.iter().any(|c| c.id == "sys:ui_hints"));

        let first_cmd = all.iter().find(|c| c.id.starts_with("cmd:")).unwrap().clone();
        ov.upsert(CommandOverride {
            id: first_cmd.id.clone(),
            label: Some("أمر مخصّص".into()),
            aliases: vec!["مسح سحري".into()],
            actions: vec!["@ctrl+z".into()],
            disabled: false,
        });
        assert_eq!(
            ov.match_override("مسح سحري", "dictate", "", false),
            Some(("أمر مخصّص".into(), vec!["@ctrl+z".into()]))
        );
        let orig_alias = first_cmd.aliases[0].clone();
        assert!(ov.is_builtin_suppressed(&normalize(&orig_alias), ""));

        let rebuilt = build_catalog(&ov, &[]);
        let filtered = filter_catalog(&rebuilt, "الكل", "سحري");
        assert_eq!(filtered.len(), 1);
        assert!(filtered[0].overridden);
    }
}
