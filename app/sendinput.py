"""حقن المفاتيح مباشرة عبر `SendInput` (ويندوز) — الكتابة في التطبيق المركّز.

لماذا ليس «حافظة + Ctrl+V»: الإملاء المتواصل يرسل مقاطعًا متتابعة أثناء
الكلام، واللصق يدمّر حافظة المستخدم ويكتب فوق ما كُتب للتوّ قبل قليل.
`KEYEVENTF_UNICODE` يرسل أيّ حرف (عربي أو إنجليزي أو رمز) إلى التطبيق
المركّز **دون لمس الحافظة إطلاقًا**.

يعمل في: المحررات، متصفحات Chrome/Firefox/Edge، Word/Excel، تطبيقات Electron،
معظم تطبيقات ويندوز العادية.
لا يعمل في: بعض الطرفيات والألعاب التي تلتقط المفاتيح الخام — لذا
`app.insert.write()` يحتفظ باللصق كاحتياطي.

ملاحظات تنفيذية:
- `KEYEVENTF_UNICODE` يتجاهل `wVk` ويقرأ الحرف من `wScan`.
- كلّ حرف يحتاج حدثَي نزول وصعود.
- `\n` يُرسَل كـ`\r` لأن محرّرات ويندوز تنتظِر عودة السطر (CR).
- على غير ويندوز يُرجع `False` فينتقل المستدعي إلى الحافظة (اختبار محلي).
"""

from __future__ import annotations

import ctypes
import sys

INPUT_KEYBOARD = 1
KEYEVENTF_KEYUP = 0x0002
KEYEVENTF_UNICODE = 0x0004

# حدّ دفع واحد — لا نرسل مصفوفة ضخمة في نداء واحد
_BATCH = 128

_WORD = ctypes.c_uint16
_DWORD = ctypes.c_uint32


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", _WORD),
        ("wScan", _WORD),
        ("dwFlags", _DWORD),
        ("time", _DWORD),
        ("dwExtraInfo", ctypes.c_size_t),
    ]


class _INPUTUNION(ctypes.Union):
    _fields_ = [("ki", KEYBDINPUT)]


class INPUT(ctypes.Structure):
    """مطابقة `tagINPUT` في ويندوز — الحزوة بمحاذاة 8 بايت على x64."""

    _fields_ = [("type", _DWORD), ("union", _INPUTUNION)]


def _user32():
    """`user32` مع أنواع صريحة — تُضبط مرّة واحدة (بدونها يُقتطع المؤشر)."""
    if not sys.platform.startswith("win"):
        return None
    u = ctypes.windll.user32
    if getattr(u, "_mumli_typed", False):
        return u
    HWND = ctypes.c_void_p
    u.SendInput.argtypes = [_DWORD, ctypes.POINTER(INPUT), ctypes.c_int]
    u.SendInput.restype = _DWORD
    u.GetForegroundWindow.argtypes = []
    u.GetForegroundWindow.restype = HWND
    u._mumli_typed = True
    return u


def supported() -> bool:
    """هل يمكننا الكتابة المباشرة على هذه المنصّة؟"""
    return _user32() is not None


def type_text(text: str) -> bool:
    """إرسال `text` كمفاتيح يونيكود إلى التطبيق المركّز. يُرجع False عند الفشل."""
    u = _user32()
    if u is None or not text:
        return False
    # محرّرات ويندوز تنتظر CR للسطر الجديد
    clean = text.replace("\r\n", "\n").replace("\n", "\r")
    try:
        for i in range(0, len(clean), _BATCH):
            part = clean[i:i + _BATCH]
            inputs = []
            for ch in part:
                code = ord(ch)
                inputs.append(INPUT(
                    type=INPUT_KEYBOARD,
                    union=_INPUTUNION(ki=KEYBDINPUT(0, code, KEYEVENTF_UNICODE, 0, 0)),
                ))
                inputs.append(INPUT(
                    type=INPUT_KEYBOARD,
                    union=_INPUTUNION(
                        ki=KEYBDINPUT(0, code, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP, 0, 0)
                    ),
                ))
            arr = (INPUT * len(inputs))(*inputs)
            sent = u.SendInput(len(inputs), arr, ctypes.sizeof(INPUT))
            if sent != len(inputs):
                return False
        return True
    except Exception:  # noqa: BLE001 — أي فشل يعني الانتقال للاحتياطي
        return False
