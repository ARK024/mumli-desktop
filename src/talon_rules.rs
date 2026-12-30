//! محرّك ملفات الأوامر المرنة (`*.mumli` / `*.talon` / `*.list`) مع إعادة تحميل حيّة.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use crate::commands::normalize;
use crate::storage::expand_placeholders;

pub fn split_kv(line: &str) -> Option<(&str, &str)> {
    let eq_idx = line.find('=');
    let mut col_idx = None;
    let bytes = line.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b':' {
            if line[i..].starts_with("://") {
                continue;
            }
            if i > 0
                && i + 1 < bytes.len()
                && bytes[i - 1].is_ascii_digit()
                && bytes[i + 1].is_ascii_digit()
            {
                continue;
            }
            col_idx = Some(i);
            break;
        }
    }
    match (eq_idx, col_idx) {
        (None, None) => None,
        (Some(e), None) => Some((&line[..e], &line[e + 1..])),
        (None, Some(c)) => Some((&line[..c], &line[c + 1..])),
        (Some(e), Some(c)) if e < c => Some((&line[..e], &line[e + 1..])),
        (Some(_), Some(c)) => Some((&line[..c], &line[c + 1..])),
    }
}

pub fn split_actions(rhs: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut buf = String::new();
    let mut chars = rhs.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\'
            && let Some(&nxt) = chars.peek()
            && (nxt == ',' || nxt == '\\')
        {
            buf.push(nxt);
            chars.next();
            continue;
        }
        if ch == ',' {
            let item = buf.trim().to_string();
            if !item.is_empty() {
                parts.push(item);
            }
            buf.clear();
            continue;
        }
        buf.push(ch);
    }
    let item = buf.trim().to_string();
    if !item.is_empty() {
        parts.push(item);
    }
    parts
}

fn expand_alternations(phrase: &str, limit: usize) -> Vec<String> {
    let mut results = vec![phrase.to_string()];
    loop {
        let mut next = Vec::new();
        let mut expanded = false;
        for item in &results {
            if let Some(open) = item.find('(')
                && let Some(rel_close) = item[open + 1..].find(')')
                && item[open + 1..open + 1 + rel_close].contains('|')
            {
                expanded = true;
                let close = open + 1 + rel_close;
                for opt in item[open + 1..close].split('|') {
                    let cand = format!("{}{}{}", &item[..open], opt.trim(), &item[close + 1..]);
                    let collapsed = cand.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !collapsed.is_empty() {
                        next.push(collapsed);
                    }
                    if next.len() >= limit {
                        break;
                    }
                }
            } else {
                next.push(item.clone());
            }
            if next.len() >= limit {
                break;
            }
        }
        results = next;
        if !expanded {
            break;
        }
    }
    results
}

#[derive(Debug, Clone)]
pub struct TalonRule {
    pub source: String,
    pub phrase_raw: String,
    pub phrase_norm: String,
    pub actions: Vec<String>,
    pub apps: Vec<String>,
    pub titles: Vec<String>,
    pub modes: Vec<String>,
    pub langs: Vec<String>,
    pub capture_prefix: Option<String>,
    pub capture_suffix: String,
    pub list_name: Option<String>,
    pub specificity: u8,
}

