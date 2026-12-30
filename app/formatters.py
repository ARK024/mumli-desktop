"""محوّلات صيغ الكود — بروح `core/formatters` من مستودع تالون.

يدعم وضعَين:
1. **وضع الخطوتين** (مفيد مع التقطيع المباشر): «camel» ثم «get user id» → `getUserId`.
2. **الوضع الفوري في جملة واحدة** (Talon inline): «snake get user id» → `get_user_id`،
   «constant api base url» → `API_BASE_URL`، «دوت كيس app config json» → `app.config.json`.
"""

from __future__ import annotations

import re
from typing import Callable

from app.commands import normalize


def _words(text: str) -> list[str]:
    return [w for w in text.replace("_", " ").replace("-", " ").split() if w]


def camel(s: str) -> str:
    ws = _words(s)
    return ws[0].lower() + "".join(w.capitalize() for w in ws[1:]) if ws else s


def pascal(s: str) -> str:
    return "".join(w.capitalize() for w in _words(s))


def snake(s: str) -> str:
    return "_".join(w.lower() for w in _words(s))


def constant(s: str) -> str:
    return "_".join(w.upper() for w in _words(s))


def kebab(s: str) -> str:
    return "-".join(w.lower() for w in _words(s))


def dot_case(s: str) -> str:
    return ".".join(w.lower() for w in _words(s))


def slash_path(s: str) -> str:
    return "/".join(w.lower() for w in _words(s))


def smash(s: str) -> str:
    return "".join(w.lower() for w in _words(s))


def upper(s: str) -> str:
    return s.upper()


def lower(s: str) -> str:
    return s.lower()


def title(s: str) -> str:
    return " ".join(w.capitalize() for w in _words(s))


def quoted(s: str) -> str:
    return f'"{s.strip()}"'


def paren(s: str) -> str:
    return f"({s.strip()})"


# الاسم → (الدالة، [صيغ النطق إنجليزي + عربي])
FORMATTERS: dict[str, tuple[Callable[[str], str], list[str]]] = {
    "camelCase": (camel, ["camel", "camel case", "camelcase", "كامل كيس", "جمل"]),
    "PascalCase": (pascal, ["pascal", "pascal case", "pascalcase", "باسكال"]),
    "snake_case": (snake, ["snake", "snake case", "snakecase", "سنيك", "تعبان"]),
    "CONSTANT_CASE": (
        constant,
        ["constant", "constant case", "upper snake", "screaming snake", "ثابت"],
    ),
    "kebab-case": (kebab, ["kebab", "kebab case", "كباب"]),
    "dot.case": (dot_case, ["dot case", "dotted", "دوت كيس"]),
    "slash/path": (slash_path, ["slash path", "path", "مسار"]),
    "smash": (smash, ["smash", "no spaces", "ملزوق"]),
    "UPPER": (upper, ["all caps", "uppercase", "caps lock", "كابيتال"]),
    "lower": (lower, ["all lower", "lowercase", "حروف صغيرة"]),
    "Title Case": (title, ["title case", "title", "عنوان"]),
    '"string"': (quoted, ["string quote", "double quoted"]),
    "(paren)": (paren, ["in parens", "wrap parens"]),
}


def _sorted_aliases() -> list[tuple[str, str, str]]:
    """كل البدائل مرتّبة بالأطول أولًا (مُطبَّع، اسم الصيغة، الصيغة الأصلية)."""
    items: list[tuple[str, str, str]] = []
    for name, (_fn, aliases) in FORMATTERS.items():
        for alias in aliases:
            na = normalize(alias)
            if na:
                items.append((na, name, alias))
    items.sort(key=lambda t: len(t[0]), reverse=True)
    return items


def match_fmt(heard: str) -> str | None:
    """اسم الصيغة إن كان ما سُمع هو كلمة الصيغة نفسها، وإلا None."""
    buf = normalize(heard)
    if not buf:
        return None
    for na, name, _alias in _sorted_aliases():
        if buf == na:
            return name
    return None


def match_inline_fmt(heard: str) -> tuple[str, str] | None:
    """مطابقة فورية في جملة واحدة: `"snake get user id"` ← `("snake_case", "get_user_id")`."""
    raw = (heard or "").strip()
    norm = normalize(raw)
    if not norm:
        return None
    for na, name, _alias in _sorted_aliases():
        if not norm.startswith(na + " "):
            continue
        # مطابقة عدد الكلمات المُطبَّعة داخل النص الخام (تتسامح مع الفواصل/الشرطات)
        pref_wc = len(na.split())
        parts = re.findall(r"\S+", raw)
        acc = 0
        split_idx = 0
        for idx, tok in enumerate(parts):
            tok_wc = len(normalize(tok).split())
            acc += tok_wc
            if acc >= pref_wc:
                split_idx = idx + 1
                break
        if split_idx <= 0 or split_idx >= len(parts):
            continue
        tail = " ".join(parts[split_idx:]).strip(".,،؛;:!?؟")
        if tail:
            return name, apply(name, tail)
    return None


def apply(fmt: str, text: str) -> str:
    """تطبيق الصيغة على نص — يُرجع النص كما هو إن كانت الصيغة مجهولة."""
    fn = FORMATTERS.get(fmt, (None,))[0]
    return fn(text) if fn else text
