"""أوامر صوتية مغلقة — تطبيع عربي + مطابقة + تنفيذ عبر `SendInput`.

**لماذا مفردات مغلقة؟** أحداث tinyasr لا تحوي «ثقة» لكلمة (فقط `start`/`end`
و`tipeou` لنهاية الجملة)، فلا سبيل لعتبة ثقة. لذا نعتمد:
1. جدول أوامر مُغلق (أسفله) لا لغة مفتوحة
2. تطبيع عربي: إزالة التشكيل وعلامات الهمزة، توحيد أ/إ/آ وة/ه وى/ي
3. مطابقة **كاملة** أولًا (`==` أو انتهاء النص على الأمر)، ثم مطابقة قريبة
   (مسافة تحرير ≤ 1) **للمقطع نفسه فقط** حتى لا يُنفَّذ أمر من كلام عابر
4. **العرض قبل التنفيذ** مسؤولية الواجهة (`Api._command`) — هنا التنفيذ فقط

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
    ("⌫ امسح كلمة", ["امسح كلمة", "امسح الكلمة", "احذف كلمة", "امسح كلمتين"],
     ["@ctrl+backspace"]),
    ("⌫ امسح الكل", ["امسح الكل", "امسح كل شيء", "امسح النص"],
     ["@ctrl+a", "@delete"]),
    ("⏎ سطر جديد", ["سطر جديد", "سطر تحت", "انزل سطر"], ["@enter"]),
    ("⏎ أسطر جديدة", ["اكتب سطر", "سطرين", "اكتب سطرين"], ["@enter", "@enter"]),
    ("⬚ تحديد الكل", ["حدد الكل", "تحديد الكل", "حدد كل النص"], ["@ctrl+a"]),

    # --- لوحات المفاتيح ---
    ("⧉ نسخ", ["انسخ", "نسخ", "خُذ نسخة"], ["@ctrl+c"]),
    ("📥 لصق", ["الصق", "لصق", "الصق هنا"], ["@ctrl+v"]),
    ("✂ قطع", ["قص", "قطّع"], ["@ctrl+x"]),
    ("↩ تراجع", ["تراجع", "ارجع", "تراجع عن"], ["@ctrl+z"]),
    ("↪ إعادة", ["اعاده", "أعد", "إعادة"], ["@ctrl+y"]),

    # --- رموز (تُكتب يونيكود — لا تعتمد على تخطيط لوحة المفاتيح) ---
    ("␣ مسافة", ["مسافة"], [" "]),
    ('" علامة تنصيص', ["علامة تنصيص", "نصيص", "علامة اقتباس"], ['"']),
    ("· نقطة", ["نقطة"], ["."]),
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
    ("؛ فاصلة منقوطة", ["semicolon", "semi colon"], [";"]),
    (": نقطتان", ["colon"], [":"]),
    ("، فاصلة", ["comma"], [","]),
    (". نقطة", ["period", "dot"], ["."]),
    ("{ قوس مفتوح", ["open brace", "left brace", "curly open"], ["{"]),
    ("} قوس مغلق", ["close brace", "right brace", "curly close"], ["}"]),
    ("( قوس فتح", ["open paren", "left paren"], ["("]),
    (" ) قوس إغلاق", ["close paren", "right paren"], [")"]),
    ("[ قوس معقوف فتح", ["open bracket", "left bracket"], ["["]),
    ("] قوس معقوف إغلاق", ["close bracket", "right bracket"], ["]"]),
    ("→ سهم", ["arrow", "dash arrow", "hyphen arrow"], ["->"]),
    ("⇒ سهم مزدوج", ["fat arrow", "arrow equals", "equals arrow"], ["=>"]),
    ("= يساوي", ["equals", "equal sign"], ["="]),
    ("_ شرطة سفلية", ["underscore"], ["_"]),
    ('" علامة اقتباس', ["double quote", "quote"], ['"']),
    ("' اقتباس مفرد", ["single quote"], ["'"]),
    ("/ شرطة مائل", ["slash", "forward slash"], ["/"]),
    ("\\ شرطة عكسية", ["backslash"], ["\\"]),
    ("+ زائد", ["plus"], ["+"]),
    ("- ناقص", ["minus", "dash", "hyphen"], ["-"]),
    ("* نجمة", ["star", "asterisk", "times"], ["*"]),
    ("& et", ["ampersand"], ["&"]),
    ("| خط", ["pipe", "vertical bar"], ["|"]),
    ("$ دولار", ["dollar", "dollar sign"], ["$"]),
    ("# مربع", ["hash", "pound", "number sign"], ["#"]),
    ("@ شروطة", ["at sign", "at"], ["@"]),
    ("؟ استفهام", ["question mark"], ["?"]),
    ("! تعجب", ["exclamation", "exclamation mark", "bang"], ["!"]),
    ("% نسبة", ["percent"], ["%"]),
    ("~ موجة", ["tilde"], ["~"]),

    # --- تحرير ومفاتيح --- #
    ("⏎ سطر جديد", ["new line", "newline", "enter", "line break"], ["@enter"]),
    ("␣ مسافة", ["space"], [" "]),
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
    best: tuple[int, int, str, list[str]] | None = None
    for label, aliases, actions in table:
        for alias in aliases:
            na = normalize(alias)
            if not na or abs(len(buf) - len(na)) > 1:
                continue
            d = _distance(buf, na)
            if d <= 1 and (best is None or d < best[0] or (d == best[0] and len(na) < best[1])):
                best = (d, len(na), label, actions)
    if best is not None:
        return best[2], best[3]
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
