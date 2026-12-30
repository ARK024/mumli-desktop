"""التحكم في الماوس بالصوت + شبكة مربعات مرقّمة على الشاشة (ويندوز).

مبنية بالكامل على واجهات ويندوز الأصلية (`ctypes`) بلا أي مكتبات خارجية
وبلا متصفح إضافي — تفتح فورًا ولا تستهلك معالجًا على الأجهزة الضعيفة.

الاستخدام بالصوت:
- «الشبكة» / «شبكة الماوس» → تفتح شبكة 3×3 مرقّمة (1..9) فوق الشاشة كلها.
- «واحد» .. «تسعة» (أو 1..9) → تقرّب الشبكة داخل المربع المطلوب.
- «اضغط» / «كليك» → تنقر وسط المربع الحالي وتُغلق الشبكة.
- «كليك يمين» / «اضغط يمين» → نقر يمين في الوسط وتُغلق.
- «دبل كليك» / «اضغط مرتين» → نقر مزدوج وتُغلق.
- «اقفل الشبكة» / «إلغاء» / «خروج» → إغلاق بلا نقر.
"""

from __future__ import annotations

import sys
import threading
from typing import Any

_is_win = sys.platform.startswith("win")

MOUSEEVENTF_LEFTDOWN = 0x0002
MOUSEEVENTF_LEFTUP = 0x0004
MOUSEEVENTF_RIGHTDOWN = 0x0008
MOUSEEVENTF_RIGHTUP = 0x0010
MOUSEEVENTF_WHEEL = 0x0800
WHEEL_DELTA = 120

WS_POPUP = 0x80000000
WS_EX_TOPMOST = 0x00000008
WS_EX_TOOLWINDOW = 0x00000080
WS_EX_NOACTIVATE = 0x08000000
WS_EX_LAYERED = 0x00080000
WS_EX_TRANSPARENT = 0x00000020
LWA_ALPHA = 0x00000002
SW_SHOWNOACTIVATE = 4
WM_PAINT = 0x000F
WM_DESTROY = 0x0002
WM_QUIT = 0x0012
WM_USER_UPDATE = 0x0400 + 77
ERROR_CLASS_ALREADY_EXISTS = 1410
SM_XVIRTUALSCREEN = 76
SM_YVIRTUALSCREEN = 77
SM_CXVIRTUALSCREEN = 78
SM_CYVIRTUALSCREEN = 79

# خريطة أسماء الأرقام العربية والإنجليزية إلى 1..9
DIGIT_WORDS: dict[str, int] = {
    "1": 1, "١": 1, "واحد": 1, "واحدة": 1, "one": 1,
    "2": 2, "٢": 2, "اثنين": 2, "اتنين": 2, "اثنان": 2, "two": 2,
    "3": 3, "٣": 3, "ثلاثة": 3, "تلاتة": 3, "تلاته": 3, "تلات": 3, "three": 3,
    "4": 4, "٤": 4, "اربعة": 4, "أربعة": 4, "اربع": 4, "four": 4,
    "5": 5, "٥": 5, "خمسة": 5, "خمسه": 5, "خمس": 5, "five": 5,
    "6": 6, "٦": 6, "ستة": 6, "سته": 6, "ست": 6, "six": 6,
    "7": 7, "٧": 7, "سبعة": 7, "سبعه": 7, "سبع": 7, "seven": 7,
    "8": 8, "٨": 8, "ثمانية": 8, "تمانية": 8, "تمانيه": 8, "تمان": 8, "eight": 8,
    "9": 9, "٩": 9, "تسعة": 9, "تسعه": 9, "تسع": 9, "nine": 9,
}


def parse_grid_digit(normalized_text: str) -> int | None:
    """استخراج رقم مربع (1..9) من نص مُطبَّع، أو None."""
    tok = (normalized_text or "").strip()
    if tok in DIGIT_WORDS:
        return DIGIT_WORDS[tok]
    # صيغة مثل "رقم 5" أو "مربع 3"
    parts = tok.split()
    if len(parts) == 2 and parts[0] in ("رقم", "مربع", "خانه", "cell", "grid"):
        return DIGIT_WORDS.get(parts[1])
    return None


