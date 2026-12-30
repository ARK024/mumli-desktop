# -*- coding: utf-8 -*-
"""أيقونة منطقة الإشعارات (system tray) — ctypes خالص بلا مكتبات إضافية.

لماذا ctypes مباشرة: pystray/Pillow يستوردان PIL وnumpy ويشلّان الإقلاع على
الجهاز الصغير. هنا Win32 مباشرة: نافذة رسالة مخفية + Shell_NotifyIcon +
قائمة TrackPopupMenu + أيقونة مرسومة برمجيًا (CreateDIBSection/Ellipse).

ملاحظات ويندوز 64-بت (لا يُستغفل فيها):
- كل نداء Win32 له `argtypes/restype` صريح — الافتراضي `c_int` يقصّ أوابط
  64-بت (HICON/HDC/HMENU) فيحدث انهيار غامض.
- `FillRect` و`DestroyIcon` في user32 لا في gdi32.
- GDI يكتب alpha=0 في قسم DIB، فنضبط قناة الشفافية يدويًا وإلا ظهرت الأيقونة
  سوداء/مخفية عند CreateIconIndirect.
"""

from __future__ import annotations

import ctypes
import sys
import threading
import time
from typing import Callable

_IS_WIN = sys.platform.startswith("win")

# ---------------------------------------------------------------- win32
# تُحمَّل عند الاستيراد على ويندوز فقط — تبقى الوحدة قابلة للاستيراد والاختبار
# على لينكس/ماك بلا AttributeError.
user32 = None
shell32 = None
gdi32 = None
kernel32 = None

WM_USER = 0x0400
WM_NULL = 0x0000
WM_COMMAND = 0x0111
WM_DESTROY = 0x0002
WM_LBUTTONUP = 0x0202
WM_RBUTTONUP = 0x0205
TRAY_CB_MSG = WM_USER + 100

NIM_ADD = 0x00000000
NIM_MODIFY = 0x00000001
NIM_DELETE = 0x00000002
NIF_MESSAGE = 0x00000001
NIF_ICON = 0x00000002
NIF_TIP = 0x00000004
NIF_INFO = 0x00000010

NIIF_INFO = 0x00000001
NIIF_WARNING = 0x00000002
NIIF_ERROR = 0x00000003

MF_STRING = 0x00000000
MF_SEPARATOR = 0x00000800
MF_CHECKED = 0x00000008
TPM_RIGHTBUTTON = 0x0002
TPM_RETURNCMD = 0x0100
ERROR_CLASS_ALREADY_EXISTS = 1410

# بنود القائمة
ID_TOGGLE = 100
ID_MODE_DICTATE = 101
ID_MODE_COMMAND = 102
ID_MODE_CODE = 103
ID_OPEN = 110
ID_QUIT = 111

