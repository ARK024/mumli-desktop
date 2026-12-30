//! أوامر صوتية مغلقة — تطبيع عربي كامل + مطابقة تامة وقريبة (Levenshtein ≤ 1).

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmdEntry {
    pub label: &'static str,
    pub aliases: &'static [&'static str],
    pub actions: &'static [&'static str],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaEntry {
    pub label: &'static str,
    pub aliases: &'static [&'static str],
    pub kind: &'static str, // "mode" | "lang" | "stop"
    pub value: &'static str,
}

pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_space = true;
    for ch in text.trim().chars() {
        let mapped = match ch {
            'أ' | 'إ' | 'آ' => Some('ا'),
            'ة' => Some('ه'),
            'ى' => Some('ي'),
            'ؤ' => Some('و'),
            'ئ' => Some('ي'),
            'ء' | '\u{0670}' | '\u{0640}' => None,
            // تشكيل عربي
            '\u{064B}'..='\u{0652}' => None,
            c if c.is_alphanumeric() || c == '_' => Some(c.to_lowercase().next().unwrap_or(c)),
            _ => Some(' '),
        };
        if let Some(c) = mapped {
            if c.is_whitespace() {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            } else {
                out.push(c);
                prev_space = false;
            }
        }
    }
    out.trim_end().to_string()
}

