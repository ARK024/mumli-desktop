"""لصق النص في التطبيق المركّز (لوحة مفاتيح صوتية عالمية).

الطريقة: الحافظة + Ctrl+V — هي الأسلم للنصوص العربية (أي تخطيط لوحة مفاتيح)
وتعمل في أي تطبيق يدعم اللصق. النص يبقى في الحافظة بعد اللصق.
"""

from __future__ import annotations

import time


def paste(text: str, restore_clipboard: bool = False) -> bool:
    """نسخ `text` للحافظة ثم Ctrl+V في النافئة النشطة."""
    if not text:
        return False
    try:
        import pyperclip
        from pynput.keyboard import Controller, Key
    except Exception:  # noqa: BLE001
        return False

    previous = None
    if restore_clipboard:
        try:
            previous = pyperclip.paste()
        except Exception:  # noqa: BLE001
            previous = None

    try:
        pyperclip.copy(text)
    except Exception:  # noqa: BLE001
        return False

    time.sleep(0.15)  # وقت للنافئة كي تقرأ الحافظة
    try:
        kb = Controller()
        with kb.pressed(Key.ctrl):
            kb.press("v")
            kb.release("v")
    except Exception:  # noqa: BLE001
        return False

    time.sleep(0.35)
    if restore_clipboard and previous is not None:
        time.sleep(0.5)  # نعطي الهدف وقتًا لقراءة الحافظة قبل التراجع
        try:
            pyperclip.copy(previous)
        except Exception:  # noqa: BLE001
            pass
    return True
