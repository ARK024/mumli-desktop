"""تفاعلات نظام ويندوز المعزولة عن `main.py` (طاقة · أولويات · صوت · حافظة).

كل الدوال آمنة على لينكس/ماك (تعيد `False`/`None` بهدوء دون استثناءات)،
فتبقى بقية وحدات التطبيق قابلة للاختبار في أي بيئة.
"""

from __future__ import annotations

import os
import sys
import threading
import time
from typing import Any

ABOVE_NORMAL_CLASS = 0x00008000
THREAD_ABOVE_NORMAL = 1    # THREAD_PRIORITY_ABOVE_NORMAL
THREAD_BELOW_NORMAL = -1   # THREAD_PRIORITY_BELOW_NORMAL


def is_power_saver() -> bool:
    """هل وضع توفير الطاقة في ويندوز مفعّل الآن؟"""
    if not sys.platform.startswith("win"):
        return False
    try:
        import ctypes
        from ctypes import wintypes

        class _SPS(ctypes.Structure):
            _fields_ = [
                ("ACLineStatus", ctypes.c_ubyte),
                ("BatteryFlag", ctypes.c_ubyte),
                ("BatteryLifePercent", ctypes.c_ubyte),
                ("SystemStatusFlag", ctypes.c_ubyte),
                ("BatteryLifeTime", wintypes.DWORD),
                ("BatteryFullLifeTime", wintypes.DWORD),
            ]

        st = _SPS()
        if ctypes.windll.kernel32.GetSystemPowerStatus(ctypes.byref(st)):
            return bool(st.SystemStatusFlag)
    except Exception:  # noqa: BLE001
        pass
    return False


def set_power_throttling(disable: bool) -> bool:
    """طلب من ويندوز عدم تبطيء العملية (EcoQoS) أثناء الإملاء فقط."""
    if not sys.platform.startswith("win"):
        return False
    try:
        import ctypes
        from ctypes import wintypes

        class _PT(ctypes.Structure):
            _fields_ = [
                ("Version", wintypes.ULONG),
                ("ControlMask", wintypes.ULONG),
                ("StateMask", wintypes.ULONG),
            ]

        k = ctypes.windll.kernel32
        k.GetCurrentProcess.restype = ctypes.c_void_p
        k.SetProcessInformation.argtypes = [
            ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD
        ]
        k.SetProcessInformation.restype = wintypes.BOOL
        pt = _PT(Version=1, ControlMask=1, StateMask=0 if disable else 1)
        return bool(k.SetProcessInformation(
            k.GetCurrentProcess(), 4, ctypes.byref(pt), ctypes.sizeof(pt)
        ))
    except Exception:  # noqa: BLE001
        return False


def set_thread_priority(prio: int) -> bool:
    """أولوية الخيط الجاري (1=أعلى من العادي، -1=أدنى) — no-op على غير ويندوز."""
    if not sys.platform.startswith("win"):
        return False
    try:
        import ctypes

        k = ctypes.windll.kernel32
        k.GetCurrentThread.argtypes = []
        k.GetCurrentThread.restype = ctypes.c_void_p
        k.SetThreadPriority.argtypes = [ctypes.c_void_p, ctypes.c_int]
        k.SetThreadPriority.restype = ctypes.c_bool
        return bool(k.SetThreadPriority(k.GetCurrentThread(), prio))
    except Exception:  # noqa: BLE001
        return False


def get_process_priority() -> int | None:
    """أولوية العملية الحالية (للإرجاع عند الإيقاف) أو None."""
    if not sys.platform.startswith("win"):
        return None
    try:
        import ctypes

        k = ctypes.windll.kernel32
        k.GetCurrentProcess.restype = ctypes.c_void_p
        k.GetPriorityClass.argtypes = [ctypes.c_void_p]
        k.GetPriorityClass.restype = ctypes.c_uint32
        got = int(k.GetPriorityClass(k.GetCurrentProcess()))
        return got or None
    except Exception:  # noqa: BLE001
        return None


def set_process_priority(cls: int | None) -> bool:
    """ضبط أولوية العملية — تُرفع أثناء الإملاء وتُستعاد عند الإيقاف."""
    if cls is None or not sys.platform.startswith("win"):
        return False
    try:
        import ctypes

        k = ctypes.windll.kernel32
        k.GetCurrentProcess.restype = ctypes.c_void_p
        k.SetPriorityClass.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
        k.SetPriorityClass.restype = ctypes.c_bool
        return bool(k.SetPriorityClass(k.GetCurrentProcess(), int(cls)))
    except Exception:  # noqa: BLE001
        return False


def play_chime(start: bool) -> None:
    """نغمة قصيرة خفيفة عند بدء/إيقاف الإملاء (ويندوز فقط، بلا تعطيل الخيط)."""
    if not sys.platform.startswith("win"):
        return

    def _beep() -> None:
        try:
            import winsound

            freq, dur = (880, 65) if start else (520, 75)
            winsound.Beep(freq, dur)
        except Exception:  # noqa: BLE001
            pass

    threading.Thread(target=_beep, daemon=True, name="mumli-chime").start()


_TTS_LOCK = threading.Lock()
_TTS_PROC: Any = None


def stop_speaking() -> bool:
    """إيقاف القراءة الصوتية الجارية إن وُجدت."""
    global _TTS_PROC
    with _TTS_LOCK:
        proc, _TTS_PROC = _TTS_PROC, None
    if proc is None:
        return False
    try:
        proc.terminate()
        return True
    except Exception:  # noqa: BLE001
        return False


