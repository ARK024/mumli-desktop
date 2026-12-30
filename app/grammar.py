"""محرّك قواعد أوامر ديناميكي (بصيغة تالون ودراغون) يفهم الأرقام والتكرار.

بدل كتابة عشرات الأوامر الثابتة، يحلّل هذا المحرّك العبارة إلى فعل + عدد:
- «امسح ٣ كلمات» / «امسح تلات كلمات» / «delete 3 words»
- «تراجع مرتين» / «تراجع ٤ مرات» / «undo 4 times»
- «انزل ٥ سطور» / «اطلع ٣ سطور» / «سطرين»
- «كلمة يمين ٣» / «٣ كلمات يسار»
- «تبويب رقم ٤» (Ctrl+4)
- «علي الصوت ٥» / «وطي الصوت ٤»
- «كرّر ٣ مرات» / «تاني مرتين»
- «حرف ألف» / «letter alpha»

الأمان: يطابق **العبارة كاملة فقط** (مع تسامح حرف واحد في الأوامر غير الرقمية
لا يمسّ الكلام العادي مثل «اشتريت 3 كلمات» أو «عندي 5 سطور»).
"""

from __future__ import annotations

import re
from dataclasses import dataclass

from app.commands import normalize

# حد أقصى آمن للتكرار لمنع مسح/ضغط مئات المرات بالغلط
MAX_REPEAT = 20

_ARABIC_INDIC = str.maketrans("٠١٢٣٤٥٦٧٨٩", "0123456789")

_NUM_WORDS: dict[str, int] = {
    "واحد": 1, "واحده": 1, "مره": 1, "one": 1, "once": 1,
    "اثنين": 2, "اتنين": 2, "اثنان": 2, "مرتين": 2, "two": 2, "twice": 2,
    "ثلاثه": 3, "تلاته": 3, "ثلاث": 3, "تلات": 3, "three": 3,
    "اربعه": 4, "اربع": 4, "four": 4,
    "خمسه": 5, "خمس": 5, "five": 5,
    "سته": 6, "ست": 6, "six": 6,
    "سبعه": 7, "سبع": 7, "seven": 7,
    "ثمانيه": 8, "تمانيه": 8, "ثماني": 8, "تماني": 8, "eight": 8,
    "تسعه": 9, "تسع": 9, "nine": 9,
    "عشره": 10, "عشر": 10, "ten": 10,
}

# تهجئة الحروف العربية والإنجليزية (NATO)
AR_LETTERS: dict[str, str] = {
    "الف": "ا", "همزه": "أ", "باء": "ب", "تاء": "ت", "ثاء": "ث",
    "جيم": "ج", "حاء": "ح", "خاء": "خ", "دال": "د", "ذال": "ذ",
    "راء": "ر", "زاي": "ز", "زين": "ز", "سين": "س", "شين": "ش",
    "صاد": "ص", "ضاد": "ض", "طاء": "ط", "ظاء": "ظ", "عين": "ع",
    "غين": "غ", "فاء": "ف", "قاف": "ق", "كاف": "ك", "لام": "ل",
    "ميم": "م", "نون": "ن", "هاء": "ه", "واو": "و", "ياء": "ي",
}
EN_PHONETIC: dict[str, str] = {
    "alpha": "a", "bravo": "b", "charlie": "c", "delta": "d", "echo": "e",
    "foxtrot": "f", "golf": "g", "hotel": "h", "india": "i", "juliet": "j",
    "kilo": "k", "lima": "l", "mike": "m", "november": "n", "oscar": "o",
    "papa": "p", "quebec": "q", "romeo": "r", "sierra": "s", "tango": "t",
    "uniform": "u", "victor": "v", "whiskey": "w", "xray": "x", "x ray": "x",
    "yankee": "y", "zulu": "z",
}


