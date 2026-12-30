"""أوامر صوتية مغلقة — تطبيع عربي + مطابقة + تنفيذ عبر `SendInput`.

**لماذا مفردات مغلقة؟** أحداث tinyasr لا تحوي «ثقة» لكلمة (فقط `start`/`end`
و`tipeou` لنهاية الجملة)، فلا سبيل لعتبة ثقة. لذا نعتمد:
1. ثلاثة جداول مُغلقة (أسفله) لا لغة مفتوحة:
   `COMMANDS` (وضع الأوامر) · `CODE` (وضع الكود) · `SYMBOLS` (رموز الإملاء)
   + `META` (أوامر النظام: أوضاع/لغات/إيقاف تعمل في كل الأوضاع)
2. تطبيع عربي: إزالة التشكيل وعلامات الهمزة، توحيد أ/إ/آ وة/ه وى/ي
3. مطابقة **كاملة** أولًا (`==` أو انتهاء النص على الأمر)، ثم مطابقة قريبة
   (مسافة تحرير ≤ 1) **للمقطع نفسه وكلمات ≥4 حروف فقط** حتى لا يُنفَّذ أمر
   من كلام عابر («حدد» كانت تُطابَق «حدث» فتنفّذ F5)
4. `SYMBOLS` و`META` في وضع الإملاء: **تامة حصريًا** + نافذة إلغاء 400ms
   في الواجهة — صمت = تنفيذ، وكلام متابَع = كان إملاءً حرفيًا
5. **العرض قبل التنفيذ** مسؤولية الواجهة (`Api._command`) — هنا التنفيذ فقط

التنفيذ كله عبر `app.sendinput` — بلا تبعيات وبلا حافظة.
"""

from __future__ import annotations

import re
from typing import Any

# --- التطبيع ------------------------------------------------------------ #
_TASHKEEL = re.compile(r"[ً-ْٰـ]")  # تشكيل + مدّ + تطويل
_PUNCT = re.compile(r"[^\w\s]", re.UNICODE)
_MAP = str.maketrans({
    "أ": "ا", "إ": "ا", "آ": "ا",  # ألف
    "ة": "ه",                      # تاء مربوطة → هاء
    "ى": "ي",                      # ألف مقصورة → ياء
    "ؤ": "و", "ئ": "ي", "ء": "",   # همزات
    "ٰ": "", "ـ": "",
})


def normalize(text: str) -> str:
    """تطبيع النص العربي للمطابقة — بلا تشكيل وبلا تنويعات إملائية."""
    s = (text or "").strip().lower().translate(_MAP)
    s = _TASHKEEL.sub("", s)
    s = _PUNCT.sub(" ", s)
    return re.sub(r"\s+", " ", s).strip()


def _distance(a: str, b: str) -> int:
    """مسافة تحرير صغيرة (لنصوص قصيرة — لا نحتاج مكتبة خارجية)."""
    if a == b:
        return 0
    if abs(len(a) - len(b)) > 1:
        return 99
    prev = list(range(len(b) + 1))
    for i, ca in enumerate(a, 1):
        cur = [i]
        for j, cb in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (ca != cb)))
        prev = cur
    return prev[-1]


