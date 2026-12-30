"""حقن المفاتيح مباشرة عبر `SendInput` (ويندوز) — الكتابة في التطبيق المركّز.

لماذا ليس «حافظة + Ctrl+V»: الإملاء المتواصل يرسل مقاطعًا متتابعة أثناء
الكلام، واللصق يُدمّر حافظة المستخدم ويكتب فوق ما كُتب للتوّ قبل قليل.
`KEYEVENTF_UNICODE` يرسل أيّ حرف (عربي أو إنجليزي أو رمز) إلى التطبيق
المركّز **دون لمس الحافظة إطلاقًا**.

**دقة حجم `INPUT` شرط عمل كل شيء**: ويندوز يرفض `SendInput` إذا لم يكن
`cbSize` مساويًا لـ`sizeof(INPUT)` تمامًا (يرجّع 0 بصمت). على x64 يجب أن
يكون 40 بايت — ويلزم أن يحوي `union` كل الحقول (`MOUSEINPUT` أطولها بـ32)
وإلّا صار 32 ورُفض. هذا الخلل أُصلح هنا.

يعمل في: المحررات، متصفحات Chrome/Firefox/Edge، Word/Excel، تطبيقات Electron،
معظم تطبيقات ويندوز العادية.
لا يعمل في: بعض الطرفيات والألعاب التي تلتقط المفاتيح الخام — لذا
`app.insert.write()` يحتفظ باللصق كاحتياطي (بـ`Ctrl+V` مبني هنا أيضًا).

ملاحظات تنفيذية:
- `KEYEVENTF_UNICODE` يتجاهل `wVk` ويقرأ الحرف من `wScan`.
- كلّ حرف يحتاج حدثَي نزول وصعود.
- `\\n` يُرسَل كـ`\\r` لأن محرّرات ويندوز تنتظر عودة السطر (CR).
- على غير ويندوز يُرجع `False` فينتقل المستدعي إلى الاحتياطي (اختبار محلي).
"""

from __future__ import annotations

import ctypes
import sys
import time
from typing import Any

INPUT_MOUSE = 0
INPUT_KEYBOARD = 1
INPUT_HARDWARE = 2

KEYEVENTF_EXTENDEDKEY = 0x0001
KEYEVENTF_KEYUP = 0x0002
KEYEVENTF_UNICODE = 0x0004

# مفاتيح ممتدّة تحتاج علم KEYEVENTF_EXTENDEDKEY للتوافق مع الألعاب والطرفيات وRDP
_EXTENDED_KEYS = frozenset({
    "home", "end", "pgup", "pgdn", "up", "down", "left", "right", "delete",
    "win", "volup", "voldown", "volmute", "playpause", "nexttrack", "prevtrack",
    "printscr",
})

VK_CONTROL = 0x11
VK_V = 0x56

# حدّ دفع واحد — لا نرسل مصفوفة ضخمة في نداء واحد
_BATCH = 128

_WORD = ctypes.c_uint16
_DWORD = ctypes.c_uint32
_PTR = ctypes.c_size_t  # ULONG_PTR


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", _WORD),
        ("wScan", _WORD),
        ("dwFlags", _DWORD),
        ("time", _DWORD),
        ("dwExtraInfo", _PTR),
    ]


class MOUSEINPUT(ctypes.Structure):
    """يجب أن يكون في الحزوة — بل هو الأطول (32 بايت) فيتحدد به حجم `INPUT`."""

    _fields_ = [
        ("dx", ctypes.c_int32),
        ("dy", ctypes.c_int32),
        ("mouseData", _DWORD),
        ("dwFlags", _DWORD),
        ("time", _DWORD),
        ("dwExtraInfo", _PTR),
    ]


class HARDWAREINPUT(ctypes.Structure):
    _fields_ = [("uMsg", _DWORD), ("wParamL", _WORD), ("wParamH", _WORD)]


class _INPUTUNION(ctypes.Union):
    _fields_ = [("ki", KEYBDINPUT), ("mi", MOUSEINPUT), ("hi", HARDWAREINPUT)]


class INPUT(ctypes.Structure):
    """مطابقة `tagINPUT` في ويندوز — 40 بايت على x64 (4 + محاذاة 8 + حزوة 32)."""

    _fields_ = [("type", _DWORD), ("union", _INPUTUNION)]