def subdivide_rect(rect: tuple[int, int, int, int], digit: int) -> tuple[int, int, int, int]:
    """تقسيم المستطيل (x1, y1, x2, y2) إلى 3×3 وإرجاع المربع رقم `digit` (1..9)."""
    if not 1 <= digit <= 9:
        return rect
    x1, y1, x2, y2 = rect
    idx = digit - 1
    row, col = divmod(idx, 3)
    w = x2 - x1
    h = y2 - y1
    nx1 = x1 + (w * col) // 3
    nx2 = x1 + (w * (col + 1)) // 3
    ny1 = y1 + (h * row) // 3
    ny2 = y1 + (h * (row + 1)) // 3
    # منع تقلّص المربع لصفر
    if nx2 <= nx1 + 6 or ny2 <= ny1 + 6:
        return rect
    return (nx1, ny1, nx2, ny2)


def rect_center(rect: tuple[int, int, int, int]) -> tuple[int, int]:
    x1, y1, x2, y2 = rect
    return ((x1 + x2) // 2, (y1 + y2) // 2)


# --------------------------------------------------------------------------- #
#  أفعال الماوس
# --------------------------------------------------------------------------- #
def _screen_rect() -> tuple[int, int, int, int]:
    """مساحة الشاشة الكاملة (تدعم الشاشات المتعددة على ويندوز)."""
    if not _is_win:
        return (0, 0, 1920, 1080)
    try:
        import ctypes

        u = ctypes.windll.user32
        u.GetSystemMetrics.argtypes = [ctypes.c_int]
        u.GetSystemMetrics.restype = ctypes.c_int
        vw = int(u.GetSystemMetrics(SM_CXVIRTUALSCREEN))
        vh = int(u.GetSystemMetrics(SM_CYVIRTUALSCREEN))
        if vw > 0 and vh > 0:
            vx = int(u.GetSystemMetrics(SM_XVIRTUALSCREEN))
            vy = int(u.GetSystemMetrics(SM_YVIRTUALSCREEN))
            return (vx, vy, vx + vw, vy + vh)
        return (0, 0, int(u.GetSystemMetrics(0)), int(u.GetSystemMetrics(1)))
    except Exception:  # noqa: BLE001
        return (0, 0, 1920, 1080)


def move_to(x: int, y: int) -> bool:
    if not _is_win:
        return False
    try:
        import ctypes

        ctypes.windll.user32.SetCursorPos(int(x), int(y))
        return True
    except Exception:  # noqa: BLE001
        return False


def click(button: str = "left", double: bool = False, pos: tuple[int, int] | None = None) -> bool:
    if not _is_win:
        return False
    try:
        import ctypes
        import time

        u = ctypes.windll.user32
        if pos is not None:
            u.SetCursorPos(int(pos[0]), int(pos[1]))
            time.sleep(0.02)
        if button == "right":
            down, up = MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP
        else:
            down, up = MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP
        reps = 2 if double else 1
        for i in range(reps):
            u.mouse_event(down, 0, 0, 0, 0)
            u.mouse_event(up, 0, 0, 0, 0)
            if i + 1 < reps:
                time.sleep(0.04)
        return True
    except Exception:  # noqa: BLE001
        return False


def scroll(lines: int) -> bool:
    """تمرير عجلة الماوس (+ لأعلى، - لأسفل)."""
    if not _is_win:
        return False
    try:
        import ctypes

        delta = int(lines) * WHEEL_DELTA
        ctypes.windll.user32.mouse_event(MOUSEEVENTF_WHEEL, 0, 0, delta, 0)
        return True
    except Exception:  # noqa: BLE001
        return False


def nudge(dx: int, dy: int) -> bool:
    """تحريك مؤشر الماوس مسافة دقيقة من مكانه الحالي."""
    if not _is_win:
        return False
    try:
        import ctypes
        from ctypes import wintypes

        u = ctypes.windll.user32
        pt = wintypes.POINT()
        if not u.GetCursorPos(ctypes.byref(pt)):
            return False
        u.SetCursorPos(int(pt.x + dx), int(pt.y + dy))
        return True
    except Exception:  # noqa: BLE001
        return False


def drag_start() -> bool:
    """بدء السحب (الضغط المستمر على الزر الأيسر)."""
    if not _is_win:
        return False
    try:
        import ctypes

        ctypes.windll.user32.mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0)
        return True
    except Exception:  # noqa: BLE001
        return False


def drag_end() -> bool:
    """إنهاء السحب (ترك الزر الأيسر)."""
    if not _is_win:
        return False
    try:
        import ctypes

        ctypes.windll.user32.mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0)
        return True
    except Exception:  # noqa: BLE001
        return False


