"""تنسيق ذكي للمسافات والترقيم بين مقاطع الإملاء المتتابعة.

بدل لصق المقاطع ببعضها كما تأتي من المحرّك، يتتبع هذا الصف آخر حرف كُتب:
- يضع مسافة واحدة بين كلمتين متتاليتين («مرحبا» + «بكم» ← «مرحبا بكم»).
- يمنع المسافة قبل علامات الترقيم («مرحبا» + «.» ← «مرحبا.»).
- يضع مسافة بعد علامة الترقيم إذا تلتها كلمة («مرحبا.» + «كيف» ← «مرحبا. كيف»).
- يمنع المسافات المزدوجة ويحافظ على الأسطر الجديدة.
"""

from __future__ import annotations

import re

# علامات لا تُسبَق بمسافة (عربية + إنجليزية + أقواس إغلاق)
NO_SPACE_BEFORE = frozenset(".,،؛;:!?؟…)]}»\"'%-ـ٫")
# علامات فتح لا تُتبَع بمسافة
NO_SPACE_AFTER = frozenset("([{«")
# علامات نهاية/فصل تُتبَع بمسافة قبل كلمة جديدة
_MULTI_SPACE = re.compile(r"[ \t]{2,}")
_SPACE_BEFORE_PUNCT = re.compile(r"[ \t]+([.,،؛;:!?؟…])")
_SPACE_AFTER_OPEN = re.compile(r"([(\[{«])[ \t]+")
_SPACE_BEFORE_CLOSE = re.compile(r"[ \t]+([)\]}»])")
# مسافة بعد علامة الترقيم قبل حرف (تتجنب 3.14 و10:30 وhttps:// وfoo.py)
_MISSING_SPACE_AFTER_AR_PUNCT = re.compile(r"([،؛؟!…])(?=[^\s)\]}»\"'.,،؛;:!?؟…])")
_MISSING_SPACE_AFTER_EN_PUNCT = re.compile(r"([,;:])(?=[A-Za-z\u0600-\u06FF])")
_MISSING_SPACE_AFTER_DOT = re.compile(r"\.(?=[\u0600-\u06FF])")
_MISSING_SPACE_AFTER_DOT_CAP = re.compile(r"(?<=[a-z\u0600-\u06FF])\.([A-Z])")
_AR_EN_BOUNDARY = re.compile(r"([\u0600-\u06FF])([A-Za-z])")
_EN_AR_BOUNDARY = re.compile(r"([A-Za-z])([\u0600-\u06FF])")
_SENT_SPLIT = re.compile(r"(?<=[.؟!])\s+")
_MANY_NEWLINES = re.compile(r"\n{3,}")


# حماية الروابط والإيميلات وأسماء الملفات والإصدارات من إضافة مسافات داخلها
_PROTECTED_TOKEN = re.compile(
    r"(?:https?://\S+|www\.\S+|"
    r"[A-Za-z0-9_.+-]+@[A-Za-z0-9-]+\.[A-Za-z0-9.-]+|"
    r"(?<![A-Za-z0-9])v?\d+(?:\.\d+)+(?![A-Za-z0-9])|"
    r"[A-Za-z0-9_-]+\.[A-Za-z]{2,5}(?![A-Za-z0-9]))"
)


def _clean_line(line: str) -> str:
    s = line.strip(" \t")
    if not s:
        return ""
    tokens: list[str] = []

    def _stash(m: re.Match[str]) -> str:
        idx = len(tokens)
        tokens.append(m.group(0))
        return f"\uE000{idx}\uE001"

    s = _PROTECTED_TOKEN.sub(_stash, s)
    s = _MULTI_SPACE.sub(" ", s)
    s = _SPACE_BEFORE_PUNCT.sub(r"\1", s)
    s = _SPACE_AFTER_OPEN.sub(r"\1", s)
    s = _SPACE_BEFORE_CLOSE.sub(r"\1", s)
    s = _MISSING_SPACE_AFTER_AR_PUNCT.sub(r"\1 ", s)
    s = _MISSING_SPACE_AFTER_EN_PUNCT.sub(r"\1 ", s)
    s = _MISSING_SPACE_AFTER_DOT.sub(". ", s)
    s = _MISSING_SPACE_AFTER_DOT_CAP.sub(r". \1", s)
    s = _AR_EN_BOUNDARY.sub(r"\1 \2", s)
    s = _EN_AR_BOUNDARY.sub(r"\1 \2", s)
    s = _MULTI_SPACE.sub(" ", s).strip(" \t")
    for idx, tok in enumerate(tokens):
        s = s.replace(f"\uE000{idx}\uE001", tok)
    return s


def reformat_text(text: str, style: str = "clean") -> str:
    """إعادة تنسيق النص (تنظيف المسافات والترقيم، تقسيم فقرات، أو سطر واحد).

    `style`:
    - ``"clean"``: تنظيف المسافات الزائدة وإصلاح المسافات حول الترقيم وبين العربي والإنجليزي.
    - ``"paragraph"``: تنظيف النص وتقسيمه إلى فقرات مريحة (كل 3 جمل تقريبًا).
    - ``"single_line"``: تنظيف النص ودمج الأسطر في سطر/فقرة واحدة.
    """
    if not text:
        return ""
    norm_nl = text.replace("\r\n", "\n").replace("\r", "\n")
    lines = [_clean_line(ln) for ln in norm_nl.split("\n")]
    cleaned = _MANY_NEWLINES.sub("\n\n", "\n".join(lines)).strip()
    if not cleaned:
        return ""
    if style == "single_line":
        joined = " ".join(ln for ln in lines if ln)
        return _clean_line(joined)
    if style == "paragraph":
        joined = " ".join(ln for ln in lines if ln)
        sents = [s.strip() for s in _SENT_SPLIT.split(_clean_line(joined)) if s.strip()]
        if len(sents) <= 3:
            return " ".join(sents)
        paras = [" ".join(sents[i:i + 3]) for i in range(0, len(sents), 3)]
        return "\n\n".join(paras)
    return cleaned


class SmartSpacer:
    """حالة المسافات داخل جلسة إملاء واحدة."""

    def __init__(self) -> None:
        self.last_char: str = ""

    def reset(self) -> None:
        self.last_char = ""

    def note_newline(self) -> None:
        self.last_char = "\n"

    def note_space(self) -> None:
        self.last_char = " "

    def format_chunk(self, text: str) -> str:
        """تنظيف المقطع وإضافة مسافة بادئة ذكية عند الحاجة."""
        if not text:
            return ""
        # تنظيف المسافات الزائدة داخل المقطع نفسه
        cleaned = _MULTI_SPACE.sub(" ", text)
        cleaned = _SPACE_BEFORE_PUNCT.sub(r"\1", cleaned)
        cleaned = cleaned.strip(" \t")
        if not cleaned:
            return ""

        first = cleaned[0]
        last = self.last_char
        need_space = (
            bool(last)
            and not last.isspace()
            and last not in NO_SPACE_AFTER
            and first not in NO_SPACE_BEFORE
        )
        out = (" " + cleaned) if need_space else cleaned
        self.last_char = out[-1]
        return out