# تحقّق ثابت عند الاستيراد: لو لم يتحقق هنا ارتدّ الإرسال بصمت لاحقًا
# (x64 → 40 بايت، x86 → 28 بايت)
_EXPECTED = 40 if ctypes.sizeof(ctypes.c_void_p) == 8 else 28
assert ctypes.sizeof(INPUT) == _EXPECTED, (
    f"حجم INPUT غير متوقع: {ctypes.sizeof(INPUT)} (المطلوب {_EXPECTED})"
)

_U: Any = None


def _user32():
    """`user32` مع أنواع صريحة — تُضبط مرّة واحدة (بدونها يُقتطع المؤشر)."""
    global _U
    if not sys.platform.startswith("win"):
        return None
    if _U is not None:
        return _U
    # use_last_error لنحصل على سبب فشل SendInput الحقيقي
    u = ctypes.WinDLL("user32", use_last_error=True)
    u.SendInput.argtypes = [_DWORD, ctypes.POINTER(INPUT), ctypes.c_int]
    u.SendInput.restype = _DWORD
    u.GetForegroundWindow.argtypes = []
    u.GetForegroundWindow.restype = ctypes.c_void_p
    u.LockWorkStation.argtypes = []
    u.LockWorkStation.restype = ctypes.c_bool
    _U = u
    print(
        f"[sendinput] جاهز — sizeof(INPUT)={ctypes.sizeof(INPUT)} "
        f"(المطلوب {_EXPECTED}) | cbSize يُمرَّر {ctypes.sizeof(INPUT)}",
        flush=True,
    )
    return u


def supported() -> bool:
    """هل يمكننا الكتابة المباشرة على هذه المنصّة؟"""
    return _user32() is not None


def _send(items: list[INPUT], what: str) -> bool:
    """إرسال مصفوفة أحداث — مع تسجيل سبب أي فشل (لا صمت)."""
    u = _user32()
    if u is None or not items:
        return False
    arr = (INPUT * len(items))(*items)
    try:
        sent = u.SendInput(len(items), arr, ctypes.sizeof(INPUT))
    except Exception as ex:  # noqa: BLE001
        print(f"[sendinput] {what}: خطأ {ex}", flush=True)
        return False
    if sent != len(items):
        err = ctypes.get_last_error()
        print(
            f"[sendinput] {what}: أُرسل {sent}/{len(items)} — "
            f"سبب ويندوز={err} (3=وصول مرفوض، 5=غير مصرّح، 87=حجم خاطئ)",
            flush=True,
        )
        return False
    return True


def _key(vk: int, flags: int = 0) -> INPUT:
    return INPUT(
        type=INPUT_KEYBOARD,
        union=_INPUTUNION(ki=KEYBDINPUT(vk, 0, flags, 0, 0)),
    )


def _unicode_codes(text: str) -> list[int]:
    """تحويل النص إلى وحدات UTF-16LE (يدعم الإيموجي وأزواج surrogate > U+FFFF)."""
    raw = text.encode("utf-16-le")
    return [
        int.from_bytes(raw[i:i + 2], "little")
        for i in range(0, len(raw), 2)
    ]


def type_text(text: str) -> bool:
    """إرسال `text` كمفاتيح يونيكود إلى التطبيق المركّز. يُرجع False عند الفشل."""
    u = _user32()
    if u is None or not text:
        return False
    # محرّرات ويندوز تنتظر CR للسطر الجديد
    clean = text.replace("\r\n", "\n").replace("\n", "\r")
    codes = _unicode_codes(clean)
    try:
        for i in range(0, len(codes), _BATCH):
            part = codes[i:i + _BATCH]
            items: list[INPUT] = []
            for code in part:
                items.append(INPUT(
                    type=INPUT_KEYBOARD,
                    union=_INPUTUNION(ki=KEYBDINPUT(0, code, KEYEVENTF_UNICODE, 0, 0)),
                ))
                items.append(INPUT(
                    type=INPUT_KEYBOARD,
                    union=_INPUTUNION(
                        ki=KEYBDINPUT(0, code, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP, 0, 0)
                    ),
                ))
            if not _send(items, f"يونيكود[{i}:{i + len(part)}]"):
                return False
        return True
    except Exception as ex:  # noqa: BLE001 — أي فشل يعني الانتقال للاحتياطي
        print(f"[sendinput] يونيكود خطأ: {ex}", flush=True)
        return False


