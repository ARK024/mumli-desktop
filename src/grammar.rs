//! محرّك قواعد أوامر ديناميكي (أرقام · تكرار · سلاسل · تهجئة عربية وNATO).
//! يطبّع أسماء الحروف العربية تلقائيًا (إصلاح خلل `باء`/`تاء`/`ياء` من الجذر).

use crate::commands::{self, normalize};

pub const MAX_REPEAT: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrammarKind {
    Chord,
    RepeatLast,
    Spell,
    Scroll,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrammarAction {
    pub kind: GrammarKind,
    pub label: String,
    pub keys: Vec<String>,
    pub count: usize,
    pub text: String,
}

fn arabic_indic_to_ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '٠' => '0',
            '١' => '1',
            '٢' => '2',
            '٣' => '3',
            '٤' => '4',
            '٥' => '5',
            '٦' => '6',
            '٧' => '7',
            '٨' => '8',
            '٩' => '9',
            other => other,
        })
        .collect()
}

pub fn parse_number(token: &str) -> Option<usize> {
    let t = arabic_indic_to_ascii(token.trim());
    if t.is_empty() {
        return None;
    }
    if t.chars().all(|c| c.is_ascii_digit()) {
        let n = t.parse::<usize>().ok()?;
        return if n >= 1 { Some(n.clamp(1, MAX_REPEAT)) } else { None };
    }
    match t.as_str() {
        "واحد" | "واحده" | "مره" | "one" | "once" => Some(1),
        "اثنين" | "اتنين" | "اثنان" | "مرتين" | "two" | "twice" => Some(2),
        "ثلاثه" | "تلاته" | "ثلاث" | "تلات" | "three" => Some(3),
        "اربعه" | "اربع" | "four" => Some(4),
        "خمسه" | "خمس" | "five" => Some(5),
        "سته" | "ست" | "six" => Some(6),
        "سبعه" | "سبع" | "seven" => Some(7),
        "ثمانيه" | "تمانيه" | "ثماني" | "تماني" | "eight" => Some(8),
        "تسعه" | "تسع" | "nine" => Some(9),
        "عشره" | "عشر" | "ten" => Some(10),
        _ => None,
    }
}

/// كل أسماء الحروف العربية بعد التطبيع (بلا همزة) + إنجليزي NATO.
pub fn match_spell_letter(norm: &str) -> Option<String> {
    let rest = norm
        .strip_prefix("حرف ")
        .or_else(|| norm.strip_prefix("letter "))
        .or_else(|| norm.strip_prefix("spell "))?
        .trim();
    let ch = match rest {
        "الف" => "ا",
        "همزه" => "أ",
        "با" | "باء" => "ب",
        "تا" | "تاء" => "ت",
        "ثا" | "ثاء" => "ث",
        "جيم" => "ج",
        "حا" | "حاء" => "ح",
        "خا" | "خاء" => "خ",
        "دال" => "د",
        "ذال" => "ذ",
        "را" | "راء" => "ر",
        "زاي" | "زين" => "ز",
        "سين" => "س",
        "شين" => "ش",
        "صاد" => "ص",
        "ضاد" => "ض",
        "طا" | "طاء" => "ط",
        "ظا" | "ظاء" => "ظ",
        "عين" => "ع",
        "غين" => "غ",
        "فا" | "فاء" => "ف",
        "قاف" => "ق",
        "كاف" => "ك",
        "لام" => "ل",
        "ميم" => "م",
        "نون" => "ن",
        "ها" | "هاء" => "ه",
        "واو" => "و",
        "يا" | "ياء" => "ي",
        "alpha" => "a",
        "bravo" => "b",
        "charlie" => "c",
        "delta" => "d",
        "echo" => "e",
        "foxtrot" => "f",
        "golf" => "g",
        "hotel" => "h",
        "india" => "i",
        "juliet" => "j",
        "kilo" => "k",
        "lima" => "l",
        "mike" => "m",
        "november" => "n",
        "oscar" => "o",
        "papa" => "p",
        "quebec" => "q",
        "romeo" => "r",
        "sierra" => "s",
        "tango" => "t",
        "uniform" => "u",
        "victor" => "v",
        "whiskey" => "w",
        "xray" | "x ray" => "x",
        "yankee" => "y",
        "zulu" => "z",
        s if s.chars().count() == 1 && s.chars().next().is_some_and(char::is_alphabetic) => s,
        _ => return None,
    };
    Some(ch.to_string())
}