# ---------------------------------------------------------------- أعلام x64
# (بدونها يُفسَّر كل عودة كـ c_int وتُقصّ الأوابط على 64-بت)
_WNDPROC = None
if _IS_WIN:
    user32 = ctypes.windll.user32
    shell32 = ctypes.windll.shell32
    gdi32 = ctypes.windll.gdi32
    kernel32 = ctypes.windll.kernel32

    user32.GetDC.argtypes = [ctypes.c_void_p]
    user32.GetDC.restype = ctypes.c_void_p
    user32.ReleaseDC.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    user32.FillRect.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p]
    user32.FillRect.restype = ctypes.c_int
    user32.CreateIconIndirect.argtypes = [ctypes.c_void_p]
    user32.CreateIconIndirect.restype = ctypes.c_void_p
    user32.DestroyIcon.argtypes = [ctypes.c_void_p]
    user32.DestroyIcon.restype = ctypes.c_int
    user32.RegisterClassW.argtypes = [ctypes.c_void_p]
    user32.RegisterClassW.restype = ctypes.c_uint16  # ATOM
    user32.CreateWindowExW.argtypes = [
        ctypes.c_uint, ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_uint,
        ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int,
        ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p,
    ]
    user32.CreateWindowExW.restype = ctypes.c_void_p
    user32.PostMessageW.argtypes = [ctypes.c_void_p, ctypes.c_uint,
                                    ctypes.c_size_t, ctypes.c_size_t]
    user32.PostMessageW.restype = ctypes.c_int
    user32.DefWindowProcW.argtypes = [ctypes.c_void_p, ctypes.c_uint,
                                      ctypes.c_size_t, ctypes.c_size_t]
    user32.DefWindowProcW.restype = ctypes.c_ssize_t
    user32.GetMessageW.argtypes = [ctypes.c_void_p, ctypes.c_void_p,
                                   ctypes.c_uint, ctypes.c_uint]
    user32.GetMessageW.restype = ctypes.c_int
    user32.TranslateMessage.argtypes = [ctypes.c_void_p]
    user32.DispatchMessageW.argtypes = [ctypes.c_void_p]
    user32.DispatchMessageW.restype = ctypes.c_ssize_t
    user32.PostQuitMessage.argtypes = [ctypes.c_int]
    user32.CreatePopupMenu.restype = ctypes.c_void_p
    user32.AppendMenuW.argtypes = [ctypes.c_void_p, ctypes.c_uint,
                                   ctypes.c_size_t, ctypes.c_wchar_p]
    user32.DestroyMenu.argtypes = [ctypes.c_void_p]
    user32.GetCursorPos.argtypes = [ctypes.c_void_p]
    user32.SetForegroundWindow.argtypes = [ctypes.c_void_p]
    user32.SetForegroundWindow.restype = ctypes.c_int
    user32.TrackPopupMenu.argtypes = [ctypes.c_void_p, ctypes.c_uint,
                                      ctypes.c_int, ctypes.c_int, ctypes.c_int,
                                      ctypes.c_void_p, ctypes.c_void_p]
    user32.TrackPopupMenu.restype = ctypes.c_int
    shell32.Shell_NotifyIconW.argtypes = [ctypes.c_uint, ctypes.c_void_p]
    shell32.Shell_NotifyIconW.restype = ctypes.c_int
    gdi32.CreateCompatibleDC.argtypes = [ctypes.c_void_p]
    gdi32.CreateCompatibleDC.restype = ctypes.c_void_p
    gdi32.CreateDIBSection.argtypes = [ctypes.c_void_p, ctypes.c_void_p,
                                       ctypes.c_uint, ctypes.c_void_p,
                                       ctypes.c_void_p, ctypes.c_uint32]
    gdi32.CreateDIBSection.restype = ctypes.c_void_p
    gdi32.SelectObject.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    gdi32.SelectObject.restype = ctypes.c_void_p
    gdi32.CreateSolidBrush.argtypes = [ctypes.c_uint32]
    gdi32.CreateSolidBrush.restype = ctypes.c_void_p
    gdi32.CreatePen.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_uint32]
    gdi32.CreatePen.restype = ctypes.c_void_p
    gdi32.CreateBitmap.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_int,
                                   ctypes.c_int, ctypes.c_void_p]
    gdi32.CreateBitmap.restype = ctypes.c_void_p
    gdi32.Ellipse.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int,
                              ctypes.c_int, ctypes.c_int]
    gdi32.DeleteObject.argtypes = [ctypes.c_void_p]
    gdi32.DeleteDC.argtypes = [ctypes.c_void_p]
    kernel32.GetModuleHandleW.argtypes = [ctypes.c_wchar_p]
    kernel32.GetModuleHandleW.restype = ctypes.c_void_p
    kernel32.GetLastError.restype = ctypes.c_uint32

    _WNDPROC = ctypes.WINFUNCTYPE(
        ctypes.c_ssize_t, ctypes.c_void_p, ctypes.c_uint,
        ctypes.c_size_t, ctypes.c_size_t,
    )


