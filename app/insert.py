"""كتابة النص في التطبيق المركّز — مباشر عبر SendInput، واللصق احتياطي.

الوضع الأساسي: `type_text()` يرسل الحروف كمفاتيح يونيكود إلى النافئة
المركّز **دون لمس الحافظة** — وحده يصلح للإملاء المتواصل الذي يرسل مقاطعًا
متتابعة أثناء الكلام.

الاحتياطي: الحافظة + Ctrl+V (كلاهما عبر `app.sendinput` — بلا pynput)، ويعمل
في أي تطبيق يدعم اللصق، لكنه يُدمّر حافظة المستخدم لكلّ مقطع، لذا يُستخدم
فقط إذا فشلت الكتابة المباشرة (طرفية/لعبة تلتقط المفاتيح الخام) أو على
غير ويندوز.
"""

from __future__ import annotations

import time


def type_text(text: str) -> bool:
    """كتابة مباشرة بـSendInput (ويندوز فقط). يُرجع False إن لم تتوفر."""
    if not text:
        return False
    try:
        from app import sendinput

        if not sendinput.supported():
            return False
        return bool(sendinput.type_text(text))
    except Exception as ex:  # noqa: BLE001
        print(f"[insert] sendinput خطأ: {ex}", flush=True)
        return False


def paste(text: str, restore_clipboard: bool = False) -> bool:
    """نسخ `text` للحافظة ثم Ctrl+V في النافئة النشطة (احتياطي)."""
    if not text:
        return False
    try:
        import pyperclip
    except Exception as ex:  # noqa: BLE001
        print(f"[insert] الحافظة غير متاحة: {ex}", flush=True)
        return False

    previous = None
    if restore_clipboard:
        try:
            previous = pyperclip.paste()
        except Exception:  # noqa: BLE001
            previous = None

    try:
        pyperclip.copy(text)
    except Exception as ex:  # noqa: BLE001
        print(f"[insert] فشل النسخ للحافظة: {ex}", flush=True)
        return False

    time.sleep(0.15)  # وقت للنافئة كي تقرأ الحافظة
    try:
        from app import sendinput

        if not sendinput.press_ctrl_v():
            print("[insert] فشل إرسال Ctrl+V", flush=True)
            return False
    except Exception as ex:  # noqa: BLE001
        print(f"[insert] فشل إرسال Ctrl+V: {ex}", flush=True)
        return False

    time.sleep(0.35)
    if restore_clipboard and previous is not None:
        time.sleep(0.5)  # نعطي الهدف وقتًا لقراءة الحافظة قبل التراجع
        try:
            pyperclip.copy(previous)
        except Exception:  # noqa: BLE001
            pass
    return True


def write(text: str) -> bool:
    """الكتابة في التطبيق المركّز: مباشر أولًا، ثم لصق كاحتياطي.

    يُسجّل الطريق المُستخدَم حتى نعرف سبب أي مشكلة توافق لاحقًا.
    """
    if not text:
        return False
    if type_text(text):
        print(f"[insert] sendinput ✓ {len(text)} حرف", flush=True)
        return True
    print(f"[insert] sendinput ✗ → لصق احتياطي ({len(text)} حرف)", flush=True)
    return paste(text)