impl TalonRule {
    pub fn matches_context(&self, title: &str, mode: &str, lang: &str) -> bool {
        let t = title.to_lowercase();
        if !self.apps.is_empty() && (t.is_empty() || !self.apps.iter().any(|a| t.contains(a))) {
            return false;
        }
        if !self.titles.is_empty() && (t.is_empty() || !self.titles.iter().any(|a| t.contains(a)))
        {
            return false;
        }
        if !self.modes.is_empty() && !mode.is_empty() && !self.modes.iter().any(|m| m == mode) {
            return false;
        }
        if !self.langs.is_empty() && !lang.is_empty() && !self.langs.iter().any(|l| l == lang) {
            return false;
        }
        true
    }
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub fn parse_list_text(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for raw in text.lines() {
        let s = raw.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = split_kv(s) {
            let nk = normalize(k);
            let val = v.trim();
            if !nk.is_empty() && !val.is_empty() {
                out.insert(nk, val.to_string());
            }
        }
    }
    out
}

pub fn parse_rule_text(
    text: &str,
    source: &str,
    lists: &HashMap<String, HashMap<String, String>>,
) -> Vec<TalonRule> {
    let lines: Vec<&str> = text.lines().collect();
    let mut apps = Vec::new();
    let mut titles = Vec::new();
    let mut modes = Vec::new();
    let mut langs = Vec::new();
    let mut body_start = 0usize;

    for (idx, raw) in lines.iter().enumerate() {
        if raw.trim() == "---" {
            for hline in &lines[..idx] {
                let hs = hline.trim();
                if hs.is_empty() || hs.starts_with('#') {
                    continue;
                }
                if let Some((hk, hv)) = hs.split_once(':') {
                    let vals: Vec<String> = hv
                        .split(',')
                        .map(|x| x.trim().to_lowercase())
                        .filter(|x| !x.is_empty())
                        .collect();
                    match hk.trim().to_lowercase().as_str() {
                        "app" => apps = vals,
                        "title" => titles = vals,
                        "mode" => modes = vals,
                        "lang" => langs = vals,
                        _ => {}
                    }
                }
            }
            body_start = idx + 1;
            break;
        }
    }

    let mut rules = Vec::new();
    for raw in &lines[body_start..] {
        let s = raw.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        let Some((phrase_tpl, rhs)) = split_kv(s) else {
            continue;
        };
        let phrase_tpl = phrase_tpl.trim();
        let actions = split_actions(rhs);
        if phrase_tpl.is_empty() || actions.is_empty() {
            continue;
        }
        for phrase in expand_alternations(phrase_tpl, 16) {
            let (pref, suff, list_name) = if let Some(pos) = phrase.find("{text}") {
                let p = normalize(&phrase[..pos]);
                let sf = normalize(&phrase[pos + 6..]);
                if p.is_empty() && sf.is_empty() {
                    continue;
                }
                (Some(p), sf, None)
            } else if let Some(open) = phrase.find('{')
                && let Some(rel) = phrase[open + 1..].find('}')
            {
                let lname = phrase[open + 1..open + 1 + rel].trim().to_lowercase();
                if !lists.contains_key(&lname) {
                    continue;
                }
                let p = normalize(&phrase[..open]);
                let sf = normalize(&phrase[open + 1 + rel + 1..]);
                if p.is_empty() && sf.is_empty() {
                    continue;
                }
                (Some(p), sf, Some(lname))
            } else {
                (None, String::new(), None)
            };

            let spec = (if !apps.is_empty() || !titles.is_empty() { 4 } else { 0 })
                + (if !modes.is_empty() || !langs.is_empty() { 2 } else { 0 })
                + (if pref.is_none() { 1 } else { 0 });

            rules.push(TalonRule {
                source: source.to_string(),
                phrase_raw: phrase.clone(),
                phrase_norm: if pref.is_none() {
                    normalize(&phrase)
                } else {
                    String::new()
                },
                actions: actions.clone(),
                apps: apps.clone(),
                titles: titles.clone(),
                modes: modes.clone(),
                langs: langs.clone(),
                capture_prefix: pref,
                capture_suffix: suff,
                list_name,
                specificity: spec,
            });
        }
    }
    rules
}

pub struct RuleRegistry {
    pub dir: PathBuf,
    sig: Vec<(String, Option<SystemTime>, u64)>,
    rules: Vec<TalonRule>,
    lists: HashMap<String, HashMap<String, String>>,
}

impl RuleRegistry {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            sig: Vec::new(),
            rules: Vec::new(),
            lists: HashMap::new(),
        }
    }

    pub fn reload(&mut self, force: bool) -> usize {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return 0;
        };
        let mut rule_files = Vec::new();
        let mut list_files = Vec::new();
        for e in entries.flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let ext = p
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "mumli" || ext == "talon" {
                rule_files.push(p);
            } else if ext == "list" || ext == "talon-list" {
                list_files.push(p);
            }
        }
        rule_files.sort();
        list_files.sort();

        let mut sig = Vec::new();
        for f in list_files.iter().chain(rule_files.iter()) {
            let meta = fs::metadata(f).ok();
            sig.push((
                f.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string(),
                meta.as_ref().and_then(|m| m.modified().ok()),
                meta.as_ref().map(|m| m.len()).unwrap_or(0),
            ));
        }
        if !force && sig == self.sig {
            return self.rules.len();
        }

        let mut lists = HashMap::new();
        for lf in &list_files {
            if let Ok(txt) = fs::read_to_string(lf) {
                let stem = lf
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                lists.insert(stem, parse_list_text(&txt));
            }
        }

        let mut loaded = Vec::new();
        for rf in &rule_files {
            if let Ok(txt) = fs::read_to_string(rf) {
                let src = rf
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("rule.mumli");
                loaded.extend(parse_rule_text(&txt, src, &lists));
            }
        }
        loaded.sort_by(|a, b| b.specificity.cmp(&a.specificity));
        self.sig = sig;
        self.lists = lists;
        self.rules = loaded;
        self.rules.len()
    }

    pub fn match_rule(
        &mut self,
        heard: &str,
        window_title: &str,
        mode: &str,
        lang: &str,
        allow_suffix: bool,
        clipboard: Option<&str>,
    ) -> Option<(String, Vec<String>, String)> {
        self.reload(false);
        let raw_clean = heard.trim();
        let norm = normalize(raw_clean);
        if norm.is_empty() {
            return None;
        }
        for rule in &self.rules {
            if !rule.matches_context(window_title, mode, lang) {
                continue;
            }
            if let Some(pref) = &rule.capture_prefix {
                if !pref.is_empty() && !norm.starts_with(&format!("{} ", pref)) {
                    continue;
                }
                let mut inner = if pref.is_empty() {
                    norm.as_str()
                } else {
                    norm[pref.len()..].trim()
                };
                if !rule.capture_suffix.is_empty() {
                    let suf = format!(" {}", rule.capture_suffix);
                    if let Some(stripped) = inner.strip_suffix(&suf) {
                        inner = stripped.trim();
                    } else {
                        continue;
                    }
                }
                if inner.is_empty() {
                    continue;
                }
                if let Some(lname) = &rule.list_name {
                    let val = self.lists.get(lname)?.get(inner)?;
                    let enc = url_encode(val);
                    let acts = rule
                        .actions
                        .iter()
                        .map(|a| {
                            let s = a
                                .replace(&format!("{{{}_url}}", lname), &enc)
                                .replace(&format!("{{{}}}", lname), val);
                            expand_placeholders(&s, clipboard)
                        })
                        .collect();
                    let label = rule.phrase_raw.replace(&format!("{{{}}}", lname), inner);
                    return Some((label, acts, rule.source.clone()));
                }
                let enc = url_encode(inner);
                let acts = rule
                    .actions
                    .iter()
                    .map(|a| {
                        let s = a.replace("{text_url}", &enc).replace("{text}", inner);
                        expand_placeholders(&s, clipboard)
                    })
                    .collect();
                let label = rule.phrase_raw.replace("{text}", inner);
                return Some((label, acts, rule.source.clone()));
            } else if norm == rule.phrase_norm
                || (allow_suffix && norm.ends_with(&format!(" {}", rule.phrase_norm)))
            {
                let acts = rule
                    .actions
                    .iter()
                    .map(|a| expand_placeholders(a, clipboard))
                    .collect();
                return Some((rule.phrase_raw.clone(), acts, rule.source.clone()));
            }
        }
        None
    }
}
