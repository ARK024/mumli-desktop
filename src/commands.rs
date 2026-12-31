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
    // --- تحرير ومسح وتنقّل (عربي فصحى/مصري + إنجليزي Talon) ---
    CmdEntry { label: "⌫ امسح", aliases: &["امسح", "احذف", "امسح حرف", "امسحلي", "شيل", "backspace", "junk"], actions: &["@backspace"] },
    CmdEntry { label: "⌦ حذف أمامي", aliases: &["ديليت", "امسح اللي قدام", "حذف امامي", "احذف اللي قدام", "delete", "del", "forward delete"], actions: &["@delete"] },
    CmdEntry {
        label: "⌫ امسح كلمة",
        aliases: &["امسح كلمة", "امسح الكلمة", "احذف كلمة", "امسحلي كلمة", "شيلي كلمة", "امسح آخر كلمة", "احذف آخر كلمة", "delete word", "chuck word", "wipe word"],
        actions: &["@ctrl+backspace"],
    },
    CmdEntry { label: "⌫ امسح السطر", aliases: &["امسح السطر", "احذف السطر", "clear line", "chuck line", "delete line"], actions: &["@home", "@shift+end", "@backspace"] },
    CmdEntry { label: "⌫ امسح الكل", aliases: &["امسح الكل", "امسح كل شيء", "امسح النص", "clear all", "delete all", "select delete"], actions: &["@ctrl+a", "@delete"] },
    CmdEntry { label: "⏎ سطر جديد", aliases: &["سطر جديد", "سطر تحت", "انزل سطر", "انتر", "ادخل", "newline", "new line", "enter", "slap"], actions: &["@enter"] },
    CmdEntry { label: "⏎ أسطر جديدة", aliases: &["اكتب سطر", "سطرين", "اكتب سطرين", "double slap", "two lines"], actions: &["@enter", "@enter"] },
    CmdEntry { label: "⇥ تاب", aliases: &["تاب", "مسافة جدولية", "tab"], actions: &["@tab"] },
    CmdEntry { label: "⇤ شيفت تاب", aliases: &["شيفت تاب", "تاب ورا", "shift tab", "back tab"], actions: &["@shift+tab"] },
    CmdEntry { label: "⬚ تحديد الكل", aliases: &["حدد الكل", "تحديد الكل", "تحدد الكل", "تحددي الكل", "حدد كل النص", "select all"], actions: &["@ctrl+a"] },
    CmdEntry { label: "⬚ تحديد السطر", aliases: &["حدد السطر", "تحديد السطر", "select line"], actions: &["@home", "@shift+end"] },
    CmdEntry { label: "⬚ تحديد لآخر السطر", aliases: &["حدد لنهاية السطر", "حدد لاخر السطر", "extend line end", "select line end"], actions: &["@shift+end"] },
    CmdEntry { label: "⬚ تحديد لبداية السطر", aliases: &["حدد لبداية السطر", "extend line start", "select line start"], actions: &["@shift+home"] },
    CmdEntry { label: "⬚ تحديد لآخر الملف", aliases: &["حدد لنهاية الملف", "حدد لاخر الملف", "extend file end", "select bottom"], actions: &["@ctrl+shift+end"] },
    CmdEntry { label: "⬚ تحديد لبداية الملف", aliases: &["حدد لبداية الملف", "extend file start", "select top"], actions: &["@ctrl+shift+home"] },
    CmdEntry { label: "⬚ تحديد كلمة يمين", aliases: &["حدد كلمة يمين", "extend word right", "select word right"], actions: &["@ctrl+shift+right"] },
    CmdEntry { label: "⬚ تحديد كلمة يسار", aliases: &["حدد كلمة يسار", "extend word left", "select word left"], actions: &["@ctrl+shift+left"] },
    CmdEntry { label: "⇤ بداية السطر", aliases: &["بداية السطر", "اول السطر", "go way", "go line start", "line start", "home"], actions: &["@home"] },
    CmdEntry { label: "⇥ نهاية السطر", aliases: &["نهاية السطر", "اخر السطر", "go end", "go line end", "line end", "end"], actions: &["@end"] },
    CmdEntry { label: "⌂ بداية الملف", aliases: &["بداية الملف", "اول الملف", "go top", "file start"], actions: &["@ctrl+home"] },
    CmdEntry { label: "⌄ آخر الملف", aliases: &["آخر الملف", "اخر الملف", "نهاية الملف", "go bottom", "file end"], actions: &["@ctrl+end"] },
    CmdEntry { label: "⇞ صفحة فوق", aliases: &["صفحة فوق", "page up", "pgup"], actions: &["@pgup"] },
    CmdEntry { label: "⇟ صفحة تحت", aliases: &["صفحة تحت", "page down", "pgdn"], actions: &["@pgdn"] },
    CmdEntry { label: "⬅ كلمة يسار", aliases: &["كلمة يسار", "word left", "go left"], actions: &["@ctrl+left"] },
    CmdEntry { label: "➡ كلمة يمين", aliases: &["كلمة يمين", "word right", "go right"], actions: &["@ctrl+right"] },
    CmdEntry { label: "⎋ خروج", aliases: &["خروج", "الغي", "اسكيب", "escape", "esc"], actions: &["@esc"] },
    CmdEntry { label: "⧉ نسخ", aliases: &["انسخ", "نسخ", "خذ نسخة", "انسخلي", "copy", "copy that"], actions: &["@ctrl+c"] },
    CmdEntry { label: "📥 لصق", aliases: &["الصق", "لصق", "الصق هنا", "حط", "paste", "paste that"], actions: &["@ctrl+v"] },
    CmdEntry { label: "📥 لصق نص صافي", aliases: &["لصق بدون تنسيق", "الصق بدون تنسيق", "لصق نص صافي", "paste plain", "paste match"], actions: &["@ctrl+shift+v"] },
    CmdEntry { label: "✂ قطع", aliases: &["قص", "قطع", "cut", "cut that"], actions: &["@ctrl+x"] },
    CmdEntry { label: "↩ تراجع", aliases: &["تراجع", "ارجع", "تراجع عن", "هات اللي فات", "undo", "undo that"], actions: &["@ctrl+z"] },
    CmdEntry { label: "↪ إعادة", aliases: &["اعاده", "أعد", "إعادة", "redo", "redo that"], actions: &["@ctrl+y"] },
    CmdEntry { label: "␣ مسافة", aliases: &["مسافة", "سبيس", "فراغ", "مسافة واحدة", "space", "spacebar"], actions: &["@space"] },

    // --- ملف وبحث وتكبير ---
    CmdEntry { label: "💾 حفظ", aliases: &["احفظ", "احفظ الملف", "سيف", "save", "save file"], actions: &["@ctrl+s"] },
    CmdEntry { label: "💾 حفظ باسم", aliases: &["حفظ باسم", "احفظ باسم", "save as"], actions: &["@ctrl+shift+s"] },
    CmdEntry { label: "📂 فتح ملف", aliases: &["افتح ملف", "open file"], actions: &["@ctrl+o"] },
    CmdEntry { label: "📄 ملف جديد", aliases: &["ملف جديد", "new file"], actions: &["@ctrl+n"] },
    CmdEntry { label: "🔍 بحث", aliases: &["ابحث", "دور هنا", "فايند", "find", "search here"], actions: &["@ctrl+f"] },
    CmdEntry { label: "🔁 استبدال", aliases: &["استبدل", "استبدال", "replace", "find replace"], actions: &["@ctrl+h"] },
    CmdEntry { label: "🖨 طباعة", aliases: &["اطبع", "طباعة", "print"], actions: &["@ctrl+p"] },
    CmdEntry { label: "🔎 تكبير الخط", aliases: &["كبر الخط", "كبر العرض", "زووم ان", "كبرلي", "zoom in"], actions: &["@ctrl+plus"] },
    CmdEntry { label: "🔎 تصغير الخط", aliases: &["صغر الخط", "صغر العرض", "زووم اوت", "صغرلي", "zoom out"], actions: &["@ctrl+minus"] },
    CmdEntry { label: "🔎 حجم طبيعي", aliases: &["حجم طبيعي", "رجع الحجم", "ريسيت زووم", "reset zoom"], actions: &["@ctrl+0"] },

    // --- إدارة نوافذ ويندوز ---
    CmdEntry { label: "🗖 تكبير النافذة", aliases: &["كبر النافذة", "تكبير النافذة", "maximize window", "maximize", "snap max"], actions: &["@win+up"] },
    CmdEntry { label: "🗕 تصغير النافذة", aliases: &["صغر النافذة", "تصغير النافذة", "minimize window", "minimize"], actions: &["@win+down"] },
    CmdEntry { label: "◧ نافذة يسار", aliases: &["نافذة يسار", "النافذة يسار", "اقسم يسار", "snap left"], actions: &["@win+left"] },
    CmdEntry { label: "◨ نافذة يمين", aliases: &["نافذة يمين", "النافذة يمين", "اقسم يمين", "snap right"], actions: &["@win+right"] },
    CmdEntry { label: "⊞ كل النوافذ", aliases: &["كل النوافذ", "عرض النوافذ", "task view", "show windows"], actions: &["@win+tab"] },
    CmdEntry { label: "⊞ قائمة ابدأ", aliases: &["قائمة ابدأ", "ابدأ", "ستارت", "start menu"], actions: &["@win"] },
    CmdEntry { label: "🔍 بحث ويندوز", aliases: &["بحث ويندوز", "ابحث في الجهاز", "windows search"], actions: &["@win+s"] },
    CmdEntry { label: "📊 مدير المهام", aliases: &["مدير المهام", "تاسك مانجر", "task manager"], actions: &["@ctrl+shift+esc"] },
    CmdEntry { label: "⚙ إعدادات ويندوز", aliases: &["اعدادات ويندوز", "إعدادات ويندوز", "windows settings"], actions: &["@win+i"] },
    CmdEntry { label: "📁 مستكشف الملفات", aliases: &["افتح الملفات", "مستكشف الملفات", "اكسبلورر", "open explorer", "file explorer"], actions: &["@win+e"] },
    CmdEntry { label: "📋 الحافظة", aliases: &["الحافظة", "سجل النسخ", "clipboard history"], actions: &["@win+v"] },
    CmdEntry { label: "⌨ تشغيل Run", aliases: &["نافذة تشغيل", "شغل امر", "run dialog"], actions: &["@win+r"] },
    CmdEntry { label: "😊 الإيموجي", aliases: &["لوحة الإيموجي", "ايموجي", "إيموجي", "emoji picker"], actions: &["@win+."] },
    CmdEntry { label: "🖥 سطح مكتب جديد", aliases: &["سطح مكتب جديد", "new desktop"], actions: &["@win+ctrl+d"] },
    CmdEntry { label: "🖥 سطح مكتب يمين", aliases: &["سطح مكتب يمين", "next desktop"], actions: &["@win+ctrl+right"] },
    CmdEntry { label: "🖥 سطح مكتب يسار", aliases: &["سطح مكتب يسار", "prev desktop", "previous desktop"], actions: &["@win+ctrl+left"] },
    CmdEntry { label: "🖥 نقل لشاشة يمين", aliases: &["نقل لشاشة يمين", "ودي الشاشة اليمين", "move screen right"], actions: &["@win+shift+right"] },
    CmdEntry { label: "🖥 نقل لشاشة يسار", aliases: &["نقل لشاشة يسار", "ودي الشاشة اليسار", "move screen left"], actions: &["@win+shift+left"] },
    CmdEntry { label: "🌐 تبديل لغة الكيبورد", aliases: &["تغيير لغة الكيبورد", "غير لغة الكتابة", "بدل الكيبورد", "switch keyboard"], actions: &["@win+space"] },
    CmdEntry { label: "🔁 تطبيق آخر", aliases: &["تطبيق آخر", "بدل", "تبديل", "التطبيق الآخر", "alt tab", "switch window"], actions: &["@alt+tab"] },

    // --- متصفح سريع ---
    CmdEntry { label: "🆕 تبويب جديد", aliases: &["تبويب جديد", "افتح تبويب", "new tab"], actions: &["@ctrl+t"] },
    CmdEntry { label: "❎ إغلاق تبويب", aliases: &["اغلق تبويب", "اقفل تبويب", "إغلاق تبويب", "close tab"], actions: &["@ctrl+w"] },
    CmdEntry { label: "🔄 تحديث", aliases: &["تحديث", "جدد", "حدث", "refresh", "reload"], actions: &["@f5"] },

    // --- رموز وأقواس ذكية (المؤشر يقف في الوسط!) ---
    CmdEntry { label: "() بين قوسين", aliases: &["بين قوسين", "parens", "inside parens"], actions: &["()", "@left"] },
    CmdEntry { label: "\"\" بين تنصيص", aliases: &["بين تنصيص", "quotes", "dubstring", "double quotes"], actions: &["\"\"", "@left"] },
    CmdEntry { label: "'' بين تنصيص مفرد", aliases: &["بين تنصيص مفرد", "single quotes"], actions: &["''", "@left"] },
    CmdEntry { label: "[] بين معقوفين", aliases: &["بين معقوفين", "brackets", "square brackets"], actions: &["[]", "@left"] },
    CmdEntry { label: "{} بين حاصرتين", aliases: &["بين حاصرتين", "braces", "curly braces"], actions: &["{}", "@left"] },
    CmdEntry { label: "«» بين تنصيص عربي", aliases: &["بين تنصيص عربي", "arabic quotes"], actions: &["«»", "@left"] },
    CmdEntry { label: "\" علامة تنصيص", aliases: &["علامة تنصيص", "نصيص", "علامة اقتباس"], actions: &["\""] },
    CmdEntry { label: "· نقطة", aliases: &["نقطة"], actions: &["."] },
    CmdEntry { label: "، فاصلة", aliases: &["فاصلة"], actions: &[","] },
    CmdEntry { label: "= يساوي", aliases: &["يساوي", "تساوي"], actions: &["="] },
    CmdEntry { label: "() قوسين", aliases: &["قوسين"], actions: &["()"] },
    CmdEntry { label: "؟ استفهام", aliases: &["علامة استفهام", "استفهام"], actions: &["؟"] },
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
    CmdEntry { label: "⏎ سطر جديد", aliases: &["new line", "newline", "enter", "line break", "slap"], actions: &["@enter"] },
    CmdEntry { label: "␣ مسافة", aliases: &["space", "spacebar"], actions: &["@space"] },
    CmdEntry { label: "⇥ تبويب", aliases: &["tab"], actions: &["@tab"] },
    CmdEntry { label: "⇤ شيفت تاب", aliases: &["shift tab", "back tab"], actions: &["@shift+tab"] },
    CmdEntry { label: "⌫ مسح", aliases: &["junk", "backspace"], actions: &["@backspace"] },
    CmdEntry { label: "⌦ حذف أمامي", aliases: &["forward delete", "delete char"], actions: &["@delete"] },
    CmdEntry { label: "↩ تراجع", aliases: &["undo"], actions: &["@ctrl+z"] },
    CmdEntry { label: "↪ إعادة", aliases: &["redo"], actions: &["@ctrl+y"] },
    CmdEntry { label: "⧉ نسخ", aliases: &["copy"], actions: &["@ctrl+c"] },
    CmdEntry { label: "📥 لصق", aliases: &["paste"], actions: &["@ctrl+v"] },
    CmdEntry { label: "📥 لصق نص صافي", aliases: &["paste plain", "paste match"], actions: &["@ctrl+shift+v"] },
    CmdEntry { label: "✂ قطع", aliases: &["cut"], actions: &["@ctrl+x"] },
    CmdEntry { label: "⌫ امسح كلمة", aliases: &["delete word", "backspace word", "chuck word", "wipe word"], actions: &["@ctrl+backspace"] },
    CmdEntry { label: "⌫ امسح سطر", aliases: &["delete line", "clear line", "chuck line"], actions: &["@ctrl+shift+k"] },
    CmdEntry { label: "⌫ امسح الكل", aliases: &["clear all", "delete all"], actions: &["@ctrl+a", "@delete"] },
    CmdEntry { label: "⬚ تحديد الكل", aliases: &["select all"], actions: &["@ctrl+a"] },
    CmdEntry { label: "⬚ تحديد السطر", aliases: &["select line"], actions: &["@home", "@shift+end"] },
    CmdEntry { label: "⬚ تحديد كلمة يمين", aliases: &["extend word right"], actions: &["@ctrl+shift+right"] },
    CmdEntry { label: "⬚ تحديد كلمة يسار", aliases: &["extend word left"], actions: &["@ctrl+shift+left"] },
    CmdEntry { label: "⎋ خروج", aliases: &["escape", "esc"], actions: &["@esc"] },
    CmdEntry { label: "⇤ بداية السطر", aliases: &["go line start", "line start", "go way", "head", "home"], actions: &["@home"] },
    CmdEntry { label: "⇥ نهاية السطر", aliases: &["go line end", "line end", "go end", "tail", "end"], actions: &["@end"] },
    CmdEntry { label: "⌂ أول الملف", aliases: &["go top", "file start"], actions: &["@ctrl+home"] },
    CmdEntry { label: "⌄ آخر الملف", aliases: &["go bottom", "file end"], actions: &["@ctrl+end"] },
    CmdEntry { label: "⇞ صفحة فوق", aliases: &["page up"], actions: &["@pgup"] },
    CmdEntry { label: "⇟ صفحة تحت", aliases: &["page down"], actions: &["@pgdn"] },
    CmdEntry { label: "() بين قوسين", aliases: &["parens", "inside parens"], actions: &["()", "@left"] },
    CmdEntry { label: "\"\" بين تنصيص", aliases: &["dubstring", "inside quotes"], actions: &["\"\"", "@left"] },
    CmdEntry { label: "[] بين معقوفين", aliases: &["brackets", "inside brackets"], actions: &["[]", "@left"] },
    CmdEntry { label: "{} بين حاصرتين", aliases: &["braces", "inside braces"], actions: &["{}", "@left"] },
    CmdEntry { label: "💾 حفظ", aliases: &["save"], actions: &["@ctrl+s"] },
    CmdEntry { label: "🔍 بحث", aliases: &["find"], actions: &["@ctrl+f"] },
    CmdEntry { label: "🔎 بحث في المشروع", aliases: &["find in project", "search project"], actions: &["@ctrl+shift+f"] },
    CmdEntry { label: "🔁 استبدال", aliases: &["replace"], actions: &["@ctrl+h"] },
    CmdEntry { label: "📍 اذهب لسطر", aliases: &["go to line", "jump to line"], actions: &["@ctrl+g"] },
    CmdEntry { label: "⚡ لوحة الأوامر", aliases: &["command palette"], actions: &["@ctrl+shift+p"] },
    CmdEntry { label: "📂 بحث سريع", aliases: &["quick open", "find file"], actions: &["@ctrl+p"] },
    CmdEntry { label: "◧ الشريط الجانبي", aliases: &["toggle sidebar", "sidebar"], actions: &["@ctrl+b"] },
    CmdEntry { label: "✨ تنسيق الكود", aliases: &["format code", "format document"], actions: &["@shift+alt+f"] },
    CmdEntry { label: "⧉ تكرار السطر", aliases: &["duplicate line", "clone line"], actions: &["@shift+alt+down"] },
    CmdEntry { label: "⬆ نقل السطر فوق", aliases: &["move line up"], actions: &["@alt+up"] },
    CmdEntry { label: "⬇ نقل السطر تحت", aliases: &["move line down"], actions: &["@alt+down"] },
    CmdEntry { label: "🎯 تحديد التكرار التالي", aliases: &["next match", "select next"], actions: &["@ctrl+d"] },
    CmdEntry { label: "◫ تقسيم المحرر", aliases: &["split editor"], actions: &["@ctrl+\\"] },
    CmdEntry { label: "💡 اقتراح", aliases: &["suggest", "autocomplete"], actions: &["@ctrl+space"] },
    CmdEntry { label: "▶ شغّل", aliases: &["run"], actions: &["@f5"] },
    CmdEntry { label: "🆕 تبويب جديد", aliases: &["new tab"], actions: &["@ctrl+t"] },
    CmdEntry { label: "❎ إغلاق تبويب", aliases: &["close tab", "close editor"], actions: &["@ctrl+w"] },
    CmdEntry { label: "🔎 تكبير", aliases: &["zoom in"], actions: &["@ctrl+plus"] },
    CmdEntry { label: "🔎 تصغير", aliases: &["zoom out"], actions: &["@ctrl+minus"] },
    CmdEntry { label: "🔎 حجم طبيعي", aliases: &["reset zoom"], actions: &["@ctrl+0"] },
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
    CmdEntry { label: "$ دولار", aliases: &["دولار", "علامة دولار"], actions: &["$"] },
    CmdEntry { label: "€ يورو", aliases: &["يورو", "علامة يورو"], actions: &["€"] },
    CmdEntry { label: "£ إسترليني", aliases: &["جنيه استرليني", "استرليني"], actions: &["£"] },
    CmdEntry { label: "… ثلاث نقاط", aliases: &["ثلاث نقاط", "نقاط متتالية"], actions: &["…"] },
    CmdEntry { label: "→ سهم يمين", aliases: &["سهم يمين"], actions: &["→"] },
    CmdEntry { label: "← سهم يسار", aliases: &["سهم يسار"], actions: &["←"] },
    CmdEntry { label: "() بين قوسين", aliases: &["بين قوسين", "parens"], actions: &["()", "@left"] },
    CmdEntry { label: "\"\" بين تنصيص", aliases: &["بين تنصيص", "dubstring"], actions: &["\"\"", "@left"] },
    CmdEntry { label: "[] بين معقوفين", aliases: &["بين معقوفين"], actions: &["[]", "@left"] },
    CmdEntry { label: "{} بين حاصرتين", aliases: &["بين حاصرتين"], actions: &["{}", "@left"] },
    CmdEntry { label: "«» بين تنصيص عربي", aliases: &["بين تنصيص عربي", "علامتي اقتباس"], actions: &["«»", "@left"] },
    CmdEntry { label: "↩ تراجع", aliases: &["تراجع", "هات اللي فات"], actions: &["@ctrl+z"] },
    CmdEntry { label: "⌫ امسح آخر كلمة", aliases: &["امسح آخر كلمة", "احذف آخر كلمة", "امسح كلمة", "احذف كلمة", "امسحلي كلمة", "scratch word", "chuck word"], actions: &["@ctrl+backspace"] },
    CmdEntry { label: "⌫ امسح حرف", aliases: &["امسح حرف", "احذف حرف"], actions: &["@backspace"] },
    CmdEntry { label: "⌫ امسح", aliases: &["امسح", "امسحلي"], actions: &["@backspace"] },
    CmdEntry { label: "⌫ امسح السطر", aliases: &["امسح السطر", "احذف السطر", "clear line"], actions: &["@home", "@shift+end", "@backspace"] },
    CmdEntry { label: "⌫ امسح الكل", aliases: &["امسح الكل", "احذف الكل", "امسح كل النص", "clear all"], actions: &["@ctrl+a", "@backspace"] },
    CmdEntry { label: "⬚ تحديد الكل", aliases: &["تحديد الكل", "حدد الكل", "تحدد الكل", "تحددي الكل", "select all"], actions: &["@ctrl+a"] },
    CmdEntry { label: "⧉ نسخ", aliases: &["انسخ", "انسخلي"], actions: &["@ctrl+c"] },
    CmdEntry { label: "📥 لصق", aliases: &["الصق"], actions: &["@ctrl+v"] },
    CmdEntry { label: "✂ قطع", aliases: &["قص"], actions: &["@ctrl+x"] },
    CmdEntry { label: "⏎ سطر جديد", aliases: &["سطر جديد", "انتر", "إنتر", "slap"], actions: &["@enter"] },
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
            "camel\npascal\nsnake\nconstant\nkebab\nslap\njunk\nchuck word\nclear line\n\
             clear all\nscratch that\ngo way\ngo end\nselect all\nselect line\npaste plain\n\
             zoom in\nzoom out\nsave\nfind\nreplace\ncomment\nrun\ncommand palette\n\
             quick open\nsidebar\nduplicate line\nnext match\nsplit editor\nparens\n\
             dubstring\nbrackets\nbraces\nsemicolon\ncolon\nfat arrow\nbacktick\n\
             stop dictation\ndictate mode\ncommand mode"
        }
        "command" => {
            "امسح\nامسح كلمة\nامسح السطر\nامسح الكل\nسطر جديد\nتحديد الكل\nتحديد السطر\n\
             انسخ\nالصق\nلصق بدون تنسيق\nقص\nتراجع\nإعادة\nاحفظ\nابحث\nاستبدل\n\
             كبر النافذة\nصغر النافذة\nنافذة يمين\nنافذة يسار\nمدير المهام\nتبويب جديد\n\
             اغلق تبويب\nتحديث\nتطبيق آخر\nكبر الخط\nصغر الخط\nslap\nchuck word\n\
             clear line\nscratch that\nsnap left\nsnap right\nmaximize\nminimize\n\
             new tab\nclose tab\nوضع الإملاء\nوضع الكود\nإيقاف\nنام\nاصحى"
        }
        _ => {
            "مسافة\nسطر جديد\nامسح\nامسح كلمة\nامسح آخر كلمة\nامسح آخر جملة\nامسح السطر\n\
             امسح الكل\nتراجع\nانسخ\nالصق\nبين قوسين\nبين تنصيص\nفاصلة\nنقطة\n\
             علامة استفهام\nعلامة تعجب\nscratch that\nslap\nوضع الأوامر\nوضع الكود\n\
             إيقاف\nنام\nاصحى"
        }
    }
}