def press_ctrl_v() -> bool:
    """`Ctrl+V` عبر أحداث مفتاحية (للاحتياطي) — بلا pynput وبلا احتمال خطأ."""
    if _user32() is None:
        return False
    items = [
        _key(VK_CONTROL),
        _key(VK_V),
        _key(VK_V, KEYEVENTF_KEYUP),
        _key(VK_CONTROL, KEYEVENTF_KEYUP),
    ]
    return _send(items, "Ctrl+V")


# --- أوامر الاختصارات (app.commands) ---------------------------------- #
VK: dict[str, int] = {
    "backspace": 0x08, "enter": 0x0D, "tab": 0x09, "esc": 0x1B,
    "space": 0x20, "delete": 0x2E, "home": 0x24, "end": 0x23,
    "up": 0x26, "down": 0x28, "left": 0x25, "right": 0x27,
    "pgup": 0x21, "pgdn": 0x22,
    "ctrl": VK_CONTROL, "alt": 0x12, "shift": 0x10, "win": 0x5B,
    "volup": 0xAF, "voldown": 0xAE, "volmute": 0xAD,
    "playpause": 0xB3, "nexttrack": 0xB0, "prevtrack": 0xB1,
    "printscr": 0x2C,
    "a": 0x41, "c": 0x43, "t": 0x54, "v": VK_V, "w": 0x57,
    "x": 0x58, "y": 0x59, "z": 0x5A, "r": 0x52, "s": 0x53,
}
# بقية الحروف اللاتينية والأرقام ومفاتيح F1–F12 ورموز تخطيط US
for _ch in "abcdefghijklmnopqrstuvwxyz":
    VK.setdefault(_ch, ord(_ch.upper()))
for _d in "0123456789":
    VK.setdefault(_d, ord(_d))
for _n in range(1, 13):
    VK.setdefault(f"f{_n}", 0x6F + _n)
VK.update({"/": 0xBF, ";": 0xBA, "=": 0xBB, ",": 0xBC, ".": 0xBE,
           "-": 0xBD, "'": 0xDE, "`": 0xC0, "\\": 0xDC, "[": 0xDB, "]": 0xDD})


def backspace_n(count: int) -> bool:
    """إرسال `count` ضغطة Backspace لحذف آخر جملة بدقة."""
    if _user32() is None or count <= 0:
        return False
    n = min(int(count), 400)
    vk_bs = VK["backspace"]
    for i in range(0, n, 32):
        chunk = min(32, n - i)
        items: list[INPUT] = []
        for _ in range(chunk):
            items.append(_key(vk_bs, 0))
            items.append(_key(vk_bs, KEYEVENTF_KEYUP))
        if not _send(items, f"حذف {chunk}"):
            return False
    return True


def lock_screen() -> bool:
    """قفل شاشة ويندوز فورًا."""
    u = _user32()
    if u is None:
        return False
    try:
        return bool(u.LockWorkStation())
    except Exception:  # noqa: BLE001
        return False


def send_chord(keys: list[str]) -> bool:
    """ضغط مفتاح/مقاطع مثل `["ctrl","a"]` — نزول بالترتيب ثم صعود بالعكس.

    نفصل النزول عن الصعود بـ20ms لئلا يقرأ التطبيق الصعود قبل أن يثبت النزول
    (مشكلة شائعة تجعل الاختصارات تبدو «مفقودة»).
    """
    if _user32() is None or not keys:
        return False
    downs: list[INPUT] = []
    ups: list[INPUT] = []
    for name in keys:
        kname = name.strip().lower()
        vk = VK.get(kname)
        if vk is None:
            print(f"[sendinput] مفتاح غير معروف: {name!r}", flush=True)
            return False
        ext = KEYEVENTF_EXTENDEDKEY if kname in _EXTENDED_KEYS else 0
        downs.append(_key(vk, ext))
        ups.append(_key(vk, ext | KEYEVENTF_KEYUP))
    label = "+".join(keys)
    if not _send(downs, f"{label} نزول"):
        return False
    time.sleep(0.02)
    return _send(list(reversed(ups)), f"{label} صعود")
