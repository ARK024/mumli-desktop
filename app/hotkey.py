"""اختصار لوحة مفاتيح عام (ويندوز) لبدء وإيقاف الإملاء من أي برنامج.

يستخدم واجهة ويندوز الأصلية (`RegisterHotKey`) بدون أي مكتبات خارجية،
وبلا استهلاك للمعالج أثناء الانتظار (خيط واحد نائم على رسائل النظام).
"""

from __future__ import annotations

import sys
import threading
from typing import Callable

MOD_ALT = 0x0001
MOD_CONTROL = 0x0002
MOD_NOREPEAT = 0x4000
WM_HOTKEY = 0x0312
WM_QUIT = 0x0012
_HOTKEY_ID = 0x4D4D

HOTKEY_PRESETS: dict[str, tuple[str, int, int]] = {
    "ctrl+alt+m": ("Ctrl+Alt+M", MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x4D),
    "ctrl+alt+space": ("Ctrl+Alt+Space", MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x20),
    "f9": ("F9", MOD_NOREPEAT, 0x78),
    "off": ("معطّل", 0, 0),
}


def normalize_hotkey(key: str | None) -> str:
    k = (key or "").strip().lower()
    return k if k in HOTKEY_PRESETS else "ctrl+alt+m"


def hotkey_label(key: str | None) -> str:
    return HOTKEY_PRESETS[normalize_hotkey(key)][0]


class GlobalHotkey:
    """مستمع لاختصار عالمي واحد قابل للتغيير أو الإيقاف أثناء العمل."""

    def __init__(self, on_trigger: Callable[[], None], hotkey: str = "ctrl+alt+m"):
        self._on_trigger = on_trigger
        self._hotkey = normalize_hotkey(hotkey)
        self._thread: threading.Thread | None = None
        self._tid: int = 0
        self._ready = threading.Event()
        self._lock = threading.Lock()
        self.registered = False

    def start(self) -> bool:
        if not sys.platform.startswith("win") or self._hotkey == "off":
            return False
        with self._lock:
            self.stop()
            self._ready.clear()
            self.registered = False
            key = self._hotkey
            self._thread = threading.Thread(
                target=self._run, args=(key,), daemon=True, name="mumli-hotkey"
            )
            self._thread.start()
        self._ready.wait(timeout=1.5)
        return self.registered

    def set_hotkey(self, hotkey: str) -> bool:
        hk = normalize_hotkey(hotkey)
        self._hotkey = hk
        if hk == "off":
            self.stop()
            return True
        return self.start()

    def stop(self) -> None:
        if not sys.platform.startswith("win"):
            return
        tid = self._tid
        th = self._thread
        self._tid = 0
        self._thread = None
        self.registered = False
        if tid:
            try:
                import ctypes

                u = ctypes.windll.user32
                u.PostThreadMessageW(ctypes.c_uint32(tid), WM_QUIT, 0, 0)
            except Exception:  # noqa: BLE001
                pass
        if th is not None and th.is_alive() and th is not threading.current_thread():
            th.join(timeout=1.0)

    def _run(self, key: str) -> None:
        import ctypes
        from ctypes import wintypes

        _, mods, vk = HOTKEY_PRESETS[key]
        u = ctypes.windll.user32
        k = ctypes.windll.kernel32
        k.GetCurrentThreadId.argtypes = []
        k.GetCurrentThreadId.restype = ctypes.c_uint32
        u.RegisterHotKey.argtypes = [wintypes.HWND, ctypes.c_int, wintypes.UINT, wintypes.UINT]
        u.RegisterHotKey.restype = wintypes.BOOL
        u.UnregisterHotKey.argtypes = [wintypes.HWND, ctypes.c_int]
        u.UnregisterHotKey.restype = wintypes.BOOL
        u.GetMessageW.argtypes = [
            ctypes.POINTER(wintypes.MSG), wintypes.HWND, wintypes.UINT, wintypes.UINT
        ]
        u.GetMessageW.restype = ctypes.c_int

        self._tid = int(k.GetCurrentThreadId())
        ok = bool(u.RegisterHotKey(None, _HOTKEY_ID, mods, vk))
        self.registered = ok
        label = HOTKEY_PRESETS[key][0]
        print(
            f"[hotkey] {label}: {'جاهز ✓' if ok else 'تعذّر التسجيل (قد يكون محجوزًا)'}",
            flush=True,
        )
        self._ready.set()
        if not ok:
            return
        try:
            msg = wintypes.MSG()
            while u.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
                if msg.message == WM_HOTKEY and msg.wParam == _HOTKEY_ID:
                    threading.Thread(
                        target=self._safe_trigger, daemon=True, name="mumli-hotkey-cb"
                    ).start()
        finally:
            u.UnregisterHotKey(None, _HOTKEY_ID)
            self.registered = False

    def _safe_trigger(self) -> None:
        try:
            self._on_trigger()
        except Exception as ex:  # noqa: BLE001
            print(f"[hotkey] خطأ أثناء التشغيل: {ex}", flush=True)