struct Rule<'a> {
    phrases: &'a [&'a str],
    label: &'a str,
    kind: GrammarKind,
    keys: &'a [&'a str],
}

const RULES: &[Rule<'static>] = &[
    Rule {
        phrases: &["امسح كلمات", "امسح كلمه", "احذف كلمات", "احذف كلمه", "امسح اخر كلمات", "امسح اخر كلمه", "delete words", "delete word", "chuck words", "chuck word"],
        label: "⌫ مسح {n} كلمة",
        kind: GrammarKind::Chord,
        keys: &["ctrl", "backspace"],
    },
    Rule {
        phrases: &["امسح حروف", "امسح حرف", "احذف حروف", "احذف حرف", "امسح احرف", "delete chars", "backspace", "junk"],
        label: "⌫ مسح {n} حرف",
        kind: GrammarKind::Chord,
        keys: &["backspace"],
    },
    Rule {
        phrases: &["امسح سطور", "امسح سطر", "احذف سطور", "احذف سطر", "delete lines", "delete line", "chuck lines", "clear lines"],
        label: "⌫ مسح {n} سطر",
        kind: GrammarKind::Chord,
        keys: &["ctrl", "shift", "k"],
    },
    Rule {
        phrases: &["حدد كلمات يمين", "حدد كلمه يمين", "extend words right", "select words right"],
        label: "⬚ تحديد {n} كلمة يمين",
        kind: GrammarKind::Chord,
        keys: &["ctrl", "shift", "right"],
    },
    Rule {
        phrases: &["حدد كلمات يسار", "حدد كلمه يسار", "حدد كلمات", "حدد كلمه", "extend words left", "select words left", "select words"],
        label: "⬚ تحديد {n} كلمة",
        kind: GrammarKind::Chord,
        keys: &["ctrl", "shift", "left"],
    },
    Rule {
        phrases: &["حدد حروف يمين", "extend chars right", "select chars right"],
        label: "⬚ تحديد {n} حرف يمين",
        kind: GrammarKind::Chord,
        keys: &["shift", "right"],
    },
    Rule {
        phrases: &["حدد حروف يسار", "حدد حروف", "extend chars left", "select chars left", "select chars"],
        label: "⬚ تحديد {n} حرف",
        kind: GrammarKind::Chord,
        keys: &["shift", "left"],
    },
    Rule {
        phrases: &["انزل سطور", "انزل سطر", "سطر جديد", "سطور جديده", "سطور", "new lines", "new line", "enter", "lines", "slap"],
        label: "⏎ {n} سطر جديد",
        kind: GrammarKind::Chord,
        keys: &["enter"],
    },
    Rule {
        phrases: &["مسافات", "مسافه", "spaces", "space"],
        label: "␣ {n} مسافة",
        kind: GrammarKind::Chord,
        keys: &["space"],
    },
    Rule {
        phrases: &["تراجع مرات", "تراجع مره", "تراجع", "undo times", "undo"],
        label: "↩ تراجع {n}×",
        kind: GrammarKind::Chord,
        keys: &["ctrl", "z"],
    },
    Rule {
        phrases: &["اعد مرات", "اعاده مرات", "اعد", "اعاده", "redo times", "redo"],
        label: "↪ إعادة {n}×",
        kind: GrammarKind::Chord,
        keys: &["ctrl", "y"],
    },
    Rule {
        phrases: &["كلمات يمين", "كلمه يمين", "يمين كلمات", "word right", "words right"],
        label: "➡ {n} كلمة يمين",
        kind: GrammarKind::Chord,
        keys: &["ctrl", "right"],
    },
    Rule {
        phrases: &["كلمات يسار", "كلمه يسار", "يسار كلمات", "word left", "words left"],
        label: "⬅ {n} كلمة يسار",
        kind: GrammarKind::Chord,
        keys: &["ctrl", "left"],
    },
    Rule {
        phrases: &["انزل", "اسفل", "تحت", "arrow down", "down", "go down"],
        label: "⬇ نزول {n}×",
        kind: GrammarKind::Chord,
        keys: &["down"],
    },
    Rule {
        phrases: &["اطلع", "اعلي", "فوق", "arrow up", "up", "go up"],
        label: "⬆ صعود {n}×",
        kind: GrammarKind::Chord,
        keys: &["up"],
    },
    Rule {
        phrases: &["صفحه تحت", "صفحات تحت", "page down"],
        label: "⇟ {n} صفحة تحت",
        kind: GrammarKind::Chord,
        keys: &["pgdn"],
    },
    Rule {
        phrases: &["صفحه فوق", "صفحات فوق", "page up"],
        label: "⇞ {n} صفحة فوق",
        kind: GrammarKind::Chord,
        keys: &["pgup"],
    },
    Rule {
        phrases: &["علي الصوت", "ارفع الصوت", "زود الصوت", "volume up"],
        label: "🔊 رفع الصوت {n}×",
        kind: GrammarKind::Chord,
        keys: &["volup"],
    },
    Rule {
        phrases: &["وطي الصوت", "خفض الصوت", "نزل الصوت", "volume down"],
        label: "🔉 خفض الصوت {n}×",
        kind: GrammarKind::Chord,
        keys: &["voldown"],
    },
    Rule {
        phrases: &["تاني", "كرر", "كرر الامر", "عيد الامر", "مرات", "repeat", "repeat times"],
        label: "↻ تكرار {n}×",
        kind: GrammarKind::RepeatLast,
        keys: &[],
    },
    Rule {
        phrases: &["اسكرول تحت", "نزل الصفحه", "scroll down"],
        label: "⬇ تمرير لأسفل {n}×",
        kind: GrammarKind::Scroll,
        keys: &["down"],
    },
    Rule {
        phrases: &["اسكرول فوق", "طلع الصفحه", "scroll up"],
        label: "⬆ تمرير لأعلى {n}×",
        kind: GrammarKind::Scroll,
        keys: &["up"],
    },
];