# --- الجدول ------------------------------------------------------------- #
# (الاسم المعروض، [صيغ النطق، ...], [إجراءات، ...])
# الإجراء: "@مفتاح" أو "@ctrl+حرف" للأحداث المفتاحية، أو نصّ صريح للكتابة
COMMANDS: list[tuple[str, list[str], list[str]]] = [
    # --- تحرير ---
    ("⌫ امسح", ["امسح", "احذف", "امسح حرف"], ["@backspace"]),
    ("⌫ امسح كلمة", ["امسح كلمة", "امسح الكلمة", "احذف كلمة", "امسح كلمتين",
                      "امسح آخر كلمة", "احذف آخر كلمة"],
     ["@ctrl+backspace"]),
    ("⌫ امسح الكل", ["امسح الكل", "امسح كل شيء", "امسح النص"],
     ["@ctrl+a", "@delete"]),
    ("⏎ سطر جديد", ["سطر جديد", "سطر تحت", "انزل سطر", "انتر"], ["@enter"]),
    ("⏎ أسطر جديدة", ["اكتب سطر", "سطرين", "اكتب سطرين"], ["@enter", "@enter"]),
    ("⬚ تحديد الكل", ["حدد الكل", "تحديد الكل", "تحدد الكل", "تحددي الكل", "حدد كل النص"],
     ["@ctrl+a"]),
    ("⬚ تحديد السطر", ["حدد السطر", "تحديد السطر"], ["@home", "@shift+end"]),

    # --- تنقّل (صيغ مستوحاة من core/edit في تالون) --- #
    ("⇤ بداية السطر", ["بداية السطر"], ["@home"]),
    ("⇥ نهاية السطر", ["نهاية السطر"], ["@end"]),
    ("⌂ بداية الملف", ["بداية الملف"], ["@ctrl+home"]),
    ("⌄ آخر الملف", ["آخر الملف"], ["@ctrl+end"]),
    ("⇞ صفحة فوق", ["صفحة فوق"], ["@pgup"]),
    ("⇟ صفحة تحت", ["صفحة تحت"], ["@pgdn"]),
    ("⬅ كلمة يسار", ["كلمة يسار"], ["@ctrl+left"]),
    ("➡ كلمة يمين", ["كلمة يمين"], ["@ctrl+right"]),
    ("⎋ خروج", ["خروج"], ["@esc"]),

    # --- لوحات المفاتيح ---
    ("⧉ نسخ", ["انسخ", "نسخ", "خُذ نسخة"], ["@ctrl+c"]),
    ("📥 لصق", ["الصق", "لصق", "الصق هنا"], ["@ctrl+v"]),
    ("✂ قطع", ["قص", "قطّع"], ["@ctrl+x"]),
    ("↩ تراجع", ["تراجع", "ارجع", "تراجع عن"], ["@ctrl+z"]),
    ("↪ إعادة", ["اعاده", "أعد", "إعادة"], ["@ctrl+y"]),

    # --- رموز (تُكتب يونيكود — لا تعتمد على تخطيط لوحة المفاتيح) ---
    ("␣ مسافة", ["مسافة", "سبيس", "فراغ", "مسافة واحدة"], ["@space"]),
    ('" علامة تنصيص', ["علامة تنصيص", "نصيص", "علامة اقتباس"], ['"']),
    ("· نقطة", ["نقطة"], ["."]),
    ("، فاصلة", ["فاصلة"], [","]),
    ("= يساوي", ["يساوي", "تساوي"], ["="]),
    ("() قوسين", ["قوسين"], ["()"]),
    ("؟ استفهام", ["علامة استفهام", "استفهام"], ["؟"]),

    # --- تطبيقات ---
    ("🆕 تبويب جديد", ["تبويب جديد", "افتح تبويب"], ["@ctrl+t"]),
    ("❎ إغلاق تبويب", ["اغلق تبويب", "إغلاق تبويب"], ["@ctrl+w"]),
    ("🔄 تحديث", ["تحديث", "جدد", "حدث"], ["@f5"]),
    ("🔁 تطبيق آخر", ["تطبيق آخر", "بدّل", "تبديل", "التطبيق الآخر"], ["@alt+tab"]),
]