@dataclass(frozen=True)
class GrammarAction:
    """ناتج التحليل المنظّم لأمر ديناميكي."""

    kind: str                  # "chord" | "repeat_last" | "spell" | "scroll"
    label: str                 # وصف عربي قصير للعرض
    keys: tuple[str, ...] = () # مثل ("ctrl", "backspace")
    count: int = 1             # عدد مرات التنفيذ (1..MAX_REPEAT)
    text: str = ""             # للتهجئة


def parse_number(token: str) -> int | None:
    """تحويل رقم أو كلمة رقمية (عربي/مصري/إنجليزي) إلى عدد صحيح."""
    t = (token or "").strip().translate(_ARABIC_INDIC)
    if not t:
        return None
    if t.isdigit():
        n = int(t)
        return max(1, min(MAX_REPEAT, n)) if n >= 1 else None
    return _NUM_WORDS.get(t)


def match_spell_letter(norm: str) -> str | None:
    """مطابقة «حرف ألف» أو «letter alpha» إلى الحرف نفسه."""
    for prefix in ("حرف ", "letter ", "spell "):
        if norm.startswith(prefix):
            name = norm[len(prefix):].strip()
            if name in AR_LETTERS:
                return AR_LETTERS[name]
            if name in EN_PHONETIC:
                return EN_PHONETIC[name]
            if len(name) == 1 and name.isalpha():
                return name
    return None


def _extract_count(tokens: list[str]) -> tuple[int, list[str]] | None:
    """استخراج العدد من القائمة وإرجاع (العدد, باقي الكلمات) أو None."""
    for i, tok in enumerate(tokens):
        n = parse_number(tok)
        if n is not None:
            rest = [t for j, t in enumerate(tokens) if j != i]
            return n, rest
    return None


