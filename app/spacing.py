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