pub fn match_grammar(heard: &str) -> Option<GrammarAction> {
    let norm = arabic_indic_to_ascii(&normalize(heard));
    if norm.is_empty() {
        return None;
    }
    if let Some(letter) = match_spell_letter(&norm) {
        return Some(GrammarAction {
            kind: GrammarKind::Spell,
            label: format!("🔤 {}", letter),
            keys: Vec::new(),
            count: 1,
            text: letter,
        });
    }

    let dual = match norm.as_str() {
        "امسح كلمتين" | "احذف كلمتين" => Some(("⌫ مسح 2 كلمة", &["ctrl", "backspace"][..], 2)),
        "امسح حرفين" => Some(("⌫ مسح 2 حرف", &["backspace"][..], 2)),
        "سطرين" => Some(("⏎ 2 سطر جديد", &["enter"][..], 2)),
        "تراجع مرتين" => Some(("↩ تراجع 2×", &["ctrl", "z"][..], 2)),
        "كلمتين يمين" => Some(("➡ 2 كلمة يمين", &["ctrl", "right"][..], 2)),
        "كلمتين يسار" => Some(("⬅ 2 كلمة يسار", &["ctrl", "left"][..], 2)),
        _ => None,
    };
    if let Some((label, keys, count)) = dual {
        return Some(GrammarAction {
            kind: GrammarKind::Chord,
            label: label.to_string(),
            keys: keys.iter().map(|s| s.to_string()).collect(),
            count,
            text: String::new(),
        });
    }

    for pref in ["تبويب رقم ", "افتح تبويب رقم ", "تبويب ", "tab "] {
        if let Some(tail) = norm.strip_prefix(pref)
            && let Some(n) = parse_number(tail.trim())
            && (1..=9).contains(&n)
        {
            return Some(GrammarAction {
                kind: GrammarKind::Chord,
                label: format!("⧉ تبويب {}", n),
                keys: vec!["ctrl".into(), n.to_string()],
                count: 1,
                text: String::new(),
            });
        }
    }

    let tokens: Vec<&str> = norm.split_whitespace().collect();
    if tokens.len() < 2 {
        return None;
    }
    let mut found: Option<(usize, Vec<&str>)> = None;
    for (i, tok) in tokens.iter().enumerate() {
        if let Some(n) = parse_number(tok) {
            let rest: Vec<&str> = tokens
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, t)| *t)
                .collect();
            found = Some((n, rest));
            break;
        }
    }
    let (count, rest) = found?;
    if rest.is_empty() {
        return None;
    }
    let cand_full = rest.join(" ");
    let cand_clean: String = rest
        .iter()
        .copied()
        .filter(|t| !matches!(*t, "مرات" | "مره" | "times" | "time"))
        .collect::<Vec<_>>()
        .join(" ");

    for rule in RULES {
        if rule.phrases.contains(&cand_full.as_str())
            || (!cand_clean.is_empty() && rule.phrases.contains(&cand_clean.as_str()))
        {
            return Some(GrammarAction {
                kind: rule.kind.clone(),
                label: rule.label.replace("{n}", &count.to_string()),
                keys: rule.keys.iter().map(|s| s.to_string()).collect(),
                count,
                text: String::new(),
            });
        }
    }
    None
}