def speak_text(text: str) -> bool:
    """قراءة النص بصوت ويندوز الداخلي (دون إنترنت ودون مكتبات خارجية).

    يحاول أصوات WinRT الحديثة أولًا (تدعم الحزم العربية المثبّتة في ويندوز
    10/11) ويعود تلقائيًا إلى `System.Speech` عند عدم توفرها.
    """
    clean = (text or "").strip()
    if not clean or not sys.platform.startswith("win"):
        return False
    stop_speaking()

    def _run() -> None:
        import subprocess

        global _TTS_PROC
        try:
            env = dict(os.environ)
            env["MUMLI_TTS_TEXT"] = clean[:1500]
            ps = (
                "Add-Type -AssemblyName System.Speech;"
                "$s = New-Object System.Speech.Synthesis.SpeechSynthesizer;"
                "$s.Speak($env:MUMLI_TTS_TEXT)"
            )
            proc = subprocess.Popen(
                ["powershell", "-NoProfile", "-WindowStyle", "Hidden", "-Command", ps],
                env=env,
                creationflags=0x08000000,  # CREATE_NO_WINDOW
            )
            with _TTS_LOCK:
                _TTS_PROC = proc
            try:
                proc.wait(timeout=30)
            except subprocess.TimeoutExpired:
                proc.terminate()
            finally:
                with _TTS_LOCK:
                    if _TTS_PROC is proc:
                        _TTS_PROC = None
        except Exception as ex:  # noqa: BLE001
            print(f"[tts] تعذّرت القراءة: {ex}", flush=True)

    threading.Thread(target=_run, daemon=True, name="mumli-tts").start()
    return True


_AR_WEEKDAYS = (
    "الإثنين",
    "الثلاثاء",
    "الأربعاء",
    "الخميس",
    "الجمعة",
    "السبت",
    "الأحد",
)


def expand_placeholders(text: str, clipboard_text: str | None = None) -> str:
    """تعويض المتغيرات الحيّة داخل الاختصارات والأوامر الخاصة."""
    if not text or "{" not in text:
        return text
    out = text
    if "{date}" in out:
        out = out.replace("{date}", time.strftime("%Y-%m-%d"))
    if "{time}" in out:
        out = out.replace("{time}", time.strftime("%H:%M"))
    if "{datetime}" in out:
        out = out.replace("{datetime}", time.strftime("%Y-%m-%d %H:%M"))
    if "{year}" in out:
        out = out.replace("{year}", time.strftime("%Y"))
    if "{month}" in out:
        out = out.replace("{month}", time.strftime("%m"))
    if "{day}" in out:
        out = out.replace("{day}", time.strftime("%d"))
    if "{weekday}" in out:
        out = out.replace("{weekday}", _AR_WEEKDAYS[time.localtime().tm_wday])
    if "{clipboard}" in out:
        clip = clipboard_text
        if clip is None:
            try:
                import pyperclip

                clip = pyperclip.paste()
            except Exception:  # noqa: BLE001
                clip = ""
        out = out.replace("{clipboard}", clip or "")
    return out


def _clipboard_seq() -> int | None:
    """رقم تسلسل الحافظة على ويندوز لاكتشاف اكتمال النسخ فورًا بلا نوم ثابت."""
    if not sys.platform.startswith("win"):
        return None
    try:
        import ctypes

        u = ctypes.windll.user32
        u.GetClipboardSequenceNumber.argtypes = []
        u.GetClipboardSequenceNumber.restype = ctypes.c_uint32
        return int(u.GetClipboardSequenceNumber())
    except Exception:  # noqa: BLE001
        return None


def transform_selection(fn: Any) -> bool:
    """نسخ النص المحدّد ← تعديله ← لصقه مكانه (بلا فقد حافظة المستخدم)."""
    from app import sendinput

    try:
        import pyperclip

        old: str | None = None
        try:
            old = pyperclip.paste()
        except Exception:  # noqa: BLE001
            pass
        sentinel = "\u2063__MUMLI_CLIP_EMPTY__\u2063"
        seq_before = _clipboard_seq()
        pyperclip.copy(sentinel)
        seq_armed = _clipboard_seq()
        sendinput.send_chord(["ctrl", "c"])

        # انتظار ديناميكي حتى يكتمل Ctrl+C في التطبيق البطيء (حتى 400ms)
        sel = ""
        deadline = time.monotonic() + 0.4
        while time.monotonic() < deadline:
            cur_seq = _clipboard_seq()
            if seq_armed is not None and cur_seq is not None and cur_seq != seq_armed:
                break
            time.sleep(0.025)
            if seq_before is None:
                # غير ويندوز أو تعذّر قراءة الرقم التسلسلي
                if time.monotonic() + 0.28 >= deadline:
                    break
        sel = pyperclip.paste()
        if not sel or sel == sentinel:
            if old is not None:
                try:
                    pyperclip.copy(old)
                except Exception:  # noqa: BLE001
                    pass
            return False
        new = fn(sel)
        if new == sel:
            if old is not None:
                try:
                    pyperclip.copy(old)
                except Exception:  # noqa: BLE001
                    pass
            return True
        pyperclip.copy(new)
        sendinput.send_chord(["ctrl", "v"])
        time.sleep(0.12)
        if old is not None:
            try:
                pyperclip.copy(old)
            except Exception:  # noqa: BLE001
                pass
        return True
    except Exception as ex:  # noqa: BLE001
        print(f"[fmt] تعذّر تحويل النص المحدّد: {ex}", flush=True)
        return False