pub fn edit_distance(a: &str, b: &str) -> usize {
    if a == b {
        return 0;
    }
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    if ac.len().abs_diff(bc.len()) > 1 {
        return 99;
    }
    let mut prev: Vec<usize> = (0..=bc.len()).collect();
    let mut cur = vec![0usize; bc.len() + 1];
    for (i, &ca) in ac.iter().enumerate() {
        cur[0] = i + 1;
        for (j, &cb) in bc.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[bc.len()]
}

pub const COMMANDS: &[CmdEntry] = &[
    CmdEntry { label: "⌫ امسح", aliases: &["امسح", "احذف", "امسح حرف"], actions: &["@backspace"] },
    CmdEntry {
        label: "⌫ امسح كلمة",
        aliases: &["امسح كلمة", "امسح الكلمة", "احذف كلمة", "امسح كلمتين", "امسح آخر كلمة", "احذف آخر كلمة"],
        actions: &["@ctrl+backspace"],
    },
    CmdEntry { label: "⌫ امسح الكل", aliases: &["امسح الكل", "امسح كل شيء", "امسح النص"], actions: &["@ctrl+a", "@delete"] },
    CmdEntry { label: "⏎ سطر جديد", aliases: &["سطر جديد", "سطر تحت", "انزل سطر", "انتر"], actions: &["@enter"] },
    CmdEntry { label: "⏎ أسطر جديدة", aliases: &["اكتب سطر", "سطرين", "اكتب سطرين"], actions: &["@enter", "@enter"] },
    CmdEntry { label: "⬚ تحديد الكل", aliases: &["حدد الكل", "تحديد الكل", "تحدد الكل", "تحددي الكل", "حدد كل النص"], actions: &["@ctrl+a"] },
    CmdEntry { label: "⬚ تحديد السطر", aliases: &["حدد السطر", "تحديد السطر"], actions: &["@home", "@shift+end"] },
    CmdEntry { label: "⇤ بداية السطر", aliases: &["بداية السطر"], actions: &["@home"] },
    CmdEntry { label: "⇥ نهاية السطر", aliases: &["نهاية السطر"], actions: &["@end"] },
    CmdEntry { label: "⌂ بداية الملف", aliases: &["بداية الملف"], actions: &["@ctrl+home"] },
    CmdEntry { label: "⌄ آخر الملف", aliases: &["آخر الملف"], actions: &["@ctrl+end"] },
    CmdEntry { label: "⇞ صفحة فوق", aliases: &["صفحة فوق"], actions: &["@pgup"] },
    CmdEntry { label: "⇟ صفحة تحت", aliases: &["صفحة تحت"], actions: &["@pgdn"] },
    CmdEntry { label: "⬅ كلمة يسار", aliases: &["كلمة يسار"], actions: &["@ctrl+left"] },
    CmdEntry { label: "➡ كلمة يمين", aliases: &["كلمة يمين"], actions: &["@ctrl+right"] },
    CmdEntry { label: "⎋ خروج", aliases: &["خروج"], actions: &["@esc"] },
    CmdEntry { label: "⧉ نسخ", aliases: &["انسخ", "نسخ", "خذ نسخة"], actions: &["@ctrl+c"] },
    CmdEntry { label: "📥 لصق", aliases: &["الصق", "لصق", "الصق هنا"], actions: &["@ctrl+v"] },
    CmdEntry { label: "✂ قطع", aliases: &["قص", "قطع"], actions: &["@ctrl+x"] },
    CmdEntry { label: "↩ تراجع", aliases: &["تراجع", "ارجع", "تراجع عن"], actions: &["@ctrl+z"] },
    CmdEntry { label: "↪ إعادة", aliases: &["اعاده", "أعد", "إعادة"], actions: &["@ctrl+y"] },
    CmdEntry { label: "␣ مسافة", aliases: &["مسافة", "سبيس", "فراغ", "مسافة واحدة"], actions: &["@space"] },
    CmdEntry { label: "\" علامة تنصيص", aliases: &["علامة تنصيص", "نصيص", "علامة اقتباس"], actions: &["\""] },
    CmdEntry { label: "· نقطة", aliases: &["نقطة"], actions: &["."] },
    CmdEntry { label: "، فاصلة", aliases: &["فاصلة"], actions: &[","] },
    CmdEntry { label: "= يساوي", aliases: &["يساوي", "تساوي"], actions: &["="] },
    CmdEntry { label: "() قوسين", aliases: &["قوسين"], actions: &["()"] },
    CmdEntry { label: "؟ استفهام", aliases: &["علامة استفهام", "استفهام"], actions: &["؟"] },
    CmdEntry { label: "🆕 تبويب جديد", aliases: &["تبويب جديد", "افتح تبويب"], actions: &["@ctrl+t"] },
    CmdEntry { label: "❎ إغلاق تبويب", aliases: &["اغلق تبويب", "إغلاق تبويب"], actions: &["@ctrl+w"] },
    CmdEntry { label: "🔄 تحديث", aliases: &["تحديث", "جدد", "حدث"], actions: &["@f5"] },
    CmdEntry { label: "🔁 تطبيق آخر", aliases: &["تطبيق آخر", "بدل", "تبديل", "التطبيق الآخر"], actions: &["@alt+tab"] },
];

pub const CODE: &[CmdEntry] = &[
    CmdEntry { label: "؛ فاصلة منقوطة", aliases: &["semicolon", "semi colon", "semi"], actions: &[";"] },
    CmdEntry { label: ": نقطتان", aliases: &["colon"], actions: &[":"] },
    CmdEntry { label: "، فاصلة", aliases: &["comma", "coma"], actions: &[","] },
    CmdEntry { label: ". نقطة", aliases: &["period", "dot", "point", "full stop"], actions: &["."] },
    CmdEntry { label: "{ قوس مفتوح", aliases: &["open brace", "left brace", "curly open", "brace"], actions: &["{"] },
    CmdEntry { label: "} قوس مغلق", aliases: &["close brace", "right brace", "curly close"], actions: &["}"] },
    CmdEntry { label: "( قوس فتح", aliases: &["open paren", "left paren"], actions: &["("] },
    CmdEntry { label: ") قوس إغلاق", aliases: &["close paren", "right paren"], actions: &[")"] },
    CmdEntry { label: "[ قوس معقوف فتح", aliases: &["open bracket", "left bracket", "square"], actions: &["["] },
    CmdEntry { label: "] قوس معقوف إغلاق", aliases: &["close bracket", "right bracket"], actions: &["]"] },
    CmdEntry { label: "< زاوية مفتوحة", aliases: &["angle", "left angle", "less than", "open angle"], actions: &["<"] },
    CmdEntry { label: "> زاوية مغلقة", aliases: &["right angle", "greater than", "close angle"], actions: &[">"] },
    CmdEntry { label: "→ سهم", aliases: &["arrow", "dash arrow", "hyphen arrow"], actions: &["->"] },
    CmdEntry { label: "⇒ سهم مزدوج", aliases: &["fat arrow", "arrow equals", "equals arrow"], actions: &["=>"] },
    CmdEntry { label: "= يساوي", aliases: &["equals", "equal sign"], actions: &["="] },
    CmdEntry { label: "_ شرطة سفلية", aliases: &["underscore", "down score"], actions: &["_"] },
    CmdEntry { label: "\" علامة اقتباس", aliases: &["double quote", "quote", "dub quote"], actions: &["\""] },
    CmdEntry { label: "' اقتباس مفرد", aliases: &["single quote", "apostrophe"], actions: &["'"] },
    CmdEntry { label: "` شرطة علوية", aliases: &["back tick", "backtick", "grave"], actions: &["`"] },
    CmdEntry { label: "^ علامة القوة", aliases: &["caret"], actions: &["^"] },
    CmdEntry { label: "/ شرطة مائل", aliases: &["slash", "forward slash"], actions: &["/"] },
    CmdEntry { label: "\\ شرطة عكسية", aliases: &["backslash"], actions: &["\\"] },
    CmdEntry { label: "+ زائد", aliases: &["plus"], actions: &["+"] },
    CmdEntry { label: "- ناقص", aliases: &["minus", "dash", "hyphen"], actions: &["-"] },
    CmdEntry { label: "* نجمة", aliases: &["star", "asterisk", "times"], actions: &["*"] },
    CmdEntry { label: "& وصل", aliases: &["ampersand", "and sign"], actions: &["&"] },
    CmdEntry { label: "| خط", aliases: &["pipe", "vertical bar"], actions: &["|"] },
    CmdEntry { label: "$ دولار", aliases: &["dollar", "dollar sign"], actions: &["$"] },
    CmdEntry { label: "£ إسترليني", aliases: &["pound", "pound sign"], actions: &["£"] },
    CmdEntry { label: "€ يورو", aliases: &["euro", "euro sign"], actions: &["€"] },
    CmdEntry { label: "# مربع", aliases: &["hash", "number sign", "hash sign", "pound key"], actions: &["#"] },
    CmdEntry { label: "@ شروطة", aliases: &["at sign", "at", "at symbol"], actions: &["@"] },
    CmdEntry { label: "؟ استفهام", aliases: &["question mark", "question"], actions: &["?"] },
    CmdEntry { label: "! تعجب", aliases: &["exclamation", "exclamation mark", "bang"], actions: &["!"] },
    CmdEntry { label: "% نسبة", aliases: &["percent", "percent sign"], actions: &["%"] },
    CmdEntry { label: "~ موجة", aliases: &["tilde"], actions: &["~"] },
    CmdEntry { label: "⏎ سطر جديد", aliases: &["new line", "newline", "enter", "line break"], actions: &["@enter"] },
    CmdEntry { label: "␣ مسافة", aliases: &["space", "spacebar"], actions: &["@space"] },
    CmdEntry { label: "⇥ تبويب", aliases: &["tab"], actions: &["@tab"] },
    CmdEntry { label: "↩ تراجع", aliases: &["undo"], actions: &["@ctrl+z"] },
    CmdEntry { label: "↪ إعادة", aliases: &["redo"], actions: &["@ctrl+y"] },
    CmdEntry { label: "⧉ نسخ", aliases: &["copy"], actions: &["@ctrl+c"] },
    CmdEntry { label: "📥 لصق", aliases: &["paste"], actions: &["@ctrl+v"] },
    CmdEntry { label: "✂ قطع", aliases: &["cut"], actions: &["@ctrl+x"] },
    CmdEntry { label: "⌫ امسح كلمة", aliases: &["delete word", "backspace word"], actions: &["@ctrl+backspace"] },
    CmdEntry { label: "⌫ امسح سطر", aliases: &["delete line"], actions: &["@ctrl+shift+k"] },
    CmdEntry { label: "⬚ تحديد الكل", aliases: &["select all"], actions: &["@ctrl+a"] },
    CmdEntry { label: "⎋ خروج", aliases: &["escape", "esc"], actions: &["@esc"] },
    CmdEntry { label: "⇤ بداية السطر", aliases: &["go line start", "line start", "head", "home"], actions: &["@home"] },
    CmdEntry { label: "⇥ نهاية السطر", aliases: &["go line end", "line end", "tail", "end"], actions: &["@end"] },
    CmdEntry { label: "⌂ أول الملف", aliases: &["go top", "file start"], actions: &["@ctrl+home"] },
    CmdEntry { label: "⌄ آخر الملف", aliases: &["go bottom", "file end"], actions: &["@ctrl+end"] },
    CmdEntry { label: "⇞ صفحة فوق", aliases: &["page up"], actions: &["@pgup"] },
    CmdEntry { label: "⇟ صفحة تحت", aliases: &["page down"], actions: &["@pgdn"] },
    CmdEntry { label: "💾 حفظ", aliases: &["save"], actions: &["@ctrl+s"] },
    CmdEntry { label: "🔍 بحث", aliases: &["find"], actions: &["@ctrl+f"] },
    CmdEntry { label: "🔁 استبدال", aliases: &["replace"], actions: &["@ctrl+h"] },
    CmdEntry { label: "📍 اذهب لسطر", aliases: &["go to line", "jump to line"], actions: &["@ctrl+g"] },
    CmdEntry { label: "💡 اقتراح", aliases: &["suggest", "autocomplete"], actions: &["@ctrl+space"] },
    CmdEntry { label: "▶ شغّل", aliases: &["run"], actions: &["@f5"] },
    CmdEntry { label: "🆕 تبويب جديد", aliases: &["new tab"], actions: &["@ctrl+t"] },
    CmdEntry { label: "❎ إغلاق تبويب", aliases: &["close tab"], actions: &["@ctrl+w"] },
    CmdEntry { label: "💬 تعليق", aliases: &["comment", "toggle comment"], actions: &["@ctrl+/"] },
];

pub const SYMBOLS: &[CmdEntry] = &[
    CmdEntry { label: "= يساوي", aliases: &["يساوي", "تساوي"], actions: &["="] },
    CmdEntry { label: "· نقطة", aliases: &["نقطة"], actions: &["."] },
    CmdEntry { label: "، فاصلة", aliases: &["فاصلة"], actions: &[","] },
    CmdEntry { label: "- شرطة", aliases: &["شرطة", "ناقص"], actions: &["-"] },
    CmdEntry { label: "* نجمة", aliases: &["نجمة"], actions: &["*"] },
    CmdEntry { label: "/ شرطة مائلة", aliases: &["شرطة مائلة"], actions: &["/"] },
    CmdEntry { label: ": قولون", aliases: &["قولون"], actions: &[":"] },
    CmdEntry { label: "؛ فاصلة منقوطة", aliases: &["فاصلة منقوطة"], actions: &[";"] },
    CmdEntry { label: "؟ استفهام", aliases: &["سؤال", "استفهام", "علامة استفهام"], actions: &["?"] },
    CmdEntry { label: "! تعجب", aliases: &["تعجب", "علامة تعجب"], actions: &["!"] },
    CmdEntry { label: "() قوسين", aliases: &["قوسين"], actions: &["()"] },
    CmdEntry { label: "\" اقتباس", aliases: &["علامة تنصيص", "اقتباس", "نصيص"], actions: &["\""] },
    CmdEntry { label: "% نسبة", aliases: &["نسبة"], actions: &["%"] },
    CmdEntry { label: "+ زائد", aliases: &["زائد"], actions: &["+"] },
    CmdEntry { label: "_ شرطة سفلية", aliases: &["شرطة سفلية"], actions: &["_"] },
    CmdEntry { label: "| خط عمودي", aliases: &["خط عمودي"], actions: &["|"] },
    CmdEntry { label: "# مربع", aliases: &["مربع"], actions: &["#"] },
    CmdEntry { label: "& علامة وصل", aliases: &["علامة وصل"], actions: &["&"] },
    CmdEntry { label: "@ شروطة", aliases: &["آت", "علامة آت", "ات"], actions: &["@"] },
    CmdEntry { label: "\\ شرطة عكسية", aliases: &["شرطة عكسية"], actions: &["\\"] },
    CmdEntry { label: "~ موجة", aliases: &["موجة"], actions: &["~"] },
    CmdEntry { label: "< أصغر", aliases: &["أصغر"], actions: &["<"] },
    CmdEntry { label: "> أكبر", aliases: &["أكبر"], actions: &[">"] },
    CmdEntry { label: "↩ تراجع", aliases: &["تراجع"], actions: &["@ctrl+z"] },
    CmdEntry { label: "⌫ امسح آخر كلمة", aliases: &["امسح آخر كلمة", "احذف آخر كلمة", "امسح كلمة", "احذف كلمة"], actions: &["@ctrl+backspace"] },
    CmdEntry { label: "⌫ امسح حرف", aliases: &["امسح حرف", "احذف حرف"], actions: &["@backspace"] },
    CmdEntry { label: "⌫ امسح", aliases: &["امسح"], actions: &["@backspace"] },
    CmdEntry { label: "⌫ امسح السطر", aliases: &["امسح السطر", "احذف السطر"], actions: &["@home", "@shift+end", "@backspace"] },
    CmdEntry { label: "⌫ امسح الكل", aliases: &["امسح الكل", "احذف الكل", "امسح كل النص"], actions: &["@ctrl+a", "@backspace"] },
    CmdEntry { label: "⬚ تحديد الكل", aliases: &["تحديد الكل", "حدد الكل", "تحدد الكل", "تحددي الكل"], actions: &["@ctrl+a"] },
    CmdEntry { label: "⧉ نسخ", aliases: &["انسخ"], actions: &["@ctrl+c"] },
    CmdEntry { label: "📥 لصق", aliases: &["الصق"], actions: &["@ctrl+v"] },
    CmdEntry { label: "✂ قطع", aliases: &["قص"], actions: &["@ctrl+x"] },
    CmdEntry { label: "⏎ سطر جديد", aliases: &["سطر جديد", "انتر", "إنتر"], actions: &["@enter"] },
    CmdEntry { label: "␣ مسافة", aliases: &["مسافة", "سبيس", "فراغ"], actions: &["@space"] },
];

pub const META: &[MetaEntry] = &[
    MetaEntry { label: "🎛️ وضع الأوامر", aliases: &["وضع الأوامر", "أوامر", "command mode", "commands mode"], kind: "mode", value: "command" },
    MetaEntry { label: "✍️ وضع الإملاء", aliases: &["وضع الإملاء", "إملاء", "dictate mode", "dictation mode"], kind: "mode", value: "dictate" },
    MetaEntry { label: "⌨️ وضع الكود", aliases: &["وضع الكود", "كود", "code mode"], kind: "mode", value: "code" },
    MetaEntry { label: "🌐 العربية", aliases: &["العربية", "عربي", "حول عربي", "switch to arabic", "arabic"], kind: "lang", value: "ar" },
    MetaEntry { label: "🌐 الإنجليزية", aliases: &["الإنجليزية", "إنجليزي", "حول إنجليزي", "switch to english", "english"], kind: "lang", value: "en" },
    MetaEntry { label: "⏹️ إيقاف", aliases: &["إيقاف", "إيكاف", "وقف الإملاء", "إيقاف الإملاء", "stop dictation", "stop listening"], kind: "stop", value: "" },
];

pub fn match_cmd(heard: &str, mode: &str) -> Option<(&'static str, &'static [&'static str])> {
    let buf = normalize(heard);
    if buf.is_empty() {
        return None;
    }
    let table = if mode == "code" { CODE } else { COMMANDS };
    let endswith_ok = mode != "code";
    let buf_len = buf.chars().count();

    for entry in table {
        for alias in entry.aliases {
            let na = normalize(alias);
            if na.is_empty() {
                continue;
            }
            if buf == na || (endswith_ok && buf.ends_with(&format!(" {}", na))) {
                return Some((entry.label, entry.actions));
            }
        }
    }

    let mut best: Option<(usize, usize, &'static str, &'static [&'static str])> = None;
    for entry in table {
        for alias in entry.aliases {
            let na = normalize(alias);
            let na_len = na.chars().count();
            if na_len < 4 || buf_len < 4 || buf_len.abs_diff(na_len) > 1 {
                continue;
            }
            let d = edit_distance(&buf, &na);
            if d <= 1 && best.is_none_or(|(bd, bl, _, _)| d < bd || (d == bd && na_len < bl)) {
                best = Some((d, na_len, entry.label, entry.actions));
            }
        }
    }
    best.map(|(_, _, l, a)| (l, a))
}

pub fn match_symbol(heard: &str) -> Option<(&'static str, &'static [&'static str])> {
    let buf = normalize(heard);
    if buf.is_empty() {
        return None;
    }
    for entry in SYMBOLS {
        for alias in entry.aliases {
            if buf == normalize(alias) {
                return Some((entry.label, entry.actions));
            }
        }
    }
    let buf_len = buf.chars().count();
    if buf.split_whitespace().count() >= 2 && buf_len >= 8 {
        for entry in SYMBOLS {
            for alias in entry.aliases {
                let na = normalize(alias);
                let na_len = na.chars().count();
                if na.split_whitespace().count() >= 2
                    && na_len >= 8
                    && buf_len.abs_diff(na_len) <= 1
                    && edit_distance(&buf, &na) == 1
                {
                    return Some((entry.label, entry.actions));
                }
            }
        }
    }
    None
}

pub fn match_meta(heard: &str, mode: &str) -> Option<&'static MetaEntry> {
    let buf = normalize(heard);
    if buf.is_empty() {
        return None;
    }
    let endswith_ok = mode == "command";
    for entry in META {
        for alias in entry.aliases {
            let na = normalize(alias);
            if !na.is_empty() && (buf == na || (endswith_ok && buf.ends_with(&format!(" {}", na)))) {
                return Some(entry);
            }
        }
    }
    None
}

pub fn context_hints(mode: &str) -> &'static str {
    match mode {
        "code" => {
            "camel\ncamel case\npascal\nsnake\nsnake case\nconstant\nkebab\ndot case\n\
             slash path\nsmash\nuppercase\nlowercase\nspace\nnewline\nenter\ntab\nundo\n\
             redo\ncopy\npaste\ndelete word\ndelete line\nselect all\nsave\nfind\nreplace\n\
             comment\nrun\nsemicolon\ncolon\ncomma\nperiod\nunderscore\nopen paren\n\
             close paren\nopen brace\nclose brace\nfat arrow\nbacktick\nstop dictation\n\
             dictate mode\ncommand mode"
        }
        "command" => {
            "امسح\nامسح كلمة\nامسح الكل\nسطر جديد\nتحديد الكل\nتحديد السطر\nانسخ\nالصق\n\
             قص\nتراجع\nإعادة\nمسافة\nتبويب جديد\nاغلق تبويب\nتحديث\nتطبيق آخر\n\
             نسق النص\nقسم فقرات\nسطر واحد\nوضع الإملاء\nوضع الكود\nإيقاف\nنام\nاصحى"
        }
        _ => {
            "مسافة\nسبيس\nسطر جديد\nامسح\nامسح كلمة\nامسح آخر كلمة\nامسح السطر\n\
             امسح الكل\nتراجع\nنسق النص\nرتب النص\nقسم فقرات\nسطر واحد\nفاصلة\n\
             نقطة\nعلامة استفهام\nعلامة تعجب\nوضع الأوامر\nوضع الكود\nإيقاف\nنام\nاصحى"
        }
    }
}
