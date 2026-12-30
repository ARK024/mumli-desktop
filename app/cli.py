"""تشغيل سطر الأوامر، تهيئة السجل، وحارس النسخة الواحدة (Mutex)."""

from __future__ import annotations

import os
import sys
import time
from pathlib import Path
from typing import Any

from app.config import MAIN_TITLE, SAMPLE_RATE, data_dir
from app.engine_cache import EngineCache, _simd_info

_MUTEX_HANDLE: Any = None
_ERROR_ALREADY_EXISTS = 183


def acquire_single_instance(name: str = "Local\\MumliDesktopSingleInstance") -> bool:
    """منع تشغيل نسختين من البرنامج في آن واحد على ويندوز."""
    global _MUTEX_HANDLE
    if not sys.platform.startswith("win"):
        return True
    try:
        import ctypes
        from ctypes import wintypes

        k = ctypes.windll.kernel32
        k.CreateMutexW.argtypes = [ctypes.c_void_p, wintypes.BOOL, wintypes.LPCWSTR]
        k.CreateMutexW.restype = wintypes.HANDLE
        k.GetLastError.restype = wintypes.DWORD
        handle = k.CreateMutexW(None, False, name)
        if not handle:
            return True
        if k.GetLastError() == _ERROR_ALREADY_EXISTS:
            k.CloseHandle.argtypes = [wintypes.HANDLE]
            k.CloseHandle(handle)
            return False
        _MUTEX_HANDLE = handle
        return True
    except Exception:  # noqa: BLE001
        return True


def release_single_instance() -> None:
    global _MUTEX_HANDLE
    if not sys.platform.startswith("win") or not _MUTEX_HANDLE:
        return
    try:
        import ctypes
        from ctypes import wintypes

        k = ctypes.windll.kernel32
        k.CloseHandle.argtypes = [wintypes.HANDLE]
        k.CloseHandle(_MUTEX_HANDLE)
    except Exception:  # noqa: BLE001
        pass
    _MUTEX_HANDLE = None


def focus_existing_instance() -> None:
    """إظهار النافذة المفتوحة مسبقًا إن حاول المستخدم فتح نسخة ثانية."""
    try:
        from app import focus

        hwnd = focus.find_by_title(MAIN_TITLE)
        if hwnd:
            focus.restore(hwnd)
    except Exception:  # noqa: BLE001
        pass


def ensure_stdio() -> None:
    """ضمان أن المخرجات قابلة للكتابة قبل أي `print` وتدوير `mumli.log` > 100KB."""
    frozen = bool(getattr(sys, "frozen", False))
    on_windows = sys.platform.startswith("win")

    if not (frozen and on_windows):
        if getattr(sys, "stdout", None) is not None and getattr(sys, "stderr", None) is not None:
            return

    try:
        d = data_dir()
        log_path = d / "mumli.log"
        try:
            if log_path.exists() and log_path.stat().st_size > 100_000:
                old = d / "mumli.log.old"
                old.unlink(missing_ok=True)
                log_path.rename(old)
        except OSError:
            pass
        log = open(log_path, "a", encoding="utf-8", errors="replace")
        sys.stdout = log
        sys.stderr = log
    except Exception:  # noqa: BLE001
        devnull = open(os.devnull, "w", encoding="utf-8", errors="replace")
        sys.stdout = devnull
        sys.stderr = devnull


def run_cli(
    path: str,
    lang: str,
    models_dir: Path,
    lib_path: Path | None,
    max_seconds: float | None = None,
) -> int:
    """تفريغ ملف من سطر الأوامر. يعيد 0 عند النجاح و1 عند الفشل."""
    try:
        from app.asr import default_beam, resolve_langs
        from app.audio import load_audio

        engines = EngineCache(models_dir, lib_path, warm=False)
        print(f"الملف: {path}\nاللغة: {lang}", flush=True)
        print(
            f"النظام: {os.cpu_count()} منطقي | خيوط المحرّك: {engines.threads} | "
            f"beam={default_beam()} | langs={resolve_langs(lang) or 'auto'} | "
            f"SIMD: {_simd_info()}",
            flush=True,
        )
        t0 = time.time()
        pcm = load_audio(path)
        if max_seconds and pcm.size > int(SAMPLE_RATE * max_seconds):
            pcm = pcm[: int(SAMPLE_RATE * max_seconds)]
        dur = pcm.size / SAMPLE_RATE
        print(f"صوت: {dur:.1f} ثانية | فك الترميز {time.time() - t0:.1f}s", flush=True)
        engine = engines.get(lang)
        t0 = time.time()

        def _pct(p: float) -> None:
            print(f"\r{int(p * 100):3d}%", end="", flush=True)

        text = engine.transcribe(pcm, langs=resolve_langs(lang), progress=_pct)
        took = time.time() - t0
        print(
            f"\n({took:.2f}s) | معامل السرعة {took / max(0.001, dur):.2f}x "
            f"(1.00x = الزمن الحقيقي)\n\n{text}",
            flush=True,
        )
        engines.unload()
        if not text.strip():
            print("تحذير: لم يُرجع المحرّك أي نص", file=sys.stderr, flush=True)
            return 1
        return 0
    except Exception:  # noqa: BLE001
        import traceback

        traceback.print_exc()
        return 1