class NOTIFYICONDATAW(ctypes.Structure):
    _fields_ = [
        ("cbSize", ctypes.c_uint),
        ("hWnd", ctypes.c_void_p),
        ("uID", ctypes.c_uint),
        ("uFlags", ctypes.c_uint),
        ("uCallbackMessage", ctypes.c_uint),
        ("hIcon", ctypes.c_void_p),
        ("szTip", ctypes.c_wchar * 128),
        ("dwState", ctypes.c_uint),
        ("dwStateMask", ctypes.c_uint),
        ("szInfo", ctypes.c_wchar * 256),
        ("uTimeoutOrVersion", ctypes.c_uint),
        ("szInfoTitle", ctypes.c_wchar * 64),
        ("dwInfoFlags", ctypes.c_uint),
        ("guidItem", ctypes.c_byte * 16),
        ("hBalloonIcon", ctypes.c_void_p),
    ]


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", ctypes.c_uint32),
        ("biWidth", ctypes.c_int32),
        ("biHeight", ctypes.c_int32),
        ("biPlanes", ctypes.c_uint16),
        ("biBitCount", ctypes.c_uint16),
        ("biCompression", ctypes.c_uint32),
        ("biSizeImage", ctypes.c_uint32),
        ("biXPelsPerMeter", ctypes.c_int32),
        ("biYPelsPerMeter", ctypes.c_int32),
        ("biClrUsed", ctypes.c_uint32),
        ("biClrImportant", ctypes.c_uint32),
    ]


class ICONINFO(ctypes.Structure):
    _fields_ = [
        ("fIcon", ctypes.c_int32),
        ("xHotspot", ctypes.c_uint32),
        ("yHotspot", ctypes.c_uint32),
        ("hbmMask", ctypes.c_void_p),
        ("hbmColor", ctypes.c_void_p),
    ]


class POINT(ctypes.Structure):
    _fields_ = [("x", ctypes.c_long), ("y", ctypes.c_long)]


class RECT(ctypes.Structure):
    _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long),
                ("right", ctypes.c_long), ("bottom", ctypes.c_long)]


class WNDCLASS(ctypes.Structure):
    _fields_ = [
        ("style", ctypes.c_uint),
        ("lpfnWndProc", ctypes.c_void_p),
        ("cbClsExtra", ctypes.c_int),
        ("cbWndExtra", ctypes.c_int),
        ("hInstance", ctypes.c_void_p),
        ("hIcon", ctypes.c_void_p),
        ("hCursor", ctypes.c_void_p),
        ("hbrBackground", ctypes.c_void_p),
        ("lpszMenuName", ctypes.c_wchar_p),
        ("lpszClassName", ctypes.c_wchar_p),
    ]


class MSG(ctypes.Structure):
    _fields_ = [
        ("hwnd", ctypes.c_void_p),
        ("message", ctypes.c_uint),
        ("wParam", ctypes.c_size_t),
        ("lParam", ctypes.c_size_t),
        ("time", ctypes.c_uint32),
        ("pt", POINT),
        ("lPrivate", ctypes.c_uint32),
    ]