# (مجموعات الصيغ المقبولة بعد نزع الرقم, اسم العرض, نوع, المفاتيح)
_RULES: list[tuple[frozenset[str], str, str, tuple[str, ...]]] = [
    # --- حذف ---
    (
        frozenset({
            "امسح كلمات", "امسح كلمه", "احذف كلمات", "احذف كلمه",
            "امسح اخر كلمات", "امسح اخر كلمه", "احذف اخر كلمات",
            "delete words", "delete word", "backspace words",
        }),
        "⌫ مسح {n} كلمة",
        "chord",
        ("ctrl", "backspace"),
    ),
    (
        frozenset({
            "امسح حروف", "امسح حرف", "احذف حروف", "احذف حرف",
            "امسح احرف", "delete chars", "delete characters", "backspace",
        }),
        "⌫ مسح {n} حرف",
        "chord",
        ("backspace",),
    ),
    # --- أسطر ومسافات ---
    (
        frozenset({
            "انزل سطور", "انزل سطر", "سطر جديد", "سطور جديده", "سطور",
            "new lines", "new line", "enter", "lines",
        }),
        "⏎ {n} سطر جديد",
        "chord",
        ("enter",),
    ),
    (
        frozenset({"مسافات", "مسافه", "spaces", "space"}),
        "␣ {n} مسافة",
        "chord",
        ("space",),
    ),
    # --- تراجع وإعادة ---
    (
        frozenset({"تراجع مرات", "تراجع مره", "تراجع", "undo times", "undo"}),
        "↩ تراجع {n}×",
        "chord",
        ("ctrl", "z"),
    ),
    (
        frozenset({"اعد مرات", "اعاده مرات", "اعد", "اعاده", "redo times", "redo"}),
        "↪ إعادة {n}×",
        "chord",
        ("ctrl", "y"),
    ),
    # --- تنقّل بالكلمات والأسهم ---
    (
        frozenset({"كلمات يمين", "كلمه يمين", "يمين كلمات", "word right", "words right"}),
        "➡ {n} كلمة يمين",
        "chord",
        ("ctrl", "right"),
    ),
    (
        frozenset({"كلمات يسار", "كلمه يسار", "يسار كلمات", "word left", "words left"}),
        "⬅ {n} كلمة يسار",
        "chord",
        ("ctrl", "left"),
    ),
    (
        frozenset({"انزل", "اسفل", "تحت", "arrow down", "down", "go down"}),
        "⬇ نزول {n}×",
        "chord",
        ("down",),
    ),
    (
        frozenset({"اطلع", "اعلي", "فوق", "arrow up", "up", "go up"}),
        "⬆ صعود {n}×",
        "chord",
        ("up",),
    ),
    (
        frozenset({"صفحه تحت", "صفحات تحت", "page down"}),
        "⇟ {n} صفحة تحت",
        "chord",
        ("pgdn",),
    ),
    (
        frozenset({"صفحه فوق", "صفحات فوق", "page up"}),
        "⇞ {n} صفحة فوق",
        "chord",
        ("pgup",),
    ),
    # --- الصوت ---
    (
        frozenset({"علي الصوت", "ارفع الصوت", "زود الصوت", "volume up"}),
        "🔊 رفع الصوت {n}×",
        "chord",
        ("volup",),
    ),
    (
        frozenset({"وطي الصوت", "خفض الصوت", "نزل الصوت", "volume down"}),
        "🔉 خفض الصوت {n}×",
        "chord",
        ("voldown",),
    ),
    # --- تكرار آخر أمر ---
    (
        frozenset({"تاني", "كرر", "كرر الامر", "عيد الامر", "مرات", "repeat", "repeat times"}),
        "↻ تكرار {n}×",
        "repeat_last",
        (),
    ),
    # --- تحديد بالكلمات ---
    (
        frozenset({"اختار كلمات", "حدد كلمات", "select words", "select word"}),
        "⬚ تحديد {n} كلمة",
        "chord",
        ("ctrl", "shift", "left"),
    ),
    # --- حذف سطور كاملة (بالمتصفحات/المحررات) ---
    (
        frozenset({"امسح اسطر", "امسح سطور", "احذف اسطر", "delete lines", "delete line"}),
        "⌫ مسح {n} سطر",
        "chord",
        ("ctrl", "shift", "k"),
    ),
    # --- تمرير الشاشة ---
    (
        frozenset({"اسكرول تحت", "نزل الصفحه", "scroll down"}),
        "⬇ تمرير لأسفل {n}×",
        "scroll",
        ("down",),
    ),
    (
        frozenset({"اسكرول فوق", "طلع الصفحه", "scroll up"}),
        "⬆ تمرير لأعلى {n}×",
        "scroll",
        ("up",),
    ),
]

_TAB_PREFIXES = ("تبويب رقم ", "افتح تبويب رقم ", "تبويب ", "tab ")
_COUNT_RE_NOISE = frozenset({"مرات", "مره", "times", "time"})


