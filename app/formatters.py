"""محوّلات صيغ الكود — بروح `core/formatters` من مستودع تالون.

الكلمة الأولى تحديد الصيغة ثم يأتي النص: «camel get user id» →
`getUserId`. التطبيق على **المقطع التالي** (بنافذة 3 ثوانٍ) لأن المحرّك
قد يقطّع الجملة إلى أكثر من commit — والبادج على اللوحة يُظهر الصيغة
المختارة قبل أن يُكتب شيء.
"""

from __future__ import annotations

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


def kebab(s: str) -> str:
    return "-".join(w.lower() for w in _words(s))


def upper(s: str) -> str:
    return s.upper()


def title(s: str) -> str:
    return " ".join(w.capitalize() for w in _words(s))


# الاسم → (الدالة، [صيغ النطق])
FORMATTERS: dict[str, tuple] = {
    "camelCase": (camel, ["camel", "camel case", "camelcase"]),
    "PascalCase": (pascal, ["pascal", "pascal case", "pascalcase"]),
    "snake_case": (snake, ["snake", "snake case", "snakecase"]),
    "kebab-case": (kebab, ["kebab", "kebab case"]),
    "UPPER": (upper, ["all caps", "uppercase", "caps lock"]),
    "Title Case": (title, ["title case", "title"]),
}


def match_fmt(heard: str) -> str | None:
    """اسم الصيغة إن كان ما سُمع هو كلمة الصيغة نفسها، وإلا None."""
    buf = normalize(heard)
    if not buf:
        return None
    for name, (_fn, aliases) in FORMATTERS.items():
        for alias in aliases:
            if buf == normalize(alias):
                return name
    return None


def apply(fmt: str, text: str) -> str:
    """تطبيق الصيغة على نص — يُرجع النص كما هو إن كانت الصيغة مجهولة."""
    fn = FORMATTERS.get(fmt, (None,))[0]
    return fn(text) if fn else text