def _make_icon(recording: bool) -> int:
    """أيقونة 32×32: دائرة زرقاء (يستمع) أو رمادية (متوقف) — حواف شفافة."""
    if not _IS_WIN or user32 is None or gdi32 is None:
        return 0
    w = h = 32
    hdc = user32.GetDC(0)
    bmi = BITMAPINFOHEADER(ctypes.sizeof(BITMAPINFOHEADER), w, -h, 1, 32, 0,
                           0, 0, 0, 0, 0)
    bits = ctypes.c_void_p()
    hbm = gdi32.CreateDIBSection(hdc, ctypes.byref(bmi), 0,
                                 ctypes.byref(bits), None, 0)
    hdc_mem = gdi32.CreateCompatibleDC(hdc)
    gdi32.SelectObject(hdc_mem, hbm)
    # خلفية داكنة موحّدة (BGR) — تُقص لاحقًا خارج الدائرة بالشفافية
    bg = gdi32.CreateSolidBrush(0x00181B21)
    user32.FillRect(hdc_mem, ctypes.byref(RECT(0, 0, w, h)), bg)
    gdi32.DeleteObject(bg)
    # الدائرة: لون + حدّ أفتح — نحفظ الكائنات المختارة قبل حذفها
    color = 0x002E74F5 if recording else 0x00555B66  # BGR
    edge = 0x00E8EAED if recording else 0x008A919C
    pen = gdi32.CreatePen(0, 2, edge)
    br = gdi32.CreateSolidBrush(color)
    old_pen = gdi32.SelectObject(hdc_mem, pen)
    old_br = gdi32.SelectObject(hdc_mem, br)
    gdi32.Ellipse(hdc_mem, 5, 5, w - 5, h - 5)
    gdi32.SelectObject(hdc_mem, old_pen)
    gdi32.SelectObject(hdc_mem, old_br)
    gdi32.DeleteObject(pen)
    gdi32.DeleteObject(br)
    gdi32.DeleteDC(hdc_mem)
    user32.ReleaseDC(0, hdc)
    if not hbm or not bits:
        return 0

    # GDI يكتب alpha=0 دائمًا: نضبطها يدويًا (شفاف خارج الدائرة، معتم داخلها)
    buf = ctypes.cast(bits, ctypes.POINTER(ctypes.c_uint8))
    cx = cy = (w - 1) / 2.0
    radius2 = ((w - 10) / 2.0) ** 2  # نصف قطر Ellipse(5,5,w-5,h-5)
    idx = 0
    for y in range(h):
        for x in range(w):
            dx, dy = x - cx, y - cy
            buf[idx + 3] = 255 if (dx * dx + dy * dy) <= radius2 else 0
            idx += 4

    # قناع 1bpp: كل البكسلات معتمة — الشفافية من قناة alpha في DIB
    mask = gdi32.CreateBitmap(w, h, 1, 1, b"\x00" * (4 * h))
    ii = ICONINFO(1, 0, 0, mask, hbm)
    hicon = user32.CreateIconIndirect(ctypes.byref(ii))
    if mask:
        gdi32.DeleteObject(mask)
    gdi32.DeleteObject(hbm)
    return int(hicon or 0)


