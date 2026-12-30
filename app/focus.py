"""التعرّف على النافئة النشطة، استعادتها، ومنع نوافئنا من سرقة التركيز.

ملاحظات ويندوز حاسمة:
- كل نداءات `user32` تحتاج `restype`/`argtypes` صريحة. بدونها يفترض ctypes أن
  الناتج `c_int` (32 بت) فيُقتطع معرّف النافئة (`HWND` هو 64 بت) وقد يصير
  **سالبًا**، فيفشل `SetForegroundWindow` بصمت. هذا خلل شائع ويُسكت.
- `SetForegroundWindow` مقيّد بقواعد ويندوز: عملية لم تستلم حدث إدخال حديثًا
  لا يُسمح لها بسرقة التركيز. نتجاوز ذلك بـ`AttachThreadInput` ثم **نتحقّق
  فعليًا** بـ`GetForegroundWindow` ونعيد المحاولة.
- نافئة الإملاء يجب ألّا تستلم التركيز عند النقر (`WS_EX_NOACTIVATE`)، وإلا
  صار `GetForegroundWindow()` هي نفسها وذهب الكتاب إلى مُملي بدل التطبيق
  الذي كان المستخدم يعمل عليه.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
import threading
import time
from typing import Any

GWL_EXSTYLE = -20
WS_EX_NOACTIVATE = 0x08000000
SW_RESTORE = 9

_is_win = sys.platform.startswith("win")
_U: Any = None


def _user32():
    """`user32` مع أنواع صريحة — تُضبط مرّة واحدة عند أول استخدام."""
    global _U
    if not _is_win:
        return None
    if _U is not None:
        return _U
    import ctypes

    u = ctypes.windll.user32
    HWND = ctypes.c_void_p
    u.GetForegroundWindow.argtypes = []
    u.GetForegroundWindow.restype = HWND
    u.SetForegroundWindow.argtypes = [HWND]
    u.SetForegroundWindow.restype = ctypes.c_bool
    u.IsWindow.argtypes = [HWND]
    u.IsWindow.restype = ctypes.c_bool
    u.GetWindowThreadProcessId.argtypes = [HWND, ctypes.POINTER(ctypes.c_uint32)]
    u.GetWindowThreadProcessId.restype = ctypes.c_uint32
    u.AttachThreadInput.argtypes = [ctypes.c_uint32, ctypes.c_uint32, ctypes.c_bool]
    u.AttachThreadInput.restype = ctypes.c_bool
    u.FindWindowW.argtypes = [ctypes.c_wchar_p, ctypes.c_wchar_p]
    u.FindWindowW.restype = HWND
    u.GetWindowTextLengthW.argtypes = [HWND]
    u.GetWindowTextLengthW.restype = ctypes.c_int
    u.GetWindowTextW.argtypes = [HWND, ctypes.c_wchar_p, ctypes.c_int]
    u.GetWindowTextW.restype = ctypes.c_int
    u.GetClassNameW.argtypes = [HWND, ctypes.c_wchar_p, ctypes.c_int]
    u.GetClassNameW.restype = ctypes.c_int
    u.SetWindowLongW.argtypes = [HWND, ctypes.c_int, ctypes.c_long]
    u.SetWindowLongW.restype = ctypes.c_long
    u.GetWindowLongW.argtypes = [HWND, ctypes.c_int]
    u.GetWindowLongW.restype = ctypes.c_long
    u.ShowWindow.argtypes = [HWND, ctypes.c_int]
    u.ShowWindow.restype = ctypes.c_bool
    u.IsIconic.argtypes = [HWND]
    u.IsIconic.restype = ctypes.c_bool
    _U = u
    return u


def _kernel32():
    import ctypes

    k = ctypes.windll.kernel32
    k.GetCurrentThreadId.argtypes = []
    k.GetCurrentThreadId.restype = ctypes.c_uint32
    return k


# --------------------------------------------------------------------------- #
#  القراءة
# --------------------------------------------------------------------------- #
def get_foreground() -> Any:
    """معرّف النافئة النشطة الآن (أو None إن تعذّر)."""
    if _is_win:
        try:
            return _user32().GetForegroundWindow() or None
        except Exception:  # noqa: BLE001
            return None
    if shutil.which("xdotool"):
        # getactivewindow يحتاج Window Manager؛ getwindowfocus يعمل بدونه
        for cmd in (["xdotool", "getactivewindow"], ["xdotool", "getwindowfocus"]):
            try:
                out = subprocess.run(cmd, capture_output=True, text=True, timeout=3)
                if out.returncode == 0 and out.stdout.strip().isdigit():
                    return int(out.stdout.strip())
            except Exception:  # noqa: BLE001
                continue
    return None


def exists(handle: Any) -> bool:
    """هل ما زالت النافذة موجودة (لم يغلقها المستخدم)؟"""
    if not handle:
        return False
    if _is_win:
        try:
            return bool(_user32().IsWindow(handle))
        except Exception:  # noqa: BLE001
            return False
    return True


def get_title(handle: Any) -> str:
    """عنوان النافئة — لتمييز نوافئنا عن نوافئ المستخدم."""
    if not handle:
        return ""
    if _is_win:
        try:
            u = _user32()
            n = u.GetWindowTextLengthW(handle)
            if n <= 0:
                return ""
            import ctypes

            buf = ctypes.create_unicode_buffer(n + 1)
            u.GetWindowTextW(handle, buf, n + 1)
            return buf.value
        except Exception:  # noqa: BLE001
            return ""
    if shutil.which("xdotool"):
        try:
            out = subprocess.run(["xdotool", "getwindowname", str(handle)],
                                 capture_output=True, text=True, timeout=3)
            if out.returncode == 0:
                return out.stdout.strip()
        except Exception:  # noqa: BLE001
            return ""
    return ""


_SHELL_CLASSES = {
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "Progman",
    "WorkerW",
}


def get_class(handle: Any) -> str:
    """اسم فئة النافذة على ويندوز (لتمييز شريط المهام وسطح المكتب)."""
    if not handle or not _is_win:
        return ""
    try:
        import ctypes

        buf = ctypes.create_unicode_buffer(128)
        n = _user32().GetClassNameW(handle, buf, 128)
        return buf.value if n > 0 else ""
    except Exception:  # noqa: BLE001
        return ""


def is_shell(handle: Any) -> bool:
    """هل النافذة من نوافذ النظام (شريط المهام/سطح المكتب) فلا تصلح هدفًا للكتابة؟"""
    if not handle or not _is_win:
        return False
    return get_class(handle) in _SHELL_CLASSES


def is_own(handle: Any, own_prefixes: tuple[str, ...]) -> bool:
    """هل هذه نافذة من نوافذ مُملي نفسه (فلا تصلح هدفًا للصق)؟

    على ويندوز نقارن معرّف العملية (PID) مباشرةً — فلا يخطئ التطبيق لو فتح
    المستخدم تبويب متصفح أو ملف وورد يبدأ اسمه بـ«مُملي» أو «إملاء».
    """
    if not handle:
        return False
    if _is_win:
        try:
            import ctypes

            pid = ctypes.c_uint32(0)
            _user32().GetWindowThreadProcessId(handle, ctypes.byref(pid))
            if pid.value:
                return int(pid.value) == os.getpid()
        except Exception:  # noqa: BLE001
            pass
    if not own_prefixes:
        return False
    title = get_title(handle)
    return any(title.startswith(p) for p in own_prefixes)


def find_by_title(title: str) -> Any:
    if not title:
        return None
    if _is_win:
        try:
            return _user32().FindWindowW(None, title) or None
        except Exception:  # noqa: BLE001
            return None
    if shutil.which("xdotool"):
        try:
            ids = subprocess.run(["xdotool", "search", "--name", "."],
                                 capture_output=True, text=True, timeout=5).stdout.split()
            for wid in ids:
                if wid.isdigit() and get_title(int(wid)) == title:
                    return int(wid)
        except Exception:  # noqa: BLE001
            return None
    return None


# --------------------------------------------------------------------------- #
#  التركيز
# --------------------------------------------------------------------------- #
def restore(handle: Any, attempts: int = 6, delay: float = 0.07) -> bool:
    """إعادة تركيز النافئة بشكل موثوق — بتحقق فعلي وإعادة محاولة.

    `SetForegroundWindow` وحده يفشل كثيرًا على ويندوز، والفشل يُسكت. هنا نتجاوز
    القيد بـ`AttachThreadInput` ثم نتأكد بـ`GetForegroundWindow` ونعيد المحاولة.
    """
    if not handle:
        return False
    if _is_win:
        try:
            u, k = _user32(), _kernel32()
            if not u.IsWindow(handle):
                print(f"[focus] target غير موجود: {handle!r}", flush=True)
                return False
            if u.GetForegroundWindow() == handle:
                return True
            our = k.GetCurrentThreadId()
            for _ in range(attempts):
                if u.GetForegroundWindow() == handle:
                    return True
                fg = u.GetForegroundWindow()
                fg_thread = u.GetWindowThreadProcessId(fg, None) if fg else 0
                attached = bool(fg_thread and fg_thread != our)
                if attached:
                    u.AttachThreadInput(fg_thread, our, True)
                try:
                    # نستدعي SW_RESTORE فقط إذا كانت النافذة مصغَّرة فعلًا:
                    # استدعاؤها على نافذة مكبَّرة/مثبَّتة كان يُغيّر حجمها تلقائيًا!
                    if u.IsIconic(handle):
                        u.ShowWindow(handle, SW_RESTORE)
                    u.SetForegroundWindow(handle)
                finally:
                    if attached:
                        u.AttachThreadInput(fg_thread, our, False)
                if u.GetForegroundWindow() == handle:
                    return True
                time.sleep(delay)
            ok = u.GetForegroundWindow() == handle
            print(f"[focus] restore {'نجح' if ok else 'فشل'} لـ {handle!r}", flush=True)
            return ok
        except Exception as ex:  # noqa: BLE001
            print(f"[focus] restore خطأ: {ex}", flush=True)
            return False
    if shutil.which("xdotool"):
        for cmd in (["xdotool", "windowactivate", "--sync", str(handle)],
                    ["xdotool", "windowfocus", "--sync", str(handle)]):
            try:
                if subprocess.run(cmd, capture_output=True, timeout=3).returncode == 0:
                    return True
            except Exception:  # noqa: BLE001
                continue
    return False


def make_noactivate(handle: Any) -> bool:
    """ضبط `WS_EX_NOACTIVATE` — النقر على النافئة لا يستولي على التركيز.

    هذا شرط أن يستمرّ التطبيق الآخر مركّزًا أثناء النقر على الزر العائم،
    وإلا ذهب الكتاب إلى نافئتنا.
    """
    if not handle or not _is_win:
        return False
    try:
        u = _user32()
        style = u.GetWindowLongW(handle, GWL_EXSTYLE)
        if style & WS_EX_NOACTIVATE:
            return True
        u.SetWindowLongW(handle, GWL_EXSTYLE, style | WS_EX_NOACTIVATE)
        # بعض تطبيقات ويندوز تتجاهَل التغيير ما لم تُعاد تهيئتها
        u.SetWindowLongW(handle, GWL_EXSTYLE, u.GetWindowLongW(handle, GWL_EXSTYLE))
        got = bool(u.GetWindowLongW(handle, GWL_EXSTYLE) & WS_EX_NOACTIVATE)
        print(f"[focus] NOACTIVATE على {handle!r}: {'✅' if got else '❌'}", flush=True)
        return got
    except Exception as ex:  # noqa: BLE001
        print(f"[focus] NOACTIVATE خطأ: {ex}", flush=True)
        return False


def make_noactivate_by_title(title: str) -> bool:
    return make_noactivate(find_by_title(title))


class ForegroundTracker(threading.Thread):
    """يحفظ آخر نافئة **ليست** من نوافئنا — هدف احتياطي للكتابة.

    مفيد حين يستولي الزر العائم على التركيز رغم `WS_EX_NOACTIVATE`، أو حين
    يضغط المستخدم الزر وأمامه نافئة أخرى تمامًا.
    """

    def __init__(self, own_prefixes: tuple[str, ...], interval: float = 0.25):
        super().__init__(daemon=True, name="mumli-fg-tracker")
        self.own_prefixes = own_prefixes
        self.interval = interval
        self.last: Any = None
        self._stop = threading.Event()

    def run(self) -> None:
        while not self._stop.is_set():
            try:
                fg = get_foreground()
                if self._usable(fg):
                    self.last = fg
            except Exception:  # noqa: BLE001
                pass
            self._stop.wait(self.interval)

    def _usable(self, handle: Any) -> bool:
        return (
            bool(handle)
            and self._alive(handle)
            and not is_own(handle, self.own_prefixes)
            and not is_shell(handle)
        )

    def stop(self) -> None:
        self._stop.set()

    @staticmethod
    def _alive(handle: Any) -> bool:
        """هل النافئة موجودة فعليًا — `last` قد يبقى محفوظًا بعد إغلاق نافئته."""
        if not handle:
            return False
        if _is_win:
            try:
                return bool(_user32().IsWindow(handle))
            except Exception:  # noqa: BLE001
                return True  # تعذّر الفحص: نثق بالمعرّف ونترك الفشل لـ`restore`
        return True

    def target_for(self, captured: Any) -> Any:
        """النافئة المناسبة للكتابة: المُلتقطة إن كانت صالحة، وإلا آخر نافئة لنا."""
        if self._usable(captured):
            return captured
        if self._usable(self.last):
            return self.last
        return None


def activate_by_name(name: str) -> bool:
    """تفعيل نافئة حسب عنوانها (وضع الاختبار فقط)."""
    handle = find_by_title(name)
    return bool(handle and restore(handle))


def xdotool_available() -> bool:
    return bool(shutil.which("xdotool"))
