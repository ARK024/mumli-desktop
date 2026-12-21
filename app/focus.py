"""التعرّف على النافئة النشطة واستعادتها (لإعادة التركيز قبل اللصق).

- ويندوز: عبر ctypes → user32 (بدون تبعيات إضافية).
- لينكس/X11: عبر xdotool (للتجربة المحلية).
"""

from __future__ import annotations

import shutil
import subprocess
import sys
from typing import Any


def get_foreground() -> Any:
    """معرّف النافئة النشطة الآن (أو None إن تعذّر)."""
    if sys.platform.startswith("win"):
        try:
            import ctypes

            return ctypes.windll.user32.GetForegroundWindow() or None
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


def restore(handle: Any) -> bool:
    """إعادة تركيز النافئة المحفوظة (تُستدعى قبل اللصق)."""
    if not handle:
        return False
    if sys.platform.startswith("win"):
        try:
            import ctypes

            return bool(ctypes.windll.user32.SetForegroundWindow(handle))
        except Exception:  # noqa: BLE001
            return False
    if shutil.which("xdotool"):
        # windowactivate يحتاج WM؛ windowfocus يضبط تركيز X مباشرة
        for cmd in (["xdotool", "windowactivate", "--sync", str(handle)],
                    ["xdotool", "windowfocus", "--sync", str(handle)]):
            try:
                if subprocess.run(cmd, capture_output=True, timeout=3).returncode == 0:
                    return True
            except Exception:  # noqa: BLE001
                continue
    return False


def activate_by_name(name: str) -> bool:
    """تفعيل نافئة حسب عنوانها (وضع الاختبار فقط)."""
    if not name:
        return False
    if sys.platform.startswith("win"):
        try:
            import ctypes

            hwnd = ctypes.windll.user32.FindWindowW(None, name)
            return bool(hwnd and ctypes.windll.user32.SetForegroundWindow(hwnd))
        except Exception:  # noqa: BLE001
            return False
    if shutil.which("xdotool"):
        try:
            # مطابقة الأسماء برمجيًا: xdotool search لا يطابق النص العربي دائمًا
            ids = subprocess.run(["xdotool", "search", "--name", "."],
                                 capture_output=True, text=True, timeout=5).stdout.split()
            target = None
            for wid in ids:
                if not wid.isdigit():
                    continue
                out = subprocess.run(["xdotool", "getwindowname", wid],
                                     capture_output=True, text=True, timeout=3)
                if out.returncode == 0 and out.stdout.strip() == name:
                    target = wid
                    break
            if target is None:
                return False
            for cmd in (["xdotool", "windowactivate", "--sync", target],
                        ["xdotool", "windowfocus", "--sync", target]):
                if subprocess.run(cmd, capture_output=True, timeout=3).returncode == 0:
                    return True
        except Exception:  # noqa: BLE001
            return False
    return False