# --- جدول وضع الكود (إنجليزي — الجلسة تُشغَّل بـ`en`) --------------------- #
# مطابقة تامة فقط (انظر `match`) — الأسماء تُكتب فعلًا في المحرّر.
CODE: list[tuple[str, list[str], list[str]]] = [
    # --- رموز (تُكتب يونيكود — لا تخطيط لوحة المفاتيح) --- #
    # الصيغ مُثبّرة من `core/keys/symbols.py` في مستودع تالون (MIT).
    ("؛ فاصلة منقوطة", ["semicolon", "semi colon", "semi"], [";"]),
    (": نقطتان", ["colon"], [":"]),
    ("، فاصلة", ["comma", "coma"], [","]),
    (". نقطة", ["period", "dot", "point", "full stop"], ["."]),
    ("{ قوس مفتوح", ["open brace", "left brace", "curly open", "brace"], ["{"]),
    ("} قوس مغلق", ["close brace", "right brace", "curly close"], ["}"]),
    ("( قوس فتح", ["open paren", "left paren"], ["("]),
    (" ) قوس إغلاق", ["close paren", "right paren"], [")"]),
    ("[ قوس معقوف فتح", ["open bracket", "left bracket", "square", "left square"], ["["]),
    ("] قوس معقوف إغلاق", ["close bracket", "right bracket", "right square"], ["]"]),
    ("< زاوية مفتوحة", ["angle", "left angle", "less than", "open angle"], ["<"]),
    ("> زاوية مغلقة", ["right angle", "greater than", "rangle", "close angle"], [">"]),
    ("→ سهم", ["arrow", "dash arrow", "hyphen arrow"], ["->"]),
    ("⇒ سهم مزدوج", ["fat arrow", "arrow equals", "equals arrow"], ["=>"]),
    ("= يساوي", ["equals", "equal sign"], ["="]),
    ("_ شرطة سفلية", ["underscore", "down score"], ["_"]),
    ('" علامة اقتباس', ["double quote", "quote", "dub quote"], ['"']),
    ("' اقتباس مفرد", ["single quote", "apostrophe"], ["'"]),
    ("` شرطة علوية", ["back tick", "backtick", "grave"], ["`"]),
    ("^ علامة القوة", ["caret"], ["^"]),
    ("/ شرطة مائل", ["slash", "forward slash"], ["/"]),
    ("\\ شرطة عكسية", ["backslash"], ["\\"]),
    ("+ زائد", ["plus"], ["+"]),
    ("- ناقص", ["minus", "dash", "hyphen"], ["-"]),
    ("* نجمة", ["star", "asterisk", "times"], ["*"]),
    ("& وصل", ["ampersand", "and sign"], ["&"]),
    ("| خط", ["pipe", "vertical bar"], ["|"]),
    ("$ دولار", ["dollar", "dollar sign"], ["$"]),
    ("£ إسترليني", ["pound", "pound sign"], ["£"]),
    ("€ يورو", ["euro", "euro sign"], ["€"]),
    ("# مربع", ["hash", "number sign", "hash sign", "pound key"], ["#"]),
    ("@ شروطة", ["at sign", "at", "at symbol"], ["@"]),
    ("؟ استفهام", ["question mark", "question"], ["?"]),
    ("! تعجب", ["exclamation", "exclamation mark", "exclamation point", "bang"], ["!"]),
    ("% نسبة", ["percent", "percent sign"], ["%"]),
    ("~ موجة", ["tilde"], ["~"]),
    ("° درجة", ["degree", "degrees"], ["°"]),

    # --- تحرير ومفاتيح --- #
    ("⏎ سطر جديد", ["new line", "newline", "enter", "line break"], ["@enter"]),
    ("␣ مسافة", ["space", "spacebar"], ["@space"]),
    ("⇥ تبويب", ["tab"], ["@tab"]),
    ("↩ تراجع", ["undo"], ["@ctrl+z"]),
    ("↪ إعادة", ["redo"], ["@ctrl+y"]),
    ("⧉ نسخ", ["copy"], ["@ctrl+c"]),
    ("📥 لصق", ["paste"], ["@ctrl+v"]),
    ("✂ قطع", ["cut"], ["@ctrl+x"]),
    ("⌫ امسح كلمة", ["delete word", "backspace word"], ["@ctrl+backspace"]),
    ("⌫ امسح سطر", ["delete line"], ["@ctrl+shift+k"]),
    ("⬚ تحديد الكل", ["select all"], ["@ctrl+a"]),
    ("↩ ارجع لفوق", ["previous line", "line up"], ["@up"]),

    # --- تنقّل (صيغ مستوحاة من core/edit في تالون) --- #
    ("⎋ خروج", ["escape", "esc"], ["@esc"]),
    ("⇤ بداية السطر", ["go line start", "line start", "head", "home"], ["@home"]),
    ("⇥ نهاية السطر", ["go line end", "line end", "tail", "end"], ["@end"]),
    ("⌂ أول الملف", ["go top", "file start", "go way up"], ["@ctrl+home"]),
    ("⌄ آخر الملف", ["go bottom", "file end", "go way down"], ["@ctrl+end"]),
    ("⇞ صفحة فوق", ["page up", "go page up"], ["@pgup"]),
    ("⇟ صفحة تحت", ["page down", "go page down"], ["@pgdn"]),
    ("⬆ اذهب لأعلى", ["go up", "arrow up"], ["@up"]),
    ("⬇ اذهب لأسفل", ["go down", "arrow down"], ["@down"]),
    ("⬅ اذهب لليسار", ["go left", "arrow left"], ["@left"]),
    ("➡ اذهب لليمين", ["go right", "arrow right"], ["@right"]),
    ("⬅ كلمة يسار", ["word left"], ["@ctrl+left"]),
    ("➡ كلمة يمين", ["word right"], ["@ctrl+right"]),
    ("⇥ إزاحة", ["indent"], ["@tab"]),
    ("⇤ تراجع إزاحة", ["outdent", "indent less"], ["@shift+tab"]),

    # --- أوامر المحرر --- #
    ("💾 حفظ", ["save"], ["@ctrl+s"]),
    ("🔍 بحث", ["find"], ["@ctrl+f"]),
    ("🔁 استبدال", ["replace"], ["@ctrl+h"]),
    ("📍 اذهب لسطر", ["go to line", "jump to line"], ["@ctrl+g"]),
    ("✨ أكمل", ["complete", "accept", "suggestion"], ["@tab"]),
    ("💡 اقتراح", ["suggest", "autocomplete", "intellisense"], ["@ctrl+space"]),
    ("▶ شغّل", ["run"], ["@f5"]),
    ("🆕 تبويب جديد", ["new tab"], ["@ctrl+t"]),
    ("❎ إغلاق تبويب", ["close tab"], ["@ctrl+w"]),
    ("🔁 تبويب التالي", ["next tab"], ["@ctrl+tab"]),
    ("💬 تعليق", ["comment", "toggle comment"], ["@ctrl+/"]),
    ("⬆ سطر فوق", ["new line above"], ["@ctrl+shift+enter"]),
    ("📋 نسخ السطر", ["clone line"], ["@shift+alt+down"]),
    ("⏎ سطر بعد اللصق", ["paste enter"], ["@ctrl+v", "@enter"]),
]

