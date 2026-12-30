//! محوّلات صيغ الكود (`camelCase`, `snake_case`, `CONSTANT_CASE`, `kebab-case`...).

use crate::commands::normalize;

fn words(text: &str) -> Vec<String> {
    text.replace(['_', '-'], " ")
        .split_whitespace()
        .map(|w| w.to_string())
        .collect()
}

fn cap(s: &str) -> String {
    let mut cs = s.chars();
    match cs.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + &cs.as_str().to_lowercase(),
    }
}

pub fn apply(fmt: &str, text: &str) -> String {
    let ws = words(text);
    match fmt {
        "camelCase" => {
            if ws.is_empty() {
                return text.to_string();
            }
            let mut out = ws[0].to_lowercase();
            for w in &ws[1..] {
                out.push_str(&cap(w));
            }
            out
        }
        "PascalCase" => ws.iter().map(|w| cap(w)).collect::<Vec<_>>().join(""),
        "snake_case" => ws.iter().map(|w| w.to_lowercase()).collect::<Vec<_>>().join("_"),
        "CONSTANT_CASE" => ws.iter().map(|w| w.to_uppercase()).collect::<Vec<_>>().join("_"),
        "kebab-case" => ws.iter().map(|w| w.to_lowercase()).collect::<Vec<_>>().join("-"),
        "dot.case" => ws.iter().map(|w| w.to_lowercase()).collect::<Vec<_>>().join("."),
        "slash/path" => ws.iter().map(|w| w.to_lowercase()).collect::<Vec<_>>().join("/"),
        "smash" => ws.iter().map(|w| w.to_lowercase()).collect::<Vec<_>>().join(""),
        "UPPER" => text.to_uppercase(),
        "lower" => text.to_lowercase(),
        "Title Case" => ws.iter().map(|w| cap(w)).collect::<Vec<_>>().join(" "),
        "\"string\"" => format!("\"{}\"", text.trim()),
        "(paren)" => format!("({})", text.trim()),
        _ => text.to_string(),
    }
}

const FORMATTERS: &[(&str, &[&str])] = &[
    ("CONSTANT_CASE", &["upper snake", "screaming snake", "constant case", "constant", "ثابت"]),
    ("camelCase", &["camel case", "camelcase", "camel", "كامل كيس", "جمل"]),
    ("PascalCase", &["pascal case", "pascalcase", "pascal", "باسكال"]),
    ("snake_case", &["snake case", "snakecase", "snake", "سنيك", "تعبان"]),
    ("kebab-case", &["kebab case", "kebab", "كباب"]),
    ("dot.case", &["dot case", "dotted", "دوت كيس"]),
    ("slash/path", &["slash path", "path", "مسار"]),
    ("smash", &["no spaces", "smash", "ملزوق"]),
    ("UPPER", &["all caps", "uppercase", "caps lock", "كابيتال"]),
    ("lower", &["all lower", "lowercase", "حروف صغيرة"]),
    ("Title Case", &["title case", "title", "عنوان"]),
    ("\"string\"", &["string quote", "double quoted"]),
    ("(paren)", &["in parens", "wrap parens"]),
];

fn sorted_aliases() -> Vec<(String, &'static str)> {
    let mut items = Vec::new();
    for (name, aliases) in FORMATTERS {
        for a in *aliases {
            let na = normalize(a);
            if !na.is_empty() {
                items.push((na, *name));
            }
        }
    }
    items.sort_by(|a, b| b.0.chars().count().cmp(&a.0.chars().count()));
    items
}

pub fn match_fmt(heard: &str) -> Option<&'static str> {
    let buf = normalize(heard);
    if buf.is_empty() {
        return None;
    }
    for (na, name) in sorted_aliases() {
        if buf == na {
            return Some(name);
        }
    }
    None
}

pub fn match_inline_fmt(heard: &str) -> Option<(&'static str, String)> {
    let raw = heard.trim();
    let norm = normalize(raw);
    if norm.is_empty() {
        return None;
    }
    let parts: Vec<&str> = raw.split_whitespace().collect();
    for (na, name) in sorted_aliases() {
        if !norm.starts_with(&format!("{} ", na)) {
            continue;
        }
        let pref_wc = na.split_whitespace().count();
        let mut acc = 0usize;
        let mut split_idx = 0usize;
        for (idx, tok) in parts.iter().enumerate() {
            acc += normalize(tok).split_whitespace().count();
            if acc >= pref_wc {
                split_idx = idx + 1;
                break;
            }
        }
        if split_idx == 0 || split_idx >= parts.len() {
            continue;
        }
        let tail = parts[split_idx..]
            .join(" ")
            .trim_matches(|c: char| ".,،؛;:!?؟".contains(c))
            .to_string();
        if !tail.is_empty() {
            return Some((name, apply(name, &tail)));
        }
    }
    None
}