pub fn resolve_chain(heard: &str) -> Option<Vec<GrammarAction>> {
    let norm = arabic_indic_to_ascii(&normalize(heard));
    let parts: Vec<String> = split_by_chain(&norm);
    if parts.len() < 2 || parts.len() > 6 {
        return None;
    }
    let mut actions = Vec::with_capacity(parts.len());
    for part in parts {
        if let Some(a) = match_grammar(&part).or_else(|| parse_free_chord(&part)) {
            actions.push(a);
            continue;
        }
        if let Some((label, raw)) =
            commands::match_symbol(&part).or_else(|| commands::match_cmd(&part, "command"))
            && raw.len() == 1
            && let Some(spec) = raw[0].strip_prefix('@')
        {
            actions.push(GrammarAction {
                kind: GrammarKind::Chord,
                label: label.to_string(),
                keys: spec.split('+').map(|s| s.to_string()).collect(),
                count: 1,
                text: String::new(),
            });
            continue;
        }
        return None;
    }
    Some(actions)
}

/// نطق أي اختصار كيبورد حر بالعربية أو الإنجليزية بأسلوب Talon:
/// مثل: «كنترول شيفت تي» · «control shift t» · «آلت إف 4» · «ويندوز دي».
/// يتطلّب على الأقل مُعدّلًا واحدًا (ctrl/alt/shift/win) + مفتاحًا صالحًا لمنع التعارض مع الكلام العادي.
pub fn parse_free_chord(heard: &str) -> Option<GrammarAction> {
    let norm = arabic_indic_to_ascii(&normalize(heard));
    let norm = norm
        .strip_prefix("اضغط ")
        .or_else(|| norm.strip_prefix("دوس "))
        .or_else(|| norm.strip_prefix("press "))
        .or_else(|| norm.strip_prefix("key "))
        .unwrap_or(&norm);
    let tokens: Vec<&str> = norm.split_whitespace().collect();
    if tokens.len() < 2 || tokens.len() > 5 {
        return None;
    }
    let mut mods: Vec<String> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let m = match tokens[i] {
            "كنترول" | "كونترول" | "control" | "ctrl" => Some("ctrl"),
            "الت" | "آلت" | "alt" | "option" => Some("alt"),
            "شيفت" | "شيف" | "shift" => Some("shift"),
            "ويندوز" | "ويندو" | "سوبر" | "super" | "win" | "windows" => Some("win"),
            _ => None,
        };
        if let Some(mod_key) = m {
            if !mods.iter().any(|x| x == mod_key) {
                mods.push(mod_key.to_string());
            }
            i += 1;
        } else {
            break;
        }
    }
    if mods.is_empty() || i >= tokens.len() {
        return None;
    }
    let rest = tokens[i..].join(" ");
    let key = parse_key_name(&rest)?;
    let mut keys = mods;
    keys.push(key);
    let label = format!("⌨ {}", keys.join("+"));
    Some(GrammarAction {
        kind: GrammarKind::Chord,
        label,
        keys,
        count: 1,
        text: String::new(),
    })
}