# --- جدول رموز وضع الإملاء ------------------------------------------------ #
# مطابقة **تامة فقط** على المقطع الواحد (انظر `match_symbol`)، مع نافذة
# إلغاء 400ms في `Api._dictate_write`: صمت = رمز، وكلام متابَع = الكلمة
# حرفيًا — فلا تُسرق عبارة من النثر («نقطة» وحدها قد تكون بداية جملة).
SYMBOLS: list[tuple[str, list[str], list[str]]] = [
    ("= يساوي", ["يساوي", "تساوي"], ["="]),
    ("· نقطة", ["نقطة"], ["."]),
    ("، فاصلة", ["فاصلة"], [","]),
    ("- شرطة", ["شرطة", "ناقص"], ["-"]),
    ("* نجمة", ["نجمة"], ["*"]),
    ("/ شرطة مائلة", ["شرطة مائلة"], ["/"]),
    (": قولون", ["قولون"], [":"]),
    ("؛ فاصلة منقوطة", ["فاصلة منقوطة"], [";"]),
    ("؟ استفهام", ["سؤال", "استفهام", "علامة استفهام"], ["?"]),
    ("! تعجب", ["تعجب", "علامة تعجب"], ["!"]),
    ("() قوسين", ["قوسين"], ["()"]),
    ('" اقتباس', ["علامة تنصيص", "اقتباس", "نصيص"], ['"']),
    ("% نسبة", ["نسبة"], ["%"]),
    ("+ زائد", ["زائد"], ["+"]),
    ("_ شرطة سفلية", ["شرطة سفلية"], ["_"]),
    ("| خط عمودي", ["خط عمودي"], ["|"]),
    ("# مربع", ["مربع"], ["#"]),
    ("& علامة وصل", ["علامة وصل"], ["&"]),
    ("@ شروطة", ["آت", "علامة آت", "ات"], ["@"]),
    ("\\ شرطة عكسية", ["شرطة عكسية"], ["\\"]),
    ("~ موجة", ["موجة"], ["~"]),
    ("< أصغر", ["أصغر"], ["<"]),
    ("> أكبر", ["أكبر"], [">"]),
    ("↩ تراجع", ["تراجع"], ["@ctrl+z"]),
    ("⌫ امسح آخر كلمة", ["امسح آخر كلمة", "احذف آخر كلمة", "امسح كلمة", "احذف كلمة"],
     ["@ctrl+backspace"]),
    ("⌫ امسح حرف", ["امسح حرف", "احذف حرف"], ["@backspace"]),
    ("⌫ امسح", ["امسح"], ["@backspace"]),
    ("⌫ امسح السطر", ["امسح السطر", "احذف السطر"], ["@home", "@shift+end", "@backspace"]),
    ("⌫ امسح الكل", ["امسح الكل", "احذف الكل", "امسح كل النص"], ["@ctrl+a", "@backspace"]),
    ("⬚ تحديد الكل", ["تحديد الكل", "حدد الكل", "تحدد الكل", "تحددي الكل"], ["@ctrl+a"]),
    ("⧉ نسخ", ["انسخ"], ["@ctrl+c"]),
    ("📥 لصق", ["الصق"], ["@ctrl+v"]),
    ("✂ قطع", ["قص"], ["@ctrl+x"]),
    ("⏎ سطر جديد", ["سطر جديد", "انتر", "إنتر"], ["@enter"]),
    ("␣ مسافة", ["مسافة", "سبيس", "فراغ"], ["@space"]),
]

