"""إدارة نماذج tinyasr + قياس الإقلاع والذاكرة + إعدادات الخيوط وSIMD."""

from __future__ import annotations

import os
import sys
import threading
import time
from pathlib import Path
from typing import TYPE_CHECKING, Any

from app.config import (
    _SPEED_TO_LOW_CPU,
    LANG_MODELS,
    SAMPLE_RATE,
    resource_dir,
)

if TYPE_CHECKING:
    from app.asr import Engine

_BOOT_T0 = time.perf_counter()


def _rss_mb() -> float:
    """الذاكرة المستعملة الآن (MB) — win32 عبر psapi، ولينكس عبر resource."""
    try:
        if sys.platform.startswith("win"):
            import ctypes
            from ctypes import wintypes

            class PMC(ctypes.Structure):
                _fields_ = [
                    ("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD),
                    ("PeakWorkingSetSize", ctypes.c_size_t),
                    ("WorkingSetSize", ctypes.c_size_t),
                    ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
                    ("QuotaPagedPoolUsage", ctypes.c_size_t),
                    ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
                    ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
                    ("PagefileUsage", ctypes.c_size_t),
                    ("PeakPagefileUsage", ctypes.c_size_t),
                ]

            k32 = ctypes.windll.kernel32
            k32.GetCurrentProcess.restype = ctypes.c_void_p
            psapi = ctypes.windll.psapi
            psapi.GetProcessMemoryInfo.argtypes = [
                ctypes.c_void_p, ctypes.c_void_p, wintypes.DWORD]
            psapi.GetProcessMemoryInfo.restype = wintypes.BOOL
            pmc = PMC()
            pmc.cb = ctypes.sizeof(PMC)
            if psapi.GetProcessMemoryInfo(
                k32.GetCurrentProcess(), ctypes.byref(pmc), pmc.cb
            ):
                return pmc.WorkingSetSize / (1024 * 1024)
            return 0.0
        import resource

        return resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024.0
    except Exception:  # noqa: BLE001 — قياس تجميلي لا يُعطّل البرنامج
        return 0.0


def _boot(msg: str) -> None:
    """علامة إقلاع في السجل — تُستدعى بعد `ensure_stdio()` وحدها."""
    print(
        f"[boot] +{time.perf_counter() - _BOOT_T0:5.2f}s {msg} "
        f"| RSS={_rss_mb():.0f}MB",
        flush=True,
    )


def os_cpu_count() -> int | None:
    return os.cpu_count()


def default_threads() -> int:
    """عدد خيوط المحرّك الافتراضي — يُتجاوز بمتغيّر البيئة `MUMLI_THREADS`."""
    env = os.environ.get("MUMLI_THREADS", "").strip()
    if env:
        try:
            return max(1, min(16, int(env)))
        except ValueError:
            pass
    n = os.cpu_count() or 2
    return n if n <= 3 else max(2, n // 2)


def default_low_cpu(speed: str | None = None) -> int:
    """وضع أداء الجلسة المباشرة — يُتجاوز بـ `MUMLI_LOW_CPU` (0 أو 1 أو 2)."""
    env = os.environ.get("MUMLI_LOW_CPU", "").strip()
    if env:
        try:
            return max(0, min(2, int(env)))
        except ValueError:
            pass
    from app import system_actions

    if speed in _SPEED_TO_LOW_CPU:
        return _SPEED_TO_LOW_CPU[speed]
    if system_actions.is_power_saver():
        return 2
    return 2


def _simd_info() -> str:
    """ميزات SIMD في المعالج — تحدّد مسار التسريع الذي يستخدمه tinyasr."""
    names = (("AVX512F", "avx512"), ("AVX2", "avx2"), ("FMA3", "fma"),
             ("AVX", "avx"), ("SSE42", "sse4.2"))
    feats: dict[str, bool] = {}
    for mod in ("numpy._core._multiarray_umath", "numpy.core._multiarray_umath"):
        try:
            feats = dict(__import__(mod, fromlist=["x"]).__cpu_features__)
            break
        except Exception:  # noqa: BLE001
            continue
    if not feats:
        return "غير معروف (numpy بلا __cpu_features__)"
    flags = " ".join(f"{label}={'نعم' if feats.get(key) else 'لا'}" for key, label in names)
    avx2 = bool(feats.get("AVX2")) and bool(feats.get("FMA3"))
    avx512 = (avx2 and all(feats.get(k) for k in
                           ("AVX512F", "AVX512BW", "AVX512DQ", "AVX512VL")))
    level = ("AVX512" if avx512 else "AVX2" if avx2
             else "AVX" if feats.get("AVX") else "SSE2 (الأبطأ ~3.7x)")
    return f"{flags} ← مسار المحرّك: {level}"


class EngineCache:
    """نموذج واحد نشط أو محمّل مسبقًا لكل لغة مع تسخين اختياري."""

    def __init__(self, models_dir: Path, lib_path: Path | None = None,
                 threads: int = 0, warm: bool = True):
        self.models_dir = models_dir
        self.lib_path = lib_path
        self.threads = threads or default_threads()
        self.warm = warm
        self._engines: dict[str, Engine] = {}
        self._lock = threading.Lock()
        self._closed = False

    @staticmethod
    def _warm(eng: Any, lang: str) -> None:
        """تشغيل مسارات البث الكاملة مرة واحدة قبل أول جملة حيّة."""
        import numpy as np

        from app import system_actions
        from app.asr import resolve_langs
        from app.audio import load_audio

        t0 = time.perf_counter()
        system_actions.set_thread_priority(system_actions.THREAD_BELOW_NORMAL)
        try:
            pcm = load_audio(resource_dir() / "app" / "warmup.wav")
            s = eng.create_session(langs=resolve_langs(lang),
                                   low_cpu=default_low_cpu())
            try:
                for _ in s.push(pcm):
                    pass
                for _ in s.push(np.zeros(SAMPLE_RATE * 4, dtype=np.float32)):
                    pass
                for _ in s.finish():
                    pass
            finally:
                s.close()
            _boot(f"تسخين المحرّك ({time.perf_counter() - t0:.2f}s)")
        except Exception as ex:  # noqa: BLE001 — تسخين تحسّني لا يُفشل التحميل
            _boot(f"تسخين المحرّك مُتجاهل ({ex})")
        finally:
            system_actions.set_thread_priority(0)

    def get(self, lang: str) -> Engine:
        if lang not in LANG_MODELS:
            raise ValueError(f"لغة غير مدعومة: {lang}")
        cached = self._engines.get(lang)
        if cached is not None:
            return cached
        with self._lock:
            if self._closed:
                raise RuntimeError("تم إغلاق المحرّك.")
            eng = self._engines.get(lang)
            if eng is None:
                from app.asr import Engine

                t0 = time.perf_counter()
                models = self.models_dir
                eng = Engine(
                    asr_path=models / LANG_MODELS[lang],
                    vad_path=models / "silero_vad.onnx",
                    para_path=models / "tinypar.tpar",
                    lib_path=self.lib_path,
                    threads=self.threads,
                )
                _boot(f"المحرّك + numpy جاهزان ({time.perf_counter() - t0:.2f}s)")
                if self.warm:
                    self._warm(eng, lang)
                self._engines[lang] = eng
            return eng

    def unload(self) -> None:
        with self._lock:
            self._closed = True
            for eng in self._engines.values():
                eng.close()
            self._engines.clear()