fn parse_key_name(s: &str) -> Option<String> {
    let trimmed = s.trim();
    if let Some(tail) = trimmed
        .strip_prefix("اف ")
        .or_else(|| trimmed.strip_prefix("ف "))
        .or_else(|| trimmed.strip_prefix("f "))
        && let Some(n) = parse_number(tail)
        && (1..=12).contains(&n)
    {
        return Some(format!("f{}", n));
    }
    if let Some(tail) = trimmed.strip_prefix('f')
        && tail.chars().all(|c| c.is_ascii_digit())
        && let Ok(n) = tail.parse::<usize>()
        && (1..=12).contains(&n)
    {
        return Some(format!("f{}", n));
    }
    let mapped = match trimmed {
        "انتر" | "enter" | "slap" | "ادخل" => "enter",
        "اسبيس" | "سبيس" | "مسافه" | "space" => "space",
        "تاب" | "tab" => "tab",
        "اسكيب" | "سكيب" | "esc" | "escape" => "esc",
        "ديليت" | "del" | "delete" => "delete",
        "باك" | "باكسبيس" | "باك سبيس" | "backspace" | "junk" => "backspace",
        "هوم" | "home" => "home",
        "اند" | "end" => "end",
        "يمين" | "right" => "right",
        "يسار" | "شمال" | "left" => "left",
        "فوق" | "up" => "up",
        "تحت" | "down" => "down",
        "موجب" | "زايد" | "زائد" | "plus" => "plus",
        "ناقص" | "سالب" | "minus" => "minus",
        "يساوي" | "equals" => "=",
        "فاصله" | "comma" => ",",
        "نقطه" | "dot" | "period" => ".",
        "سلاش" | "slash" => "/",
        "باك سلاش" | "backslash" => "\\",
        "اي" | "ايه" => "a",
        "بي" => "b",
        "سي" => "c",
        "دي" => "d",
        "او" => "o",
        "تي" => "t",
        "في" => "v",
        "اكس" => "x",
        "زد" | "زي" => "z",
        "واي" => "y",
        "اس" => "s",
        "اف" => "f",
        "بيج اب" | "page up" | "pgup" => "pgup",
        "بيج داون" | "page down" | "pgdn" => "pgdn",
        "برنت" | "printscr" => "printscr",
        t if t.len() == 1 && t.as_bytes()[0].is_ascii_alphanumeric() => return Some(t.to_string()),
        _ => return None,
    };
    Some(mapped.to_string())
}

fn split_by_chain(norm: &str) -> Vec<String> {
    let tokens: Vec<&str> = norm.split_whitespace().collect();
    let mut parts = Vec::new();
    let mut cur = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if matches!(tokens[i], "ثم" | "وبعدين" | "بعدين" | "then") {
            if !cur.is_empty() {
                parts.push(cur.join(" "));
                cur.clear();
            }
            i += 1;
            continue;
        }
        if tokens[i] == "and" && tokens.get(i + 1) == Some(&"then") {
            if !cur.is_empty() {
                parts.push(cur.join(" "));
                cur.clear();
            }
            i += 2;
            continue;
        }
        cur.push(tokens[i]);
        i += 1;
    }
    if !cur.is_empty() {
        parts.push(cur.join(" "));
    }
    parts
}