# --------------------------------------------------------------------------- #
#  شبكة الماوس المرقّمة (طبقة شفافة أعلى كل النوافذ — Win32 خالص)
# --------------------------------------------------------------------------- #
class MouseGrid:
    """حالة شبكة الماوس + نافذة العرض الخفيفة على ويندوز."""

    def __init__(self) -> None:
        self._lock = threading.Lock()
        self.active = False
        self.rect: tuple[int, int, int, int] = _screen_rect()
        self._hwnd: Any = None
        self._tid: int = 0
        self._thread: threading.Thread | None = None
        self._wndproc_ref: Any = None
        self._ready = threading.Event()
        self._gen = 0  # يمنع نافذة قديمة من الظهور إذا أُستدعي hide() فور show()

    def show(self) -> bool:
        with self._lock:
            self.rect = _screen_rect()
            self.active = True
            self._gen += 1
            gen = self._gen
            hwnd = self._hwnd
        if not _is_win:
            return True
        if hwnd:
            self._invalidate()
            return True
        self._ready.clear()
        self._thread = threading.Thread(
            target=self._run_overlay, args=(gen,), daemon=True, name="mumli-mouse-grid"
        )
        self._thread.start()
        return True

    def reset(self) -> bool:
        with self._lock:
            if not self.active:
                return False
            self.rect = _screen_rect()
        self._invalidate()
        return True

    def zoom(self, digit: int) -> bool:
        with self._lock:
            if not self.active or not 1 <= digit <= 9:
                return False
            self.rect = subdivide_rect(self.rect, digit)
        self._invalidate()
        return True

    def click_center(self, button: str = "left", double: bool = False) -> bool:
        with self._lock:
            if not self.active:
                return False
            pos = rect_center(self.rect)
        self.hide()
        return click(button=button, double=double, pos=pos)

    def hide(self) -> None:
        with self._lock:
            self.active = False
            self._gen += 1
            hwnd, self._hwnd = self._hwnd, None
            tid, self._tid = self._tid, 0
        if _is_win and hwnd:
            try:
                import ctypes
                from ctypes import wintypes

                u = ctypes.windll.user32
                u.DestroyWindow.argtypes = [wintypes.HWND]
                u.DestroyWindow.restype = wintypes.BOOL
                u.DestroyWindow(hwnd)
            except Exception:  # noqa: BLE001
                pass
        if _is_win and tid:
            try:
                import ctypes
                from ctypes import wintypes

                u = ctypes.windll.user32
                u.PostThreadMessageW.argtypes = [
                    wintypes.DWORD, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM
                ]
                u.PostThreadMessageW.restype = wintypes.BOOL
                u.PostThreadMessageW(wintypes.DWORD(tid), WM_QUIT, 0, 0)
            except Exception:  # noqa: BLE001
                pass

    def _invalidate(self) -> None:
        if not _is_win:
            return
        hwnd = self._hwnd
        if hwnd:
            try:
                import ctypes
                from ctypes import wintypes

                u = ctypes.windll.user32
                u.PostMessageW.argtypes = [
                    wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM
                ]
                u.PostMessageW.restype = wintypes.BOOL
                u.PostMessageW(hwnd, WM_USER_UPDATE, 0, 0)
            except Exception:  # noqa: BLE001
                pass

    def _run_overlay(self, gen: int = 0) -> None:
        import ctypes
        from ctypes import wintypes

        u = ctypes.windll.user32
        g = ctypes.windll.gdi32
        k = ctypes.windll.kernel32
        LRESULT = ctypes.c_ssize_t
        WNDPROC = ctypes.WINFUNCTYPE(
            LRESULT, wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM
        )

        class WNDCLASSEXW(ctypes.Structure):
            _fields_ = [
                ("cbSize", wintypes.UINT),
                ("style", wintypes.UINT),
                ("lpfnWndProc", WNDPROC),
                ("cbClsExtra", ctypes.c_int),
                ("cbWndExtra", ctypes.c_int),
                ("hInstance", wintypes.HINSTANCE),
                ("hIcon", wintypes.HICON),
                ("hCursor", wintypes.HICON),
                ("hbrBackground", wintypes.HBRUSH),
                ("lpszMenuName", wintypes.LPCWSTR),
                ("lpszClassName", wintypes.LPCWSTR),
                ("hIconSm", wintypes.HICON),
            ]

        class PAINTSTRUCT(ctypes.Structure):
            _fields_ = [
                ("hdc", wintypes.HDC),
                ("fErase", wintypes.BOOL),
                ("rcPaint", wintypes.RECT),
                ("fRestore", wintypes.BOOL),
                ("fIncUpdate", wintypes.BOOL),
                ("rgbReserved", ctypes.c_byte * 32),
            ]

        k.GetModuleHandleW.argtypes = [wintypes.LPCWSTR]
        k.GetModuleHandleW.restype = wintypes.HMODULE
        k.GetCurrentThreadId.argtypes = []
        k.GetCurrentThreadId.restype = ctypes.c_uint32
        k.GetLastError.argtypes = []
        k.GetLastError.restype = wintypes.DWORD
        u.DefWindowProcW.argtypes = [
            wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM
        ]
        u.DefWindowProcW.restype = LRESULT
        u.BeginPaint.argtypes = [wintypes.HWND, ctypes.POINTER(PAINTSTRUCT)]
        u.BeginPaint.restype = wintypes.HDC
        u.EndPaint.argtypes = [wintypes.HWND, ctypes.POINTER(PAINTSTRUCT)]
        u.EndPaint.restype = wintypes.BOOL
        u.FillRect.argtypes = [wintypes.HDC, ctypes.POINTER(wintypes.RECT), wintypes.HBRUSH]
        u.FillRect.restype = ctypes.c_int
        u.DrawTextW.argtypes = [
            wintypes.HDC, wintypes.LPCWSTR, ctypes.c_int,
            ctypes.POINTER(wintypes.RECT), wintypes.UINT,
        ]
        u.DrawTextW.restype = ctypes.c_int
        u.InvalidateRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT), wintypes.BOOL]
        u.InvalidateRect.restype = wintypes.BOOL
        u.PostQuitMessage.argtypes = [ctypes.c_int]
        u.ShowWindow.argtypes = [wintypes.HWND, ctypes.c_int]
        u.ShowWindow.restype = wintypes.BOOL
        u.RegisterClassExW.argtypes = [ctypes.POINTER(WNDCLASSEXW)]
        u.RegisterClassExW.restype = wintypes.ATOM
        u.SetLayeredWindowAttributes.argtypes = [
            wintypes.HWND, wintypes.COLORREF, ctypes.c_ubyte, wintypes.DWORD
        ]
        u.SetLayeredWindowAttributes.restype = wintypes.BOOL
        u.CreateWindowExW.argtypes = [
            wintypes.DWORD, wintypes.LPCWSTR, wintypes.LPCWSTR, wintypes.DWORD,
            ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int,
            wintypes.HWND, wintypes.HMENU, wintypes.HINSTANCE, wintypes.LPVOID,
        ]
        u.CreateWindowExW.restype = wintypes.HWND
        u.GetMessageW.argtypes = [
            ctypes.POINTER(wintypes.MSG), wintypes.HWND, wintypes.UINT, wintypes.UINT
        ]
        u.GetMessageW.restype = ctypes.c_int
        u.TranslateMessage.argtypes = [ctypes.POINTER(wintypes.MSG)]
        u.DispatchMessageW.argtypes = [ctypes.POINTER(wintypes.MSG)]
        u.DispatchMessageW.restype = LRESULT
        u.DestroyWindow.argtypes = [wintypes.HWND]
        u.DestroyWindow.restype = wintypes.BOOL
        g.CreateSolidBrush.argtypes = [wintypes.COLORREF]
        g.CreateSolidBrush.restype = wintypes.HBRUSH
        g.CreatePen.argtypes = [ctypes.c_int, ctypes.c_int, wintypes.COLORREF]
        g.CreatePen.restype = wintypes.HPEN
        g.GetStockObject.argtypes = [ctypes.c_int]
        g.GetStockObject.restype = wintypes.HGDIOBJ
        g.SelectObject.argtypes = [wintypes.HDC, wintypes.HGDIOBJ]
        g.SelectObject.restype = wintypes.HGDIOBJ
        g.DeleteObject.argtypes = [wintypes.HGDIOBJ]
        g.DeleteObject.restype = wintypes.BOOL
        g.Rectangle.argtypes = [
            wintypes.HDC, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int
        ]
        g.Rectangle.restype = wintypes.BOOL
        g.MoveToEx.argtypes = [wintypes.HDC, ctypes.c_int, ctypes.c_int, ctypes.c_void_p]
        g.MoveToEx.restype = wintypes.BOOL
        g.LineTo.argtypes = [wintypes.HDC, ctypes.c_int, ctypes.c_int]
        g.LineTo.restype = wintypes.BOOL
        g.SetBkMode.argtypes = [wintypes.HDC, ctypes.c_int]
        g.SetBkMode.restype = ctypes.c_int
        g.SetTextColor.argtypes = [wintypes.HDC, wintypes.COLORREF]
        g.SetTextColor.restype = wintypes.COLORREF
        g.CreateFontW.argtypes = [
            ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int,
            ctypes.c_int, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD,
            wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD,
            wintypes.DWORD, wintypes.LPCWSTR,
        ]
        g.CreateFontW.restype = wintypes.HFONT

        def _paint(hwnd: Any) -> None:
            ps = PAINTSTRUCT()
            hdc = u.BeginPaint(hwnd, ctypes.byref(ps))
            try:
                sx1, sy1, sx2, sy2 = _screen_rect()
                bg = g.CreateSolidBrush(0x0015110F)
                full = wintypes.RECT(sx1, sy1, sx2, sy2)
                u.FillRect(hdc, ctypes.byref(full), bg)
                g.DeleteObject(bg)

                with self._lock:
                    x1, y1, x2, y2 = self.rect
                pen = g.CreatePen(0, 2, 0x00FFD24F)  # خط واضح سماوي/ذهبي
                old_pen = g.SelectObject(hdc, pen)
                old_brush = g.SelectObject(hdc, g.GetStockObject(5))  # NULL_BRUSH
                g.Rectangle(hdc, x1, y1, x2, y2)
                w, h = x2 - x1, y2 - y1
                for i in (1, 2):
                    gx = x1 + (w * i) // 3
                    gy = y1 + (h * i) // 3
                    g.MoveToEx(hdc, gx, y1, None)
                    g.LineTo(hdc, gx, y2)
                    g.MoveToEx(hdc, x1, gy, None)
                    g.LineTo(hdc, x2, gy)
                g.SelectObject(hdc, old_pen)
                g.SelectObject(hdc, old_brush)
                g.DeleteObject(pen)

                # كتابة الأرقام 1..9 في منتصف كل مربع
                g.SetBkMode(hdc, 1)  # TRANSPARENT
                g.SetTextColor(hdc, 0x00FFFFFF)
                font_h = max(16, min(54, min(w, h) // 6))
                font = g.CreateFontW(
                    font_h, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 0, 0, "Segoe UI"
                )
                old_font = g.SelectObject(hdc, font)
                for d in range(1, 10):
                    cx1, cy1, cx2, cy2 = subdivide_rect((x1, y1, x2, y2), d)
                    cr = wintypes.RECT(cx1, cy1, cx2, cy2)
                    u.DrawTextW(hdc, str(d), 1, ctypes.byref(cr), 0x01 | 0x04 | 0x20)
                g.SelectObject(hdc, old_font)
                g.DeleteObject(font)
            finally:
                u.EndPaint(hwnd, ctypes.byref(ps))

        def _wndproc(hwnd: Any, msg: int, wp: int, lp: int) -> int:
            if msg == WM_PAINT:
                _paint(hwnd)
                return 0
            if msg == WM_USER_UPDATE:
                u.InvalidateRect(hwnd, None, True)
                return 0
            if msg == WM_DESTROY:
                u.PostQuitMessage(0)
                return 0
            return int(u.DefWindowProcW(hwnd, msg, wp, lp))

        self._wndproc_ref = WNDPROC(_wndproc)
        hinst = k.GetModuleHandleW(None)
        cls_name = "MumliMouseGridClass"
        wc = WNDCLASSEXW()
        wc.cbSize = ctypes.sizeof(WNDCLASSEXW)
        wc.lpfnWndProc = self._wndproc_ref
        wc.hInstance = hinst
        wc.lpszClassName = cls_name
        if not u.RegisterClassExW(ctypes.byref(wc)):
            if k.GetLastError() != ERROR_CLASS_ALREADY_EXISTS:
                with self._lock:
                    self.active = False
                self._ready.set()
                return

        with self._lock:
            if not self.active or gen != self._gen:
                self._ready.set()
                return

        x1, y1, x2, y2 = _screen_rect()
        ex_style = (
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
            | WS_EX_LAYERED | WS_EX_TRANSPARENT
        )
        hwnd = u.CreateWindowExW(
            ex_style, cls_name, "Mumli Grid", WS_POPUP,
            x1, y1, x2 - x1, y2 - y1, None, None, hinst, None,
        )
        if not hwnd:
            with self._lock:
                self.active = False
            self._ready.set()
            return
        with self._lock:
            if not self.active or gen != self._gen:
                u.DestroyWindow(hwnd)
                self._ready.set()
                return
            self._tid = int(k.GetCurrentThreadId())
            self._hwnd = hwnd
        self._ready.set()
        u.SetLayeredWindowAttributes(hwnd, 0, 125, LWA_ALPHA)
        u.ShowWindow(hwnd, SW_SHOWNOACTIVATE)
        try:
            msg = wintypes.MSG()
            while u.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
                u.TranslateMessage(ctypes.byref(msg))
                u.DispatchMessageW(ctypes.byref(msg))
        finally:
            self._hwnd = None
            self._tid = 0