class Tray:
    """أيقونة الـ tray: نقر يسار = بدء/إيقاف، يمين = قائمة، balloons للتغذية الراجعة."""

    def __init__(
        self,
        on_toggle: Callable[[], None],
        on_open: Callable[[], None],
        on_quit: Callable[[], None],
        on_mode: Callable[[str], None],
        *,
        recording: bool = False,
        mode: str = "dictate",
        tooltip: str = "مُملي — نقر يسار للبدء/الإيقاف · يمين للقائمة",
    ) -> None:
        self._on_toggle = on_toggle
        self._on_open = on_open
        self._on_quit = on_quit
        self._on_mode = on_mode
        self._recording = recording
        self._mode = mode
        self._tooltip = tooltip
        self._hwnd: int | None = None
        self._hicon = 0
        self._added = False
        self._thread: threading.Thread | None = None
        self._ready = threading.Event()
        self._proc_ref = None  # يمنع جمع الـ GC للـ callback
        self._last_click = 0.0

    # ------------------------------------------------------------ دورة الحياة
    def start(self) -> bool:
        """ينشئ النافذة المخفية وحلقة الرسائل في خيط منفصل — True عند النجاح."""
        if not _IS_WIN:
            return False
        self._thread = threading.Thread(target=self._run, daemon=True,
                                        name="mumli-tray")
        self._thread.start()
        if not self._ready.wait(timeout=5.0):
            print("[tray] فشل إنشاء نافذة الرسائل (مهلة 5s)", flush=True)
            return False
        return self._hwnd is not None

    def _run(self) -> None:
        try:
            cls = "MumliTrayClass"
            self._proc_ref = _WNDPROC(self._wndproc)  # تُبقى مرجعًا حيًّا
            hinst = kernel32.GetModuleHandleW(None)
            wc = WNDCLASS()
            wc.lpfnWndProc = ctypes.cast(self._proc_ref, ctypes.c_void_p)
            wc.hInstance = hinst
            wc.lpszClassName = cls
            if not user32.RegisterClassW(ctypes.byref(wc)):
                if kernel32.GetLastError() != ERROR_CLASS_ALREADY_EXISTS:
                    raise OSError("RegisterClassW فشل")
            # نافئة علوية مخفية (بلا WS_VISIBLE): تصلها رسائل الـ tray وتقبل
            # SetForegroundWindow لقائمة القائمة — خلافًا لنافذة message-only.
            self._hwnd = user32.CreateWindowExW(
                0, cls, "مُملي", 0, 0, 0, 0, 0,
                None, None, hinst, None)
            if not self._hwnd:
                raise OSError("CreateWindowExW فشل")
            self._hicon = _make_icon(self._recording)
            self._add_icon()
            self._ready.set()
            msg = MSG()
            while user32.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
                user32.TranslateMessage(ctypes.byref(msg))
                user32.DispatchMessageW(ctypes.byref(msg))
        except Exception as ex:  # noqa: BLE001
            print(f"[tray] خطأ: {ex}", flush=True)
            self._ready.set()

    def stop(self) -> None:
        """إزالة الأيقونة وإنهاء حلقة الرسائل وتحرير مقبض الأيقونة."""
        if not _IS_WIN:
            return
        hwnd, self._hwnd = self._hwnd, None
        th, self._thread = self._thread, None
        if hwnd:
            self._del_icon()
            user32.PostMessageW(hwnd, WM_DESTROY, 0, 0)
        if th is not None and th.is_alive() and th is not threading.current_thread():
            th.join(timeout=1.5)
        hicon, self._hicon = self._hicon, 0
        if hicon:
            user32.DestroyIcon(hicon)

    # ------------------------------------------------------------ الأيقونة
    def _nid(self) -> NOTIFYICONDATAW:
        nid = NOTIFYICONDATAW()
        nid.cbSize = ctypes.sizeof(NOTIFYICONDATAW)
        nid.hWnd = self._hwnd
        nid.uID = 1
        nid.uCallbackMessage = TRAY_CB_MSG
        nid.hIcon = self._hicon
        nid.szTip = self._tooltip
        return nid

    def _add_icon(self) -> None:
        nid = self._nid()
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP
        self._added = bool(shell32.Shell_NotifyIconW(NIM_ADD, ctypes.byref(nid)))
        if not self._added:
            print("[tray] فشل Shell_NotifyIcon(NIM_ADD)", flush=True)

    def _del_icon(self) -> None:
        if self._added:
            nid = self._nid()
            shell32.Shell_NotifyIconW(NIM_DELETE, ctypes.byref(nid))
            self._added = False

    def set_recording(self, on: bool) -> None:
        """تحديث الأيقونة والحلمة حسب حالة الاستماع."""
        if on == self._recording:
            return
        self._recording = on
        if self._hwnd and self._hicon:
            old = self._hicon
            self._hicon = _make_icon(on)
            self._tooltip = ("مُملي — ● يستمع (نقر للإيقاف)" if on
                             else "مُملي — نقر يسار للبدء/الإيقاف · يمين للقائمة")
            nid = self._nid()
            nid.uFlags = NIF_ICON | NIF_TIP
            shell32.Shell_NotifyIconW(NIM_MODIFY, ctypes.byref(nid))
            if old:
                user32.DestroyIcon(old)

    def set_mode(self, mode: str) -> None:
        self._mode = mode

    def notify(self, title: str, msg: str, kind: int = NIIF_INFO) -> None:
        """بالون قصير في الزاوية — التغذية الراجعة بلا نافذة."""
        if not self._hwnd or not self._added:
            return
        nid = self._nid()
        nid.uFlags = NIF_INFO
        nid.szInfoTitle = str(title)[:63]
        nid.szInfo = str(msg)[:255]
        nid.dwInfoFlags = kind
        shell32.Shell_NotifyIconW(NIM_MODIFY, ctypes.byref(nid))

    # ------------------------------------------------------------ الرسائل
    def _wndproc(self, hwnd, msg, wparam, lparam):
        if msg == TRAY_CB_MSG:
            event = lparam & 0xFFFF
            if event == WM_LBUTTONUP:
                now = time.monotonic()
                if now - self._last_click < 0.35:
                    return 0  # نقرة مزدوجة: نتجاهل الثانية (لا يبدأ ثم يتوقف)
                self._last_click = now
                self._safe(self._on_toggle)
            elif event == WM_RBUTTONUP:
                self._show_menu()
            return 0
        if msg == WM_COMMAND:
            self._on_command(wparam & 0xFFFF)
            return 0
        if msg == WM_DESTROY:
            user32.PostQuitMessage(0)
            return 0
        return user32.DefWindowProcW(hwnd, msg, wparam, lparam)

    @staticmethod
    def _safe(fn: Callable[[], None]) -> None:
        """استدعاء آمن من خيط الرسائل — أي خطأ يُسجَّل ولا يُسكت الخيط."""
        try:
            fn()
        except Exception as ex:  # noqa: BLE001
            print(f"[tray] خطأ في الاستجابة: {ex}", flush=True)

    def _on_command(self, cmd: int) -> None:
        if cmd == ID_TOGGLE:
            self._safe(self._on_toggle)
        elif cmd == ID_MODE_DICTATE:
            self._safe(lambda: self._on_mode("dictate"))
        elif cmd == ID_MODE_COMMAND:
            self._safe(lambda: self._on_mode("command"))
        elif cmd == ID_MODE_CODE:
            self._safe(lambda: self._on_mode("code"))
        elif cmd == ID_OPEN:
            self._safe(self._on_open)
        elif cmd == ID_QUIT:
            self._safe(self._on_quit)

    def _show_menu(self) -> None:
        menu = user32.CreatePopupMenu()
        if not menu:
            return
        toggle = "■ إيقاف الإملاء" if self._recording else "▶ بدء الإملاء"
        user32.AppendMenuW(menu, MF_STRING, ID_TOGGLE, toggle)
        user32.AppendMenuW(menu, MF_SEPARATOR, 0, None)
        modes = (("dictate", ID_MODE_DICTATE, "وضع: إملاء"),
                 ("command", ID_MODE_COMMAND, "وضع: أوامر"),
                 ("code", ID_MODE_CODE, "وضع: كود"))
        for key, ident, label in modes:
            flags = MF_STRING | (MF_CHECKED if self._mode == key else 0)
            user32.AppendMenuW(menu, flags, ident, label)
        user32.AppendMenuW(menu, MF_SEPARATOR, 0, None)
        user32.AppendMenuW(menu, MF_STRING, ID_OPEN, "فتح النافذة")
        user32.AppendMenuW(menu, MF_STRING, ID_QUIT, "خروج")
        pt = POINT()
        user32.GetCursorPos(ctypes.byref(pt))
        user32.SetForegroundWindow(self._hwnd)
        cmd = user32.TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_RETURNCMD,
                                    pt.x, pt.y, 0, self._hwnd, None)
        user32.DestroyMenu(menu)
        user32.PostMessageW(self._hwnd, WM_NULL, 0, 0)  # إغلاق القائمة صحيحًا
        if cmd:
            self._on_command(cmd)
