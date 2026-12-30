//! تنسيق ذكي للمسافات والترقيم بين مقاطع الإملاء وإعادة تنسيق النص.

const NO_SPACE_BEFORE: &str = ".,،؛;:!?؟…)]}»\"'%-ـ٫";
const NO_SPACE_AFTER: &str = "([{«";

#[derive(Default)]
pub struct SmartSpacer {
    pub last_char: Option<char>,
}

impl SmartSpacer {
    pub fn reset(&mut self) {
        self.last_char = None;
    }

    pub fn note_newline(&mut self) {
        self.last_char = Some('\n');
    }

    pub fn note_space(&mut self) {
        self.last_char = Some(' ');
    }

    pub fn format_chunk(&mut self, text: &str) -> String {
        if text.is_empty() {
            return String::new();
        }
        let mut cleaned = String::with_capacity(text.len());
        let mut prev_space = false;
        for ch in text.chars() {
            if ch == ' ' || ch == '\t' {
                if !prev_space {
                    cleaned.push(' ');
                    prev_space = true;
                }
            } else {
                if ".,،؛;:!?؟…".contains(ch) && cleaned.ends_with(' ') {
                    cleaned.pop();
                }
                cleaned.push(ch);
                prev_space = false;
            }
        }
        let trimmed = cleaned.trim_matches(|c| c == ' ' || c == '\t');
        if trimmed.is_empty() {
            return String::new();
        }
        let first = trimmed.chars().next().unwrap_or(' ');
        let need_space = matches!(self.last_char, Some(last)
            if !last.is_whitespace()
                && !NO_SPACE_AFTER.contains(last)
                && !NO_SPACE_BEFORE.contains(first));
        let out = if need_space {
            format!(" {}", trimmed)
        } else {
            trimmed.to_string()
        };
        self.last_char = out.chars().last();
        out
    }
}

fn is_arabic(ch: char) -> bool {
    ('\u{0600}'..='\u{06FF}').contains(&ch)
}

fn clean_line(line: &str) -> String {
    let trimmed = line.trim_matches(|c| c == ' ' || c == '\t');
    if trimmed.is_empty() {
        return String::new();
    }
    // حماية الروابط والإيميلات وأسماء الملفات والإصدارات (توكنات غير عربية تحوي :// أو @ أو .)
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    let mut processed = Vec::with_capacity(words.len());
    for w in words {
        if w.starts_with("http://")
            || w.starts_with("https://")
            || w.starts_with("www.")
            || (w.contains('@') && w.contains('.'))
            || (w.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) && w.contains('.'))
        {
            processed.push(w.to_string());
        } else {
            let mut s = String::new();
            let chars: Vec<char> = w.chars().collect();
            for (i, &ch) in chars.iter().enumerate() {
                if ".,،؛;:!?؟…".contains(ch) && s.ends_with(' ') {
                    s.pop();
                }
                s.push(ch);
                if let Some(&next) = chars.get(i + 1) {
                    if "،؛؟!…".contains(ch) && !")]}\"»'.,،؛;:!?؟…".contains(next) {
                        s.push(' ');
                    } else if ",;:".contains(ch) && (next.is_ascii_alphabetic() || is_arabic(next)) {
                        s.push(' ');
                    } else if ch == '.' && is_arabic(next) {
                        s.push(' ');
                    } else if (is_arabic(ch) && next.is_ascii_alphabetic())
                        || (ch.is_ascii_alphabetic() && is_arabic(next))
                    {
                        s.push(' ');
                    }
                }
            }
            processed.push(s);
        }
    }
    let joined = processed.join(" ");
    let mut out = String::with_capacity(joined.len());
    let mut prev_space = false;
    for ch in joined.chars() {
        if ch == ' ' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            if ".,،؛;:!?؟…)]}»".contains(ch) && out.ends_with(' ') {
                out.pop();
            }
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

pub fn reformat_text(text: &str, style: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<String> = norm.lines().map(clean_line).collect();
    if style == "single_line" {
        let joined = lines
            .into_iter()
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        return clean_line(&joined);
    }
    if style == "paragraph" {
        let joined = lines
            .into_iter()
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let mut sents = Vec::new();
        let mut cur = String::new();
        for ch in clean_line(&joined).chars() {
            cur.push(ch);
            if matches!(ch, '.' | '؟' | '!') {
                let s = cur.trim().to_string();
                if !s.is_empty() {
                    sents.push(s);
                }
                cur.clear();
            }
        }
        let rem = cur.trim();
        if !rem.is_empty() {
            sents.push(rem.to_string());
        }
        if sents.len() <= 3 {
            return sents.join(" ");
        }
        return sents
            .chunks(3)
            .map(|c| c.join(" "))
            .collect::<Vec<_>>()
            .join("\n\n");
    }
    lines.join("\n").trim().to_string()
}