def match_grammar(heard: str) -> GrammarAction | None:
    """تحليل أمر ديناميكي (تهجئة / تبويب برقم / فعل + عدد). يعيد `None` إن لم يطابق."""
    norm = normalize(heard).translate(_ARABIC_INDIC)
    if not norm:
        return None

    # 1) التهجئة حرف بحرف: «حرف ألف» / «letter alpha»
    letter = match_spell_letter(norm)
    if letter is not None:
        return GrammarAction(kind="spell", label=f"🔤 {letter}", text=letter)

    # 2) المثنى العربي المباشر لأشهر الأوامر (قبل التحليل العام)
    duals: dict[str, GrammarAction] = {
        "امسح كلمتين": GrammarAction("chord", "⌫ مسح 2 كلمة", ("ctrl", "backspace"), 2),
        "احذف كلمتين": GrammarAction("chord", "⌫ مسح 2 كلمة", ("ctrl", "backspace"), 2),
        "امسح حرفين": GrammarAction("chord", "⌫ مسح 2 حرف", ("backspace",), 2),
        "سطرين": GrammarAction("chord", "⏎ 2 سطر جديد", ("enter",), 2),
        "تراجع مرتين": GrammarAction("chord", "↩ تراجع 2×", ("ctrl", "z"), 2),
        "كلمتين يمين": GrammarAction("chord", "➡ 2 كلمة يمين", ("ctrl", "right"), 2),
        "كلمتين يسار": GrammarAction("chord", "⬅ 2 كلمة يسار", ("ctrl", "left"), 2),
    }
    if norm in duals:
        return duals[norm]

    # 3) القفز إلى تبويب برقم: «تبويب رقم ٣» / «tab 4» (1..9)
    for pref in _TAB_PREFIXES:
        if norm.startswith(pref):
            tail = norm[len(pref):].strip()
            n = parse_number(tail)
            if n is not None and 1 <= n <= 9:
                return GrammarAction(
                    kind="chord",
                    label=f"⧉ تبويب {n}",
                    keys=("ctrl", str(n)),
                    count=1,
                )

    # 4) استخراج عدد من العبارة ثم مطابقة القاعدة
    tokens = norm.split()
    if len(tokens) < 2:
        return None
    extracted = _extract_count(tokens)
    if extracted is None:
        return None
    count, rest_tokens = extracted
    if not rest_tokens:
        return None

    # نجرب العبارة بدون الرقم مرة، وبدون كلمات الحشو («مرات»/«times») مرة
    candidates = [" ".join(rest_tokens)]
    stripped = [t for t in rest_tokens if t not in _COUNT_RE_NOISE]
    if stripped and stripped != rest_tokens:
        candidates.append(" ".join(stripped))

    for phrases, label_tpl, kind, keys in _RULES:
        for cand in candidates:
            if cand in phrases:
                return GrammarAction(
                    kind=kind,
                    label=label_tpl.format(n=count),
                    keys=keys,
                    count=count,
                )

    # صيغة مفردة بدون رقم صريح لا تُعالج هنا (تتولاها الجداول الثابتة)
    _ = re  # محجوز لتوسيع مستقبلي
    return None


_CHAIN_SPLIT = re.compile(r"\s+(?:ثم|وبعدين|بعدين|then|and then)\s+")


def split_chain(heard: str, max_steps: int = 5) -> list[str]:
    """تقسيم عبارة مركّبة إلى خطوات أوامر («امسح كلمتين ثم سطر جديد»).

    تعيد قائمة فارغة إذا لم يكن هناك فاصل ربط، أو كانت الخطوات > `max_steps`.
    """
    norm = normalize(heard).translate(_ARABIC_INDIC)
    if not norm:
        return []
    parts = [p.strip() for p in _CHAIN_SPLIT.split(norm) if p.strip()]
    if len(parts) < 2 or len(parts) > max_steps:
        return []
    return parts


def resolve_chain(heard: str) -> list[GrammarAction] | None:
    """حلّ سلسلة أوامر دفعة واحدة — تُرجع `None` إن لم تنجح **كل** الخطوات.

    هذا الشرط يمنع خطف الجُمل العادية مثل «ذهبت ثم رجعت».
    """
    parts = split_chain(heard)
    if not parts:
        return None
    actions: list[GrammarAction] = []
    for p in parts:
        act = match_grammar(p)
        if act is not None:
            actions.append(act)
            continue
        # fallback للجداول الثابتة (رموز الإملاء ثم أوامر وضع الأوامر) داخل السلسلة
        from app import commands

        hit = commands.match_symbol(p) or commands.match(p, mode="command")
        if hit is not None:
            label, raw_acts = hit
            if len(raw_acts) == 1 and raw_acts[0].startswith("@"):
                keys = tuple(k for k in raw_acts[0][1:].split("+") if k)
                actions.append(GrammarAction(kind="chord", label=label, keys=keys, count=1))
                continue
        return None
    return actions if len(actions) >= 2 else None