# --- أوامر النظام: أوضاع + لغات + إيقاف (تعمل في كل الأوضاع) -------------- #
# (الاسم المعروض, الصيغ, النوع, القيمة) — النوع: mode / lang / stop.
# في الإملاء والكود: مطابقة تامة؛ في وضع الأوامر: تتابع كالجدول العادي.
META: list[tuple[str, list[str], str, str]] = [
    (
        "🎛️ وضع الأوامر",
        ["وضع الأوامر", "أوامر", "command mode", "commands mode"],
        "mode",
        "command",
    ),
    (
        "✍️ وضع الإملاء",
        ["وضع الإملاء", "إملاء", "dictate mode", "dictation mode"],
        "mode",
        "dictate",
    ),
    (
        "⌨️ وضع الكود",
        ["وضع الكود", "كود", "code mode"],
        "mode",
        "code",
    ),
    (
        "🌐 العربية",
        ["العربية", "عربي", "حول عربي", "switch to arabic", "arabic"],
        "lang",
        "ar",
    ),
    (
        "🌐 الإنجليزية",
        ["الإنجليزية", "إنجليزي", "حول إنجليزي", "switch to english", "english"],
        "lang",
        "en",
    ),
    (
        "⏹️ إيقاف",
        [
            "إيقاف", "إيكاف", "وقف الإملاء", "إيقاف الإملاء",
            "stop dictation", "stop listening",
        ],
        "stop",
        "",
    ),
]


def match(heard: str, mode: str = "command") -> tuple[str, list[str]] | None:
    """يُطابق ما سُمع بجدول الأوامر. يُرجع (الاسم المعروض، الإجراءات) أو None.

    `mode="command"` → الجدول العربي (يُطابق على تتابع النص: «تمام انسخ»).
    `mode="code"`    → جدول الكود الإنجليزي **مطابقة تامة فقط** — لأن النص في
    وضع الكود يُكتب فعلًا، فمطابقة التتابع («...save») كانت تنفّذ أمرًا في
    وسط جملة مكتوبة مثل `x = run`.
    """
    buf = normalize(heard)
    if not buf:
        return None
    table = CODE if mode == "code" else COMMANDS
    endswith_ok = mode != "code"

    # 1) مطابقة كاملة — النص كله هو الأمر، أو (في وضع الأوامر) ينتهي عليه
    for label, aliases, actions in table:
        for alias in aliases:
            na = normalize(alias)
            if not na:
                continue
            if buf == na or (endswith_ok and buf.endswith(" " + na)):
                return label, actions

    # 2) مطابقة قريبة — للمقطع نفسه فقط (طول قريب + مسافة ≤ 1)
    #    كلمات <4 حروف لا تُطابَق قريبة أبدًا: «حدد» كانت تُطابَق «حدث»
    #    (مسافة 1) فتنفّذ F5 — المطابقة التامة تكفي للقصيرة.
    best: tuple[int, int, str, list[str]] | None = None
    for label, aliases, actions in table:
        for alias in aliases:
            na = normalize(alias)
            if not na or len(na) < 4 or len(buf) < 4:
                continue
            if abs(len(buf) - len(na)) > 1:
                continue
            d = _distance(buf, na)
            if d <= 1 and (best is None or d < best[0] or (d == best[0] and len(na) < best[1])):
                best = (d, len(na), label, actions)
    if best is not None:
        return best[2], best[3]
    return None


def match_symbol(heard: str) -> tuple[str, list[str]] | None:
    """رموز وأوامر تعديل وضع الإملاء — تامة للمفردة، وتسامح حرف واحد للطويلة.

    الكلمة الواحدة («يساوي») تُطابَق **تامة فقط** حتى لا تُسرق من النثر.
    أما الأوامر متعددة الكلمات الطويلة («امسح آخر كلمة» ≥ 8 حروف) فتسمح
    بتباعد حرف واحد («انسح آخر كلمة») لتعويض أخطاء النطق الطفيفة.
    """
    buf = normalize(heard)
    if not buf:
        return None
    for label, aliases, actions in SYMBOLS:
        for alias in aliases:
            if buf == normalize(alias):
                return label, actions
    # تسامح حرف واحد للأوامر متعددة الكلمات فقط
    if len(buf.split()) >= 2 and len(buf) >= 8:
        best: tuple[int, str, list[str]] | None = None
        for label, aliases, actions in SYMBOLS:
            for alias in aliases:
                na = normalize(alias)
                if len(na.split()) < 2 or len(na) < 8 or abs(len(buf) - len(na)) > 1:
                    continue
                d = _distance(buf, na)
                if d == 1 and (best is None or d < best[0]):
                    best = (d, label, actions)
        if best is not None:
            return best[1], best[2]
    return None


def match_meta(heard: str, mode: str = "command") -> tuple[str, str, str] | None:
    """أوامر النظام (أوضاع/لغات/إيقاف) — تُفحص قبل الجداول في كل الأوضاع.

    يُرجع (الاسم المعروض, النوع, القيمة). `mode="command"` يسمح بالمطابقة
    على تتابع النص («تمام أوامر») كبقية جدول الأوامر؛ الإملاء والكود: تامة.
    """
    buf = normalize(heard)
    if not buf:
        return None
    endswith_ok = mode == "command"
    for label, aliases, kind, value in META:
        for alias in aliases:
            na = normalize(alias)
            if not na:
                continue
            if buf == na or (endswith_ok and buf.endswith(" " + na)):
                return label, kind, value
    return None


def execute(actions: list[str]) -> bool:
    """تنفيذ إجراءات أمر — مفاتيح عبر SendInput ونصوص عبر الكتابة المباشرة."""
    from app import sendinput

    ok = True
    for act in actions:
        if act.startswith("@"):
            keys = [k for k in act[1:].split("+") if k]
            if not sendinput.send_chord(keys):
                ok = False
        elif not sendinput.type_text(act):
            ok = False
    return ok


def all_aliases() -> list[str]:
    """كل الصيغ المقبولة — للعرض في الإعدادات لاحقًا."""
    return [a for _, aliases, _ in COMMANDS for a in aliases]


def table() -> list[dict[str, Any]]:
    """جدول الأوامر للواجهة."""
    return [{"label": l, "aliases": a} for l, a, _ in COMMANDS]


# تلميحات سياق خفيفة لرفع دقة التقاط الأوامر في `ContextGraph` (بلا تدريب وبلا إبطاء)
_HINT_DICTATE: tuple[str, ...] = (
    "مسافة", "سبيس", "سطر جديد", "امسح", "امسح كلمة", "امسح آخر كلمة",
    "امسح السطر", "امسح الكل", "تراجع", "نسق النص", "رتب النص",
    "قسم فقرات", "سطر واحد", "فاصلة", "نقطة", "علامة استفهام",
    "علامة تعجب", "وضع الأوامر", "وضع الكود", "إيقاف", "نام", "اصحى",
)
_HINT_CODE: tuple[str, ...] = (
    "camel", "camel case", "pascal", "snake", "snake case", "constant",
    "kebab", "dot case", "slash path", "smash", "uppercase", "lowercase",
    "space", "newline", "enter", "tab", "undo", "redo", "copy", "paste",
    "delete word", "delete line", "select all", "save", "find", "replace",
    "comment", "run", "semicolon", "colon", "comma", "period", "underscore",
    "open paren", "close paren", "open brace", "close brace", "fat arrow",
    "backtick", "stop dictation", "dictate mode", "command mode",
)


def context_hints(mode: str) -> str:
    """عبارات موجَّهة لـ `ContextGraph` حسب الوضع الحالي لتحسين الالتقاط."""
    if mode == "code":
        return "\n".join(_HINT_CODE)
    if mode == "command":
        seen: list[str] = []
        for _lbl, aliases, _acts in COMMANDS:
            for a in aliases[:2]:
                if a not in seen:
                    seen.append(a)
        for extra in ("نسق النص", "رتب النص", "قسم فقرات", "سطر واحد",
                      "وضع الإملاء", "وضع الكود", "إيقاف", "نام", "اصحى"):
            if extra not in seen:
                seen.append(extra)
        return "\n".join(seen[:64])
    return "\n".join(_HINT_DICTATE)
