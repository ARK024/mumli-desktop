#!/usr/bin/env python3
"""مُملي للكمبيوتر — تفريغ صوتي وإملاء عربي/إنجليزي دون إنترنت.

التشغيل:
    python main.py                    # تشغيل الواجهة
    python main.py --transcribe FILE  # تفريغ بدون واجهة (سطر أوامر)
"""

from __future__ import annotations

import argparse
import json
import os
import queue
import sys
import threading
import time
from pathlib import Path
from typing import TYPE_CHECKING, Any

ROOT = Path(__file__).resolve().parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

# «الصاروخ»: الاستيرادات الثقيلة مؤجّلة إلى أول استخدام فعلي — numpy وapp.asr
# (ctypes) وapp.audio (PyAV/ffmpeg) تُستورد داخل الدوال لا في رأس الملف، فيكون
# الإقلاع = Python خفيف + أيقونة الـ tray فقط. TYPE_CHECKING يُبقي الأنواع
# (`np.ndarray`, `Engine`) مقروءة للفاحص دون استيرادها وقت التشغيل.
if TYPE_CHECKING:
    import numpy as np
    from app.asr import Engine

SAMPLE_RATE = 16000
# لا اختصار عالمي — التحكم عبر أيقونة الـ tray وحدها (نقر يسار = بدء/إيقاف).
MAIN_TITLE = "مُملي للكمبيوتر — تفريغ صوتي دون إنترنت"
# لتمييز نوافئنا: أي نافئة بهذه الأسماء لا تصلح هدفًا للكتابة
OWN_TITLES = ("مُملي", "إملاء")

LANG_MODELS = {  # اللغة → ملف النموذج
    "ar": "ar.tzf",
    "en": "en-ru-uk.tzf",
}
LANG_LABELS = {"ar": "العربية", "en": "English"}
AR_DIALECTS = {  # لهجات مدمجة داخل نموذج ar.tzf نفسه — بلا تحميل إضافي
    "ar": "فصحى (قياسية)",
    "ar-EG": "مصري (يفهم الفصحى أيضًا — الأسرع)",
    "ar,ar-EG": "فصحى + مصري (تلقائي)",
    "ar-Levantine": "شامي",
    "ar-Gulf": "خليجي",
    "ar-IQ": "عراقي",
}


def base_dir() -> Path:
    """مجلد البرنامج: بجانب الملف التنفيذي في النسخة المحمولة، أو جذر المشروع."""
    if getattr(sys, "frozen", False):
        return Path(sys.executable).resolve().parent
    return ROOT


def _load_settings() -> dict[str, Any]:
    """إعدادات محفوظة (اللغة ووضع الزر…) — تبقى بعد إعادة التشغيل."""
    try:
        data = json.loads((base_dir() / "settings.json").read_text(encoding="utf-8"))
        return data if isinstance(data, dict) else {}
    except Exception:  # noqa: BLE001 — أول تشغيل أو ملف تالف: الافتراضيات
        return {}


def _save_settings(patch: dict[str, Any]) -> None:
    try:
        path = base_dir() / "settings.json"
        data = _load_settings()
        data.update(patch)
        path.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
    except Exception:  # noqa: BLE001 — مجلد غير قابل للكتابة: نتجاهل بهدوء
        pass


def resource_dir() -> Path:
    """مجلد الموارد داخل التغليف (واجهة HTML) — `_internal` في PyInstaller onedir."""
    meipass = getattr(sys, "_MEIPASS", None)
    return Path(meipass) if meipass else ROOT


# --------------------------------------------------------------------------- #
#  قياس الإقلاع: علامة زمنية + حجم الذاكرة عند كل معلم — نُصدّر «الصاروخ»
#  مقيَّدًا بالأرقام لا بالوعود:  [boot] +1.23s النص | RSS=180MB
# --------------------------------------------------------------------------- #
_BOOT_T0 = time.perf_counter()


def _rss_mb() -> float:
    """الذاكرة المستعملة الآن (MB) — win32 عبر psapi، وليندوز عبر resource."""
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


class EngineCache:
    """نموذج واحد نشط في كل مرة (سلوك مُملي) — يُحمَّل عند الطلب ويُفرَّغ عند التبديل."""

    def __init__(self, models_dir: Path, lib_path: Path | None = None,
                 threads: int = 0, warm: bool = True):
        self.models_dir = models_dir
        self.lib_path = lib_path
        self.threads = threads or default_threads()
        self.warm = warm
        self._engines: dict[str, Engine] = {}
        self._lock = threading.Lock()

    @staticmethod
    def _warm(eng: Any, lang: str) -> None:
        """تشغيل مسارات البث الكاملة مرة واحدة قبل أول جملة حيّة.

        أول ترميز كامل على جهاز بطيء يلامس صفحات النموذج كلها ويُهيّئ
        المسرّعات — قِيس **2.3–3.9 ث تأخّر لأول كلمة** (وقد تُسطَّح عيّنات).
        نُشغّل نفس المسارات هنا في جلسة تُرمى: كلام (`app/warmup.wav`) +
        سكتة (نهاية الجملة ورأس انتهازها) + إنهاء (التمرير النهائي واستبدال
        الفقرات). المُحمَّل في الخلفية يجعل ذلك خارج وقت الانتظار كله.
        """
        import numpy as np

        from app.asr import resolve_langs
        from app.audio import load_audio

        t0 = time.perf_counter()
        from app import system_actions

        # خيط تحسيني: أدنى أولوية حتى لا يسابق صوت الإملاء الحيّ على النواة
        system_actions.set_thread_priority(system_actions.THREAD_BELOW_NORMAL)
        try:
            pcm = load_audio(resource_dir() / "app" / "warmup.wav")
            s = eng.create_session(langs=resolve_langs(lang),
                                   low_cpu=default_low_cpu())
            try:
                for _ in s.push(pcm):
                    pass
                # سكتة ≥3.5 ث: عتبة الصمت (75 إطار = 3 ث + تعليق الـVAD)
                # تُطلق نهاية الجملة والالتزام ورأس انتهاز الجملة.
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
        # مسار سريع بلا قفل: المحرّك يُسجَّل في القاموس **بعد** تسخينه، فمن
        # وُجد فمحفوظ ومسخّن. بدون هذا كان بدء الإملاء ينتظر خلف تسخين لغة
        # أخرى يجري في الخلفية (القفل يُمسك أثناء التسخين كله).
        cached = self._engines.get(lang)
        if cached is not None:
            return cached
        with self._lock:
            eng = self._engines.get(lang)
            if eng is None:
                from app.asr import Engine  # مؤجّل: يستورد numpy معه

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
            for eng in self._engines.values():
                eng.close()
            self._engines.clear()


def os_cpu_count() -> int | None:
    import os

    return os.cpu_count()


def default_threads() -> int:
    """عدد خيوط المحرّك الافتراضي — يُتجاوز بمتغيّر البيئة `MUMLI_THREADS`.

    كان `cpu ÷ 2` (لترك نصف الأنوية للواجهة والنظام)، لكن على جهاز بمعالجين
    منطقيين يعطي ذلك **خيطًا واحدًا** فقط فيُهدر نصف الجهاز قِيس على أجهزة
    2 أنوية: `2 ÷ 2 = 1`. القاعدة الآن:

    - ≤ 3 أنوية منطقية: نستخدمها كلها (الجهاز الصغير لا يحتمل الهدر).
    - ≥ 4: نترك نصفها — فالأداء يتراجع بعد ذلك الحد فعلًا
      (قِيس: على صندوق 4 أنوية كان 4 خيوط أبطأ قليلًا من 2).

    `MUMLI_THREADS` للقياس اليدوي دون إعادة بناء، مثلًا:
    `MUMLI_THREADS=2 Mumli.exe --transcribe file.mp3`
    """
    env = os.environ.get("MUMLI_THREADS", "").strip()
    if env:
        try:
            return max(1, min(16, int(env)))
        except ValueError:
            pass
    n = os.cpu_count() or 2
    return n if n <= 3 else max(2, n // 2)


_SPEED_TO_LOW_CPU = {
    "fast": 2,      # سرعة قصوى: تمريرة واحدة عند الوقفة، أخف على البطارية والتأخير
    "balanced": 1,  # متوازن: نص مؤقت أثناء الكلام + دقة كاملة
    "accurate": 0,  # أعلى دقة: متابعة لحظية كاملة للأجهزة القوية
}


def default_low_cpu(speed: str | None = None) -> int:
    """وضع أداء الجلسة المباشرة — يُتجاوز بـ `MUMLI_LOW_CPU` (0 أو 1 أو 2).

    - 2 = سرعة قصوى (الافتراضي): بدون المسار المكرر أثناء الكلام، تمريرة واحدة
      عند الوقفة (0.32ث) أو كل 12ث، أخف استهلاك للبطارية وأقل تأخير.
    - 1 = متوازن: مسار مباشر مع إعادات متباعدة لتقليل الحمل.
    - 0 = أعلى دقة لحظية: للأجهزة القوية.
    """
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


# --------------------------------------------------------------------------- #
#  الإملاء المباشر: مايك → طابور → محرك → حالة للواجهة
# --------------------------------------------------------------------------- #
class LiveDictation:
    """بث مباشر من المايك بخيط التقاط منفصل (سلوكي مُملي: 100ms chunks)."""

    CHUNK_MS = 100

    def __init__(self, engines: EngineCache):
        self.engines = engines
        # RLock لا Lock: `stop()` و`start()` يستدعيان `state()` وهما يحملان
        # القفل نفسه — Lock عادي يُعلّق الخيط للأبد (رُصد فعلاً في الاختبار).
        self._lock = threading.RLock()
        # قفل منفصل لتبديل اللغة: التحميل البطيء يحدث خارج `self._lock`
        # (حتى لا يسكت خيط المعالجة) مع منع تبديلين متزامنين.
        self._switch_lock = threading.Lock()
        self._session = None
        self._queue: queue.Queue[Any] = queue.Queue(maxsize=300)  # 30 ث صوت: يتسع لذروة تحميل بلا هدر عيّنات
        self._worker: threading.Thread | None = None
        self._stream = None
        self._lang = "ar"
        self.committed: list[dict[str, Any]] = []
        self.partial: list[dict[str, Any]] = []
        self._new: list[str] = []  # نص مُلتزم حديثًا ولم يُكتب بعد (يُصرَف فورًا)
        self.active = False
        self.error: str | None = None
        self.started_at = 0.0
        # --- تشخيص الدقة (قياس بدل تخمين) ---
        self.dropped = 0       # عيّنات أُهملت لأن الطابور امتلئ (صوت مفقود = كلمات ناقصة)
        self.lag = 0.0         # ثوانٍ بين التقاط الصوت ومعالجته الآن
        self.max_lag = 0.0     # أسوأ تأخر في الجلسة
        self.max_queued = 0    # أقصى طابور بلغه — إن كبر فقد تراكم الصوت قبل الهدر
        # نص مُلتزم جديد بقفله الخاص: خيط الكتابة لا ينتظر جلسة فك الترميز
        # (كان `drain_new_text` يأخذ قفل العامل نفسه الذي يحمله `push`
        # الثقيل ثوانيَ على جهاز بطيء — النص يتأخّر عن الصوت دون داعٍ).
        self._new_lock = threading.Lock()
        self.text_ready = threading.Event()  # إيقاظ فوري لخيط الكتابة بلا انتظار 100ms
        self._prio_prev: int | None = None  # أولوية العملية قبل رفعها للإملاء
        self._speed: str = "fast"
        self._hotwords: str = ""
        self._dialect: str = "ar"
        self._mic: str = ""

    def set_dialect(self, dialect: str) -> None:
        if dialect in AR_DIALECTS:
            self._dialect = dialect

    def set_speed(self, speed: str) -> None:
        if speed in _SPEED_TO_LOW_CPU:
            self._speed = speed

    def set_hotwords(self, text: str) -> None:
        self._hotwords = (text or "").strip()

    def set_mic(self, name: str) -> None:
        self._mic = (name or "").strip()

    def _resolve_mic(self, sd: Any) -> int | None:
        if not self._mic:
            return None
        try:
            for idx, dev in enumerate(sd.query_devices()):
                if dev.get("max_input_channels", 0) > 0 and dev.get("name") == self._mic:
                    return idx
        except Exception:  # noqa: BLE001
            pass
        return None

    def _effective_low_cpu(self) -> int:
        from app import system_actions

        # إذا كان توفير الطاقة مفعّلًا في ويندوز، نتحوّل تلقائيًا للسرعة القصوى
        if system_actions.is_power_saver():
            return 2
        val = default_low_cpu(self._speed)
        # حماية للأجهزة الضعيفة (≤ 2 نواة): وضع `low_cpu=0` سبّب تأخيرًا 5–10 ث
        # في سجل ويندوز الحقيقي؛ نرفعه لـ 1 تلقائيًا مع بقاء الدقة العالية بنهاية الجملة.
        if val == 0 and (os.cpu_count() or 1) <= 2:
            return 1
        return val

    # ------------------------------ التحكم ----------------------------- #
    def _prepare(self, lang: str) -> None:
        """تجهيز جلسة + طابور + خيط العامل (تُفترض قفل `self._lock`)."""
        self._lang = lang
        self.committed, self.partial, self.error = [], [], None
        with self._new_lock:
            self._new = []
        self.dropped, self.lag, self.max_lag = 0, 0.0, 0.0
        self.max_queued = 0
        engine = self.engines.get(lang)
        from app.asr import resolve_langs

        self._session = engine.create_session(
            langs=resolve_langs(self._lang, self._dialect),
            low_cpu=self._effective_low_cpu(),
            hotwords=self._hotwords or None,
            prefer_quality=True,
        )
        if self._hotwords:
            self._session.set_context(self._hotwords)
        self._queue = queue.Queue(maxsize=300)  # 30 ث صوت: يتسع لذروة تحميل بلا هدر عيّنات
        self.active = True
        self.started_at = time.time()

    def start(self, lang: str = "ar") -> dict[str, Any]:
        import sounddevice as sd

        with self._lock:
            if self.active:
                return self.state()
            self._prepare(lang)
            block = SAMPLE_RATE * self.CHUNK_MS // 1000

            def _on_audio(indata, _frames, _time_info, status) -> None:
                if status:
                    pass  # قفزات صغيرة متسامحة
                try:
                    self._queue.put_nowait((time.time(), indata[:, 0].copy()))
                    q = self._queue.qsize()
                    if q > self.max_queued:
                        self.max_queued = q
                except queue.Full:
                    # صوت مفقود = كلمات ناقصة — نُعِد العدّ بدل الصمت
                    self.dropped += 1

            self._worker = threading.Thread(target=self._run, daemon=True)
            self._worker.start()
            dev_idx = self._resolve_mic(sd)
            stream_kw: dict[str, Any] = {
                "samplerate": SAMPLE_RATE, "channels": 1, "dtype": "float32",
                "blocksize": block, "callback": _on_audio,
            }
            if dev_idx is not None:
                stream_kw["device"] = dev_idx
            try:
                self._stream = sd.InputStream(**stream_kw)
            except Exception:  # noqa: BLE001 — المايك المختار فُصل: ارجع للافتراضي
                stream_kw.pop("device", None)
                self._stream = sd.InputStream(**stream_kw)
            self._stream.start()
        from app import system_actions

        # أثناء الإملاء: عملية Mumli أعلى أولوية من WebView2 والتسخين —
        # كل خيوطها (بما فيها خيوط محرّك Rust) تفوز في نزاع الأنوية.
        self._prio_prev = system_actions.get_process_priority()
        system_actions.set_process_priority(system_actions.ABOVE_NORMAL_CLASS)
        system_actions.set_power_throttling(True)
        return self.state()

    def start_simulated(self, lang: str, pcm: np.ndarray) -> dict[str, Any]:
        """وضع اختبار: بثّ محاكى من ملف صوتي بنفس إيقاع المايك (بدون جهاز صوت)."""
        from app import system_actions

        with self._lock:
            if self.active:
                return self.state()
            self._prepare(lang)
            self._worker = threading.Thread(target=self._run, daemon=True)
            self._worker.start()
        threading.Thread(target=self._feed_sim, args=(pcm,), daemon=True).start()
        self._prio_prev = system_actions.get_process_priority()
        system_actions.set_process_priority(system_actions.ABOVE_NORMAL_CLASS)
        system_actions.set_power_throttling(True)
        return self.state()

    def _feed_sim(self, pcm: np.ndarray) -> None:
        step = SAMPLE_RATE * self.CHUNK_MS // 1000
        for i in range(0, pcm.size, step):
            if not self.active:
                break
            try:
                self._queue.put_nowait((time.time(), pcm[i:i + step]))
            except queue.Full:
                self.dropped += 1
            time.sleep(self.CHUNK_MS / 1000)  # إيقاع حقيقي كأن المايك يعمل
        try:
            self._queue.put_nowait(None)  # type: ignore[arg-type]
        except queue.Full:
            pass

    def switch_lang(self, lang: str, force: bool = False) -> bool:
        """تبديل لغة/لهجة الجلسة أثناء الكلام — النموذج يُحمَّل خارج قفل العامل.

        كان التحميل داخل القفل فيسكت خيط المعالجة عن الصوت طوال تحميل
        النموذج (1.6–6.8 ث على جهاز بطيء) → يتراكم الطابور → قِيس تأخّر
        5.6–15.4 ث وعيّنات مهجورة. الآن: التحميل والتجهيز خارج القفل
        (العامل يواصل دفع الصوت إلى الجلسة القديمة)، ثم استبدال فوري.
        """
        with self._switch_lock:  # يمنع تبديلين متزامنين (زر واجهة + أمر صوتي)
            if not self.active or (not force and lang == self._lang):
                return False
            try:
                # بطيء (تحميل النموذج + تسخينه) — خارج قفل العامل عمدًا:
                from app.asr import resolve_langs

                engine = self.engines.get(lang)
                new = engine.create_session(
                    langs=resolve_langs(lang, self._dialect),
                    low_cpu=self._effective_low_cpu(),
                    hotwords=self._hotwords or None,
                    prefer_quality=True,
                )
                if self._hotwords:
                    new.set_context(self._hotwords)
            except Exception as ex:  # noqa: BLE001
                print(f"[vk] تعذّر تبديل لغة الجلسة: {ex}", flush=True)
                return False
            with self._lock:
                # إعادة الفحص: لعلّ الإملاء أُوقف أو اللغة تبدّلت أثناء التحميل
                if not self.active or (not force and lang == self._lang):
                    old, stale = None, new
                else:
                    old, self._session = self._session, new
                    self._lang = lang
                    self.partial = []
                    stale = None
            # خارج القفل: العامل يقرأ `_session` تحت القفل فقط، فلا يملك
            # أحد الجلستين الآن. نُصرّف الجلسة القديمة أولًا — كان إغلاقها
            # بلا إنهاء يُفقد النص المُلتزم حديثًا عند التبديل (الجملة غير
            # المكتملة) — ثم نُغلقها.
            old_events: list[dict[str, Any]] = []
            if old is not None:
                try:
                    old_events = old.finish()
                except Exception:  # noqa: BLE001
                    old_events = []
            for done in (old, stale):
                if done is not None:
                    try:
                        done.close()
                    except Exception:  # noqa: BLE001
                        pass
            # تطبيق الالتزام فقط — لا نُعيد عرضًا جزئيًا بلغة الجلسة القديمة
            if old_events:
                with self._lock:
                    for ev in old_events:
                        if ev.get("type") in ("commit", "replace"):
                            self._apply(ev)
            if stale is not None:
                return False
            print(
                f"[vk] لغة الجلسة ← {lang} (تبديل الوضع أثناء الكلام)",
                flush=True,
            )
            return True

    def stop(self) -> dict[str, Any]:
        with self._lock:
            if not self.active:
                return self.state()
            self.active = False
            stream, self._stream = self._stream, None
        if stream is not None:
            try:
                stream.stop()
                stream.close()
            except Exception:
                pass
        self._queue.put(None)  # إشارة نهاية
        self.text_ready.set()
        worker, self._worker = self._worker, None
        if worker:
            worker.join(timeout=10)
        with self._lock:
            if self._session is not None:
                try:
                    for ev in self._session.finish():
                        self._apply(ev)
                except Exception as ex:  # noqa: BLE001
                    self.error = str(ex)
                self._session.close()
                self._session = None
        from app import system_actions
        from app.asr import words_to_text

        if self._prio_prev is not None:
            system_actions.set_process_priority(self._prio_prev)  # نُرجع الأولوية كم كانت
            self._prio_prev = None
        system_actions.set_power_throttling(False)  # إعادة توفير الطاقة بعد انتهاء الإملاء
        print(
            f"[diag] تشخيص: تأخر أقصى={max(self.max_lag, self.lag):.2f}s | "
            f"عيّنات مهجورة={self.dropped} (كل عيّنة 0.1s صوت) | "
            f"أقصى طابور={self.max_queued} | "
            f"محرَّر={len(words_to_text(self.committed))} حرف",
            flush=True,
        )
        return self.state()

    # ------------------------------ التشغيل ---------------------------- #
    def _run(self) -> None:
        from app import system_actions

        system_actions.set_thread_priority(system_actions.THREAD_ABOVE_NORMAL)
        while True:
            item = self._queue.get()
            if item is None:
                return
            captured, chunk = item
            # تأخر الصوت: كم ثانية بين لقطته ومعالجته (كلما كبر كان المحرّك أبطأ)
            lag = max(0.0, time.time() - captured)
            self.lag = lag
            if lag > self.max_lag:
                self.max_lag = lag
            with self._lock:
                session = self._session
                if session is None:
                    return
                try:
                    for ev in session.push(chunk):
                        self._apply(ev)
                except Exception as ex:  # noqa: BLE001
                    self.error = str(ex)
                    return

    def _apply(self, ev: dict[str, Any]) -> None:
        from app.asr import words_to_text

        t = ev.get("type")
        if t == "commit":
            words = ev.get("words", [])
            self.committed.extend(words)
            # نص جديد يُكتب مباشرة في التطبيق — يُصرَف فورًا لا عند الإيقاف
            chunk = words_to_text(words)
            if chunk:
                with self._new_lock:
                    self._new.append(chunk)
                self.text_ready.set()
            self.partial = []
        elif t == "replace":
            # إعادة صياغة (tinypar) لما كُتب أصلًا — لا نُعيد إرساله وإلا تكرّر.
            # حارس: لا نسمح للاستبدال بمحو نص مُلتزم أطول بكثير.
            new_words = list(ev.get("words", []))
            old_len = len(words_to_text(self.committed))
            new_len = len(words_to_text(new_words))
            if old_len <= 20 or new_len >= old_len * 0.5:
                self.committed = new_words
            else:
                print(
                    f"[diag] تجاهل استبدال قصير ({new_len} < {old_len} حرف)",
                    flush=True,
                )
            self.partial = []
        elif t == "partial":
            self.partial = list(ev.get("open", [])) + list(ev.get("tail", []))

    def drain_new_chunks(self) -> list[str]:
        """يُرجع كل مقطع مُلتزم منفصلًا حتى يحافظ `SmartSpacer` على المسافات."""
        with self._new_lock:
            if not self._new:
                return []
            chunks = list(self._new)
            self._new = []
            return chunks

    def drain_new_text(self) -> str:
        """يأخذ النص المُلتزم الذي لم يُكتب بعد ويُفرغ الطابور.

        بقفله الخاص لا ينتظر خيط الكتابة حتى ينتهي `push` من فك ترميز دفعة
        (كان القفل المشترك يُبطئ الكتابة كلما كان المحرّك مشغولًا).
        """
        chunks = self.drain_new_chunks()
        return " ".join(c.strip() for c in chunks if c.strip()) if chunks else ""

    # ------------------------------ الحالة ----------------------------- #
    def state(self) -> dict[str, Any]:
        from app.asr import words_to_text

        with self._lock:
            return {
                "active": self.active,
                "lang": self._lang,
                "committed": words_to_text(self.committed),
                "partial": words_to_text(self.partial),
                "seconds": round(time.time() - self.started_at, 1) if self.active else 0.0,
                "error": self.error,
                # تشخيص الدقة: تأخر المعالجة بالثواني + عيّنات صوت مفقودة
                "lag": round(self.lag, 2),
                "max_lag": round(self.max_lag, 2),
                "dropped": self.dropped,
            }

    def final_text(self) -> str:
        from app.asr import words_to_text

        with self._lock:
            return words_to_text(self.committed)

    def clear(self) -> bool:
        """مسح النص الحالي (يبقى التسجيل شغّالًا إن كان)."""
        with self._lock:
            if self.active and self.committed:
                print("[vk] مسح النص أثناء الجلسة", flush=True)
            self.committed, self.partial = [], []
        return True


# --------------------------------------------------------------------------- #
#  واجهة JavaScript
# --------------------------------------------------------------------------- #
class JobCancelled(Exception):
    """أُلغيت عملية التفريغ من المستخدم."""


class Api:
    """تُستدعى من الواجهة (خيط pywebview) — كل العمل الثقيل في خيوط منفصلة."""

    def __init__(self, window_holder: dict[str, Any], engines: EngineCache):
        self._win = window_holder
        self.engines = engines
        self.live = LiveDictation(engines)
        self._job_lock = threading.Lock()
        self._cancel = threading.Event()
        self._sim_audio: np.ndarray | None = None  # وضع الاختبار: بثّ من ملف بدل المايك
        settings = _load_settings()
        lang = settings.get("lang")
        self.current_lang = lang if lang in LANG_MODELS else "ar"
        dialect = settings.get("dialect")
        self._dialect = dialect if dialect in AR_DIALECTS else "ar"
        self.live.set_dialect(self._dialect)
        speed = settings.get("speed")
        self._speed = speed if speed in _SPEED_TO_LOW_CPU else "fast"
        self.live.set_speed(self._speed)
        from app.hotkey import normalize_hotkey

        self._hotkey = normalize_hotkey(settings.get("hotkey"))
        self._beep = bool(settings.get("beep", True))
        self._hotwords = str(settings.get("hotwords") or "").strip()
        self.live.set_hotwords(self._hotwords)
        from app import mouse, spacing, storage, user_commands

        self._snippets_raw = str(settings.get("snippets") or "").strip()
        self._snippets = storage.parse_snippets(self._snippets_raw)
        self._user_cmds_raw = str(settings.get("user_commands") or "").strip()
        self._user_cmds = user_commands.parse_user_commands(self._user_cmds_raw)
        self._autofix_raw = str(settings.get("autofix") or "").strip()
        self._autofix = storage.parse_replacements(self._autofix_raw)
        self._grid = mouse.MouseGrid()
        self._spacer = spacing.SmartSpacer()
        self._mic = str(settings.get("mic") or "").strip()
        self.live.set_mic(self._mic)
        self._sleeping = False
        self._last_written_len = 0
        self._last_action: Any = None
        from app import talon_rules

        self._notes_dir = base_dir()
        self._rules = talon_rules.RuleRegistry(self._notes_dir / "commands")
        self._rules.reload()
        self._history: list[dict[str, str]] = storage.load_history(self._notes_dir)
        self._last_segments: list[dict[str, Any]] = []
        self._fg: Any = None  # هدف الكتابة (التطبيق الذي كان مركّزًا عند النقر)
        self._vk_error: str | None = None
        # متتبِّع النافئة النشطة: هدف احتياطي إن استحوذت نوافئنا على التركيز
        from app import focus

        self._tracker = focus.ForegroundTracker(OWN_TITLES)
        self._tracker.start()
        self._writer_stop: threading.Event | None = None
        self._writer_thread: threading.Thread | None = None
        self._discard_writes = False  # إلغاء: لا يُكتب شيء بعد الضغط على «إلغاء»
        self._write_lock = threading.Lock()  # لا يتقاطع خيطان في الكتابة
        self._typed = 0  # عدد الأحرف المكتوبة في التطبيق خلال الجلسة الحالية
        self._typed_text = ""  # نص كتبناه فعلًا (لمقارنته بالنص المُحسَّن عند الإيقاف)
        self._focus_warned = False
        # --- وضع الزر: إملاء نصّي أو أوامر صوتية ---
        mode = settings.get("mode")
        self._mode = mode if mode in ("dictate", "command", "code") else "dictate"
        # الأوضاع التي مرت بها الجلسة الحالية — قياس `replace` لا يُعَدّ إن
        # خلطت (صيغ الأوامر تُنفَّذ كمفاتيح بلا كتابة فتضخّم committed).
        self._modes_used: set[str] = {self._mode}
        self._cmd_buf = ""      # ما سُمع مؤخرًا في وضع الأوامر (طابور مطابقة)
        self._cmd_timer: threading.Timer | None = None
        self._cmd_show: str = ""   # الأمر المعروض على اللوحة قبل التنفيذ
        self._cmd_until = 0.0      # متى يختفي العرض
        self._cmd_pending: str = ""  # نص أمر معلّق: يُكتب إن ألغاه كلام متابَع
        self._cmd_run: Any = None    # تنفيذ معلّق (رموز/أوامر نظام) عند الصمت
        self._fmt: str = ""          # صيغة كود معلّقة (camelCase…) للمقطع التالي
        self._fmt_until = 0.0        # صلاحية الصيغة (ثوانٍ)
        self._lag_warned = False
        # نص مؤجَّل: الهدف لم يستقبل التركيز — يُعاد كل دورة ثم يُلغى بعد 3 ث
        # (بدل الكتابة في أي نافئة عشوائية مركّزة — قِيس:66 حرفًا في تطبيق خاطئ)
        self._deferred: list[tuple[float, str]] = []
        self._state: dict[str, Any] = {"phase": "idle", "progress": 0.0, "text": "", "error": None}

    def set_lang(self, lang: str) -> bool:
        if lang in LANG_MODELS:
            if lang != self.current_lang:
                self.current_lang = lang
                _save_settings({"lang": lang})
                # أثناء الكلام: نُبدّل الجلسة فورًا (مثل تبديل الوضع للكود)
                # — وإلا بقيت الجلسة القديمة تكتب بلغتها.
                if self.live.active and self._mode != "code":
                    self.live.switch_lang(lang)
            return True
        return False

    def set_dialect(self, dialect: str) -> bool:
        if dialect not in AR_DIALECTS:
            return False
        if dialect != self._dialect:
            self._dialect = dialect
            self.live.set_dialect(dialect)
            _save_settings({"dialect": dialect})
            print(f"[lang] اللهجة العربية ← {AR_DIALECTS[dialect]} ({dialect})", flush=True)
            if self.live.active and self.current_lang == "ar" and self._mode != "code":
                self.live.switch_lang("ar", force=True)
        return True

    # ------------------------------ الملفات ---------------------------- #
    def info(self) -> dict[str, Any]:
        from app.hotkey import hotkey_label

        return {
            "languages": [{"code": k, "label": v} for k, v in LANG_LABELS.items()],
            "dialects": [{"code": k, "label": v} for k, v in AR_DIALECTS.items()],
            "models_dir": str(self.engines.models_dir),
            "lang": self.current_lang,
            "dialect": self._dialect,
            "mode": self._mode,
            "speed": self._speed,
            "hotkey": self._hotkey,
            "hotkey_label": hotkey_label(self._hotkey),
            "beep": self._beep,
            "hotwords": self._hotwords,
            "snippets": self._snippets_raw,
            "user_commands": self._user_cmds_raw,
            "autofix": self._autofix_raw,
            "rules_stats": self._rules.stats,
            "autostart": __import__(
                "app.storage", fromlist=["is_autostart_enabled"]
            ).is_autostart_enabled(),
            "mic": self._mic,
            "microphones": self.list_microphones(),
            "commands_help": __import__(
                "app.user_commands", fromlist=["cheat_sheet"]
            ).cheat_sheet(),
        }

    def open_commands_folder(self) -> dict[str, Any]:
        """إنشاء مجلد الأوامر مع مثال جاهز وفتحه للمستخدم."""
        d = self._rules.ensure_dir_and_example()
        self._rules.reload(force=True)
        opened = False
        try:
            if sys.platform.startswith("win"):
                os.startfile(str(d))  # noqa: S606
                opened = True
        except Exception:  # noqa: BLE001
            opened = False
        return {"ok": opened, "path": str(d), "stats": self._rules.stats}

    def reload_rules(self) -> dict[str, int]:
        self._rules.reload(force=True)
        st = self._rules.stats
        print(f"[rules] أُعيد التحميل: {st['files']} ملف · {st['rules']} قاعدة", flush=True)
        return st

    def set_autofix(self, text: str) -> bool:
        from app import storage

        self._autofix_raw = (text or "").strip()
        self._autofix = storage.parse_replacements(self._autofix_raw)
        _save_settings({"autofix": self._autofix_raw})
        print(f"[ctx] قواعد تصحيح تلقائي: {len(self._autofix)}", flush=True)
        return True

    def set_autostart(self, enabled: bool) -> bool:
        from app import storage

        ok = storage.set_autostart(bool(enabled), ROOT)
        return storage.is_autostart_enabled() if ok else False

    def speak(self, text: str) -> bool:
        from app import system_actions

        return system_actions.speak_text(text)

    def backup_settings(self) -> str | None:
        import webview

        from app import storage

        win = self._win.get("window")
        if win is None:
            return None
        try:
            res = win.create_file_dialog(
                webview.SAVE_DIALOG,
                save_filename="mumli-backup.json",
                file_types=("نسخة إعدادات مُملي (*.json)",),
            )
        except Exception:
            return None
        if not res:
            return None
        return storage.write_backup_json(Path(str(res[0])), _load_settings())

    def restore_settings(self) -> dict[str, Any]:
        import webview

        from app import storage

        win = self._win.get("window")
        if win is None:
            return {"ok": False, "error": ""}
        try:
            res = win.create_file_dialog(
                webview.OPEN_DIALOG,
                allow_multiple=False,
                file_types=("نسخة إعدادات مُملي (*.json)", "الكل (*.*)"),
            )
        except Exception:
            return {"ok": False, "error": ""}
        if not res:
            return {"ok": False, "error": ""}
        raw, err = storage.read_backup_json(Path(str(res[0])))
        if raw is None:
            return {"ok": False, "error": err}
        _save_settings(raw)
        self._reload_settings_from_disk()
        return {"ok": True, "info": self.info()}

    def _reload_settings_from_disk(self) -> None:
        from app import storage, user_commands
        from app.hotkey import normalize_hotkey

        s = _load_settings()
        if s.get("lang") in LANG_MODELS:
            self.current_lang = s["lang"]
        if s.get("dialect") in AR_DIALECTS:
            self._dialect = s["dialect"]
            self.live.set_dialect(self._dialect)
        if s.get("speed") in _SPEED_TO_LOW_CPU:
            self._speed = s["speed"]
            self.live.set_speed(self._speed)
        if s.get("mode") in ("dictate", "command", "code"):
            self._mode = s["mode"]
        self._hotkey = normalize_hotkey(s.get("hotkey"))
        hk = self._win.get("hotkey")
        if hk is not None:
            hk.set_hotkey(self._hotkey)
        self._beep = bool(s.get("beep", True))
        self._hotwords = str(s.get("hotwords") or "").strip()
        self.live.set_hotwords(self._hotwords)
        self._snippets_raw = str(s.get("snippets") or "").strip()
        self._snippets = storage.parse_snippets(self._snippets_raw)
        self._user_cmds_raw = str(s.get("user_commands") or "").strip()
        self._user_cmds = user_commands.parse_user_commands(self._user_cmds_raw)
        self._autofix_raw = str(s.get("autofix") or "").strip()
        self._autofix = storage.parse_replacements(self._autofix_raw)
        self._mic = str(s.get("mic") or "").strip()
        self.live.set_mic(self._mic)

    def list_microphones(self) -> list[str]:
        from app import storage

        return storage.list_input_microphones()

    def set_mic(self, name: str) -> bool:
        self._mic = (name or "").strip()
        self.live.set_mic(self._mic)
        _save_settings({"mic": self._mic})
        print(f"[audio] الميكروفون ← {self._mic or 'الافتراضي'}", flush=True)
        return True

    def export_history(self) -> str | None:
        if not self._history:
            return "خطأ: السجل فارغ."
        lines = [f"[{it.get('time', '')}] {it.get('text', '')}" for it in self._history]
        return self.save_text("\n".join(lines))

    def set_user_commands(self, text: str) -> bool:
        from app import user_commands

        self._user_cmds_raw = (text or "").strip()
        self._user_cmds = user_commands.parse_user_commands(self._user_cmds_raw)
        _save_settings({"user_commands": self._user_cmds_raw})
        print(f"[user-cmd] أوامر خاصة محفوظة: {len(self._user_cmds)}", flush=True)
        return True

    def add_quick_command(
        self, phrase: str, kind: str, value: str, scope: str = ""
    ) -> dict[str, Any]:
        """إضافة أمر خاص بسهولة من الواجهة بدون كتابة صيغ أو تعديل ملفات."""
        from app import user_commands

        p = (phrase or "").strip()
        if not p:
            return {"ok": False, "error": "اكتب الجملة اللي هتقولها أولًا."}
        action, err = user_commands.build_command_action(kind, value)
        if action is None:
            return {"ok": False, "error": err}
        self._user_cmds_raw = user_commands.append_command_line(
            self._user_cmds_raw, p, action, scope=scope
        )
        self._user_cmds = user_commands.parse_user_commands(self._user_cmds_raw)
        _save_settings({"user_commands": self._user_cmds_raw})
        print(f"[user-cmd] أُضيف أمر جديد: {p!r} ← {action!r}", flush=True)
        return {
            "ok": True,
            "user_commands": self._user_cmds_raw,
            "entries": user_commands.list_command_entries(self._user_cmds_raw),
        }

    def remove_quick_command(self, line_index: int) -> dict[str, Any]:
        """حذف أمر خاص بضغطة واحدة من القائمة السهلة."""
        from app import user_commands

        self._user_cmds_raw = user_commands.remove_command_line(
            self._user_cmds_raw, int(line_index)
        )
        self._user_cmds = user_commands.parse_user_commands(self._user_cmds_raw)
        _save_settings({"user_commands": self._user_cmds_raw})
        return {
            "ok": True,
            "user_commands": self._user_cmds_raw,
            "entries": user_commands.list_command_entries(self._user_cmds_raw),
        }

    def set_snippets(self, text: str) -> bool:
        from app import storage

        self._snippets_raw = (text or "").strip()
        self._snippets = storage.parse_snippets(self._snippets_raw)
        _save_settings({"snippets": self._snippets_raw})
        print(f"[ctx] اختصارات نصية محفوظة: {len(self._snippets)}", flush=True)
        return True

    def get_history(self) -> list[dict[str, str]]:
        return list(self._history)

    def clear_history(self) -> bool:
        from app import storage

        self._history = []
        storage.save_history(base_dir(), [])
        return True

    def _record_history(self, text: str) -> None:
        from app import storage

        clean = (text or "").strip()
        if not clean:
            return
        entry = {"time": time.strftime("%H:%M"), "text": clean}
        self._history.insert(0, entry)
        self._history = self._history[:storage.HISTORY_LIMIT]
        storage.save_history(base_dir(), self._history)

    def set_speed(self, speed: str) -> bool:
        if speed in _SPEED_TO_LOW_CPU:
            self._speed = speed
            self.live.set_speed(speed)
            _save_settings({"speed": speed})
            print(f"[vk] وضع السرعة ← {speed}", flush=True)
            return True
        return False

    def set_hotkey(self, hotkey: str) -> dict[str, Any]:
        from app.hotkey import hotkey_label, normalize_hotkey

        hk = normalize_hotkey(hotkey)
        self._hotkey = hk
        _save_settings({"hotkey": hk})
        listener = self._win.get("hotkey")
        ok = True
        if listener is not None:
            ok = bool(listener.set_hotkey(hk))
        print(f"[hotkey] اختيار: {hotkey_label(hk)} ({'✓' if ok else '✗'})", flush=True)
        return {"ok": ok, "hotkey": hk, "label": hotkey_label(hk)}

    def set_beep(self, enabled: bool) -> bool:
        self._beep = bool(enabled)
        _save_settings({"beep": self._beep})
        return self._beep

    def test_beep(self) -> bool:
        from app import system_actions

        system_actions.play_chime(True)
        return True

    def open_app_folder(self) -> bool:
        """فتح مجلد البرنامج للوصول السريع إلى السجل والإعدادات."""
        folder = str(base_dir())
        try:
            if sys.platform.startswith("win"):
                os.startfile(folder)  # noqa: S606
                return True
            return False
        except Exception:  # noqa: BLE001
            return False

    def set_hotwords(self, text: str) -> bool:
        clean = (text or "").strip()
        self._hotwords = clean
        self.live.set_hotwords(clean)
        _save_settings({"hotwords": clean})
        parts = clean.replace("،", "\n").replace(",", "\n").splitlines()
        count = sum(1 for p in parts if p.strip())
        print(f"[ctx] كلمات خاصة محفوظة: {count}", flush=True)
        return True

    def pick_file(self) -> str | None:
        import webview

        win = self._win.get("window")
        if win is None:
            return None
        try:
            res = win.create_file_dialog(
                webview.OPEN_DIALOG,
                allow_multiple=False,
                file_types=(
                    "ملفات صوت وفيديو "
                    "(*.mp3;*.m4a;*.wav;*.ogg;*.flac;*.3gp;*.opus;*.aac;*.wma;*.amr;"
                    "*.mp4;*.mkv;*.mov;*.avi;*.webm)",
                    "الكل (*.*)",
                ),
            )
        except Exception:
            res = None
        if not res:
            return None
        return str(res[0])

    def transcribe(self, path: str, lang: str = "ar") -> dict[str, Any]:
        if not self._job_lock.acquire(blocking=False):
            return {"ok": False, "error": "هناك عملية تفريغ تعمل بالفعل."}
        self._cancel.clear()
        threading.Thread(target=self._transcribe_worker, args=(path, lang), daemon=True).start()
        return {"ok": True}

    def cancel(self) -> bool:
        self._cancel.set()
        return True

    def _transcribe_worker(self, path: str, lang: str) -> None:
        from app.asr import resolve_langs
        from app.audio import load_audio

        try:
            self._state = {"phase": "decoding", "progress": 0.0, "text": "",
                           "error": None, "file": path}
            pcm = load_audio(path)
            duration = pcm.size / SAMPLE_RATE
            self._state = {"phase": "transcribing", "progress": 0.0, "text": "", "error": None,
                           "file": path, "duration": round(duration, 1)}
            engine = self.engines.get(lang)
            last = {"p": -1.0}

            def on_progress(p: float) -> None:
                if self._cancel.is_set():
                    raise JobCancelled()
                if p - last["p"] >= 0.02 or p >= 1.0:
                    last["p"] = p
                    self._state["progress"] = round(p, 3)

            from app.asr import join_words

            segments = engine.transcribe_segments(
                pcm, langs=resolve_langs(lang, self._dialect), progress=on_progress,
                hotwords=self._hotwords or None,
            )
            self._last_segments = segments
            text = join_words(seg.get("text", "") for seg in segments)
            self._state = {"phase": "done", "progress": 1.0, "text": text, "error": None,
                           "file": path, "duration": round(duration, 1),
                           "has_srt": bool(segments)}
        except JobCancelled:
            self._state = {"phase": "idle", "progress": 0.0, "text": "", "error": None}
        except Exception as ex:  # noqa: BLE001
            self._state = {"phase": "error", "progress": 0.0, "text": "",
                           "error": str(ex), "file": path}
        finally:
            self._job_lock.release()

    def state(self) -> dict[str, Any]:
        return self._state

    # --------------------------- الإملاء المباشر ------------------------ #
    def live_start(self, lang: str = "ar") -> dict[str, Any]:
        try:
            if self._sim_audio is not None:
                return self.live.start_simulated(lang, self._sim_audio)
            return self.live.start(lang)
        except Exception as ex:  # noqa: BLE001
            return {"active": False, "error": str(ex), "committed": "", "partial": ""}

    def live_stop(self) -> dict[str, Any]:
        return self.live.stop()

    def live_state(self) -> dict[str, Any]:
        return self.live.state()

    def live_clear(self) -> bool:
        return self.live.clear()

    # ------------------- أيقونة الـ tray: إملاء متواصل ------------------ #
    def vk_toggle(self) -> dict[str, Any]:
        """نقرة أيقونة الـ tray: تبدأ الإملاء أو توقفه (خيط الـ tray)."""
        # لا نُلغي الأمر المعلّق هنا: المستخدم قد يضغط الأيقونة لإيقاف الإملاء
        # بعد أن يقول الأمر مباشرة، فيضيع ما قاله. الإلغاء في `vk_cancel` فقط.
        if self.live.active:
            return self.vk_paste()
        return self.vk_begin()

    def _capture_target(self) -> Any:
        """التطبيق الذي سنكتب فيه: النافئة النشطة أو آخر نافئة ليست نوافئنا."""
        from app import focus

        captured = focus.get_foreground()
        target = self._tracker.target_for(captured)
        print(
            f"[vk] هدف الكتابة: {target!r} عنوان={focus.get_title(target)!r} "
            f"مُلتقط={captured!r}",
            flush=True,
        )
        return target

    def vk_begin(self) -> dict[str, Any]:
        """بدء الإملاء المتواصل — كل نص مُلتزم يُكتب فورًا في التطبيق المركّز."""
        from app import focus

        target = self._capture_target()
        self._fg = target
        self._typed = 0
        self._typed_text = ""
        self._sleeping = False  # كل جلسة جديدة تبدأ صاحية وجاهزة للكتابة
        self._spacer.reset()
        self._focus_warned = False
        self._discard_writes = False
        self._lag_warned = False
        self._deferred = []
        self._cmd_buf = ""
        self._cmd_pending = ""
        self._cmd_run = None
        self._fmt, self._fmt_until = "", 0.0
        self._vk_error = None
        self._modes_used = {self._mode}

        # وضع الكود يعمل بالإنجليزية (جدول رموزه ومفاتيحه إنجليزية)
        lang = "en" if self._mode == "code" else self.current_lang
        st = self.live_start(lang)
        if st.get("error") or not st.get("active"):
            self._fg = None
            self._vk_error = st.get("error") or "تعذّر بدء الإملاء"
            print(f"[vk] بدء فاشل: {self._vk_error}", flush=True)
            self._tray_notify("تعذّر بدء الإملاء", str(self._vk_error), kind=3)
            return st

        # التغذية الراجعة عبر أيقونة الـ tray — بلا نافئة WebView2 ثانية
        if self._beep:
            from app import system_actions

            system_actions.play_chime(True)
        self._tray_recording(True)
        self._tray_notify(
            "بدأ الإملاء",
            "تكلّم الآن… نقر يسار على أيقونة الـ tray للإيقاف",
        )

        if target:
            # إن استحوذ الزر على التركيز رغم كل شيء، نعيده للتطبيق الهدف
            focus.restore(target)
        else:
            print(
                "[vk] تحذّر: لم يُعثَر على تطبيق هدف — سيُكتب في أي تطبيق "
                "يصبح مركّزًا أثناء الكلام",
                flush=True,
            )

        self._writer_stop = threading.Event()
        self._writer_thread = threading.Thread(
            target=self._writer_loop, daemon=True, name="mumli-writer"
        )
        self._writer_thread.start()
        from app.asr import effective_beam

        eff_beam = effective_beam(hotwords=self._hotwords or None, prefer_quality=True)
        print(
            f"[vk] بدء الإملاء المتواصل ✓ "
            f"(beam={eff_beam} low_cpu={self.live._effective_low_cpu()} "
            f"speed={self._speed})",
            flush=True,
        )
        return st

    def _stop_writer(self) -> None:
        """إيقاف خيط الكتابة والانتظار حتى يُنهي ما في يده (بلا سباق)."""
        stop = self._writer_stop
        if stop is not None:
            stop.set()
        self.live.text_ready.set()
        th = self._writer_thread
        if th is not None and th.is_alive():
            th.join(timeout=1.5)
        self._writer_stop = None
        self._writer_thread = None

    def _writer_loop(self) -> None:
        """خيط الكتابة: يصرَف النص المُلتزم فورًا إلى التطبيق المركّز."""
        from app import focus, insert, system_actions

        stop = self._writer_stop
        if stop is None:
            return
        system_actions.set_thread_priority(system_actions.THREAD_ABOVE_NORMAL)
        while not stop.is_set():
            self.live.text_ready.clear()
            try:
                self._check_lag()
                self._flush_deferred(focus, insert)
                for chunk in self.live.drain_new_chunks():
                    if stop.is_set():
                        break
                    self._write(chunk, focus, insert)
            except Exception as ex:  # noqa: BLE001
                print(f"[vk] خطأ في خيط الكتابة: {ex}", flush=True)
            if not stop.is_set():
                self.live.text_ready.wait(timeout=0.1)

    def _flush_deferred(self, focus: Any, insert: Any) -> None:
        """إعادة محاولة النصوص المؤجَّلة — تُلغى بعد 3 ث إن لم يصل هدفها.

        النص يبقى محفوظًا لا ضائعًا: إن عاد التركيز للتطبيق الصحيح (أو صار
        أمامه تطبيق عادي) كُتب فورًا؛ وإن بقي الهدف معطّلًا أُلغي بدل أن
        يذهب لنوافئ عشوائية.
        """
        if not self._deferred:
            return
        now = time.time()
        pending, self._deferred = self._deferred, []
        for t0, text in pending:
            if now - t0 > 3.0:
                print("[vk] أُلغي نص — تعذّر الوصول لهدفه:", text[:40], flush=True)
                continue
            self._write(text, focus, insert, allow_defer=False)

    def _check_lag(self) -> None:
        """إن تأخر المحرّك عن الصوت نُنبّه مرة واحدة (فقد كلمات = دقة أقل)."""
        lag = self.live.lag
        if lag > 2.0 and not self._lag_warned:
            self._lag_warned = True
            print(
                f"[diag] تأخر المعالجة {lag:.1f}s — الصوت يتقدّم على المحرّك؛ "
                f"قد تُهمل عيّنات. تكلّم أبطأ أو انتظر.",
                flush=True,
            )

    # -------------------------- الأوامر الصوتية ------------------------ #
    def _cancel_pending_command(self) -> None:
        """إلغاء أمر/صيغة معلّقة قبل تنفيذها (الضغط على الزر = إلغاء)."""
        t = self._cmd_timer
        if t is not None:
            t.cancel()
            self._cmd_timer = None
            if self._cmd_show:
                print("[cmd] أُلغي الأمر المعلّق قبل التنفيذ", flush=True)
        # تُمسح الحالة دائمًا — حتى الصيغ (محوّلات) التي لا تملك مؤقّتًا
        self._cmd_show, self._cmd_until = "", 0.0
        self._cmd_pending = ""
        self._cmd_run = None
        self._fmt, self._fmt_until = "", 0.0

    def _flash_cmd(self, label: str, secs: float = 1.6) -> None:
        self._cmd_show = label
        self._cmd_until = time.time() + secs

    def _handle_mouse(self, text: str, allow_suffix: bool = False) -> bool:
        from app import router

        return router.handle_mouse(self, text, allow_suffix=allow_suffix)

    def _handle_sleep_wake(self, text: str) -> bool:
        from app import router

        return router.handle_sleep_wake(self, text)

    def _handle_system_and_smart(self, text: str, allow_suffix: bool = False) -> bool:
        from app import router

        return router.handle_system_and_smart(self, text, allow_suffix=allow_suffix)

    def _command(self, text: str, dest: Any) -> None:
        """وضع الأوامر — مُدار عبر `app/router.py`."""
        from app import router

        router.dispatch_command(self, text, dest)

    def _cancel_pending_command_timer_only(self) -> None:
        t = self._cmd_timer
        if t is not None:
            t.cancel()
            self._cmd_timer = None
        self._cmd_run = None

    def _arm_pending(self, show: str, run: Any) -> None:
        """نافذة العرض+الإلغاء (400ms): يُنفَّذ `run` إن صمت الكلام.

        الإلغاء بثلاثة مسارات: كلام متابَع (كل وضع يقرأه بنفسه)، الزر/المايك
        (`_cancel_pending_command`)، أو أمر/مطابقة جديدة تحلّ محلّه.
        """
        self._cancel_pending_command_timer_only()
        self._cmd_show = show
        self._cmd_until = time.time() + 0.4
        self._cmd_run = run

        def _go() -> None:
            self._cmd_timer = None
            fn, self._cmd_run = self._cmd_run, None
            self._cmd_pending = ""
            if fn is None or self._discard_writes:
                return
            fn()

        timer = threading.Timer(0.4, _go)
        timer.daemon = True
        self._cmd_timer = timer
        timer.start()

    def _write(self, text: str, focus: Any, insert: Any, allow_defer: bool = True) -> None:
        """كتابة النص حيث يجب أن يذهب — يتصرّف كلوحة مفاتيح حقيقية.

        - المركّز تطبيق عادي → نكتب فيه **دون** لمس التركيز (لا نسرقه منه).
        - المركّز إحدى نوافئنا أو لا شيء → نعيد التركيز للتطبيق الذي بدأنا
          عنده ثم نكتب (هذا هو الحال الحرج: استحوذت نافئتنا على التركيز،
          أو أغلق المستخدم نافئته).
        - تعذّرت إعادة التركيز → النص **مؤجَّل** لا يُهمل ولا يذهب لتطبيق
          آخر: يُعاد كل دورة حتى يصل هدفه ويُلغى بعد 3 ث (كان يُكتب في أي
          نافئة مركّزة — قِيس:66 حرفًا في تطبيق خاطئ).
        """
        with self._write_lock:
            if self._discard_writes:
                print("[vk] مُلغى — أُهمل النص:", text[:40], flush=True)
                return
            fg = focus.get_foreground()
            dest = fg
            if not fg or focus.is_own(fg, OWN_TITLES):
                # إن أغلق المستخدم البرنامج الهدف، نصفّره حتى لا يُحبس أمر «إيقاف» أو «نام»
                if self._fg and not focus.exists(self._fg):
                    print(f"[vk] الهدف {self._fg!r} أُغلق — تحرير الهدف", flush=True)
                    self._fg = None
                dest = self._fg
                if not dest:
                    # أوامر النظام والنوم/الاستيقاظ تعمل فورًا حتى بلا نافذة كتابة
                    from app import commands as _cmds

                    if self._handle_sleep_wake(text):
                        return
                    meta = _cmds.match_meta(text, mode=self._mode)
                    if meta is not None:
                        label, kind, value = meta
                        print(f"[cmd] أمر نظام (بلا هدف): {label} ← {text!r}", flush=True)
                        self._arm_pending(f"🔊 {label}", lambda: self._run_meta(kind, value))
                        return
                    if allow_defer:
                        self._deferred.append((time.time(), text))
                        print("[vk] لا هدف الآن — أُجّل النص:", text[:40], flush=True)
                        return
                    print("[vk] لا هدف ولا تطبيق مركّز — أُهمل النص:", text[:40], flush=True)
                    return
                if fg != dest:
                    if not focus.restore(dest):
                        if not focus.exists(dest):
                            self._fg = None
                            from app import commands as _cmds

                            if self._handle_sleep_wake(text):
                                return
                            meta = _cmds.match_meta(text, mode=self._mode)
                            if meta is not None:
                                label, kind, value = meta
                                self._arm_pending(
                                    f"🔊 {label}", lambda: self._run_meta(kind, value)
                                )
                            return
                        if not self._focus_warned:
                            self._focus_warned = True
                            print(f"[vk] تعذّر إعادة التركيز إلى {dest!r}", flush=True)
                        if allow_defer:
                            self._deferred.append((time.time(), text))
                            print("[vk] أُجّل النص بانتظار التركيز:", text[:40], flush=True)
                            return
                        print("[vk] أُلغي نص — الهدف لا يستقبل التركيز:", text[:40], flush=True)
                        return
                    time.sleep(0.08)
            if self._mode == "command":
                # وضع الأوامر: لا نكتب النص بل نُطابقه بجدول الأوامر
                self._command(text, dest)
                return
            if self._mode == "code":
                # وضع الكود: يُطابق ثم يُكتب ما لم يُطابق (الإملاء يستمر)
                self._code_write(text, dest, focus, insert)
                return
            if self._mode == "dictate":
                # وضع الإملاء: رموز/أوامر نظام بنافذة إلغاء — وإلا حرفية
                self._dictate_write(text, dest, insert)
                return
            self._write_text(text, dest, insert)

    def _write_text(self, text: str, dest: Any, insert: Any) -> None:
        """كتابة حرفية في الهدف مع تصحيح تلقائي وتنسيق مسافات ذكي."""
        from app import storage

        out = storage.apply_replacements(text, self._autofix) if self._autofix else text
        out = self._spacer.format_chunk(out)
        if not out:
            return
        if insert.write(out):
            self._typed += len(out)
            self._typed_text += out
            self._last_written_len = len(out)
            print(f"[vk] كُتب ({self._typed}) في {dest!r}: {out.strip()[:60]}", flush=True)
        else:
            print("[vk] فشلت الكتابة:", out[:40], flush=True)

    def _code_write(self, text: str, dest: Any, focus: Any, insert: Any) -> None:
        """وضع الكود — مُدار عبر `app/router.py`."""
        from app import router

        router.dispatch_code(self, text, dest, insert)

    # ------------------- وضع الإملاء: رموز + أوامر نظام ----------------- #
    def _dictate_write(self, text: str, dest: Any, insert: Any) -> None:
        """وضع الإملاء — مُدار عبر `app/router.py`."""
        from app import router

        router.dispatch_dictate(self, text, dest, insert)

    def _run_symbol(self, actions: list[str], dest: Any, insert: Any) -> None:
        """تنفيذ رمز: النص يُكتب ويُعدّ في العدّاد (يبقى قياس replace صادقًا)."""
        from app import commands

        with self._write_lock:
            if self._discard_writes:
                return
            for act in actions:
                if act.startswith("@"):
                    commands.execute([act])
                else:
                    self._write_text(act, dest, insert)
            if any(x.startswith("@") for x in actions):
                keys = [x for x in actions if x.startswith("@")]
                self._last_action = lambda a=keys: commands.execute(a)
        print(f"[cmd] تنفيذ رمز: {' '.join(actions)!r}", flush=True)

    def _run_meta(self, kind: str, value: str) -> None:
        """تنفيذ أمر نظام: وضع / لغة / إيقاف — نفس مسارات الواجهة والـtray."""
        print(f"[cmd] تنفيذ أمر نظام: {kind}={value!r}", flush=True)
        if kind == "mode":
            self.set_mode(value)
            label = {"code": "⌨️ كود", "command": "🎛️ أوامر"}.get(value, "✍️ إملاء")
            self._tray_notify("🔄 الوضع", label)
        elif kind == "lang":
            if self.set_lang(value):
                self._tray_notify("🌐 اللغة", LANG_LABELS.get(value, value))
        elif kind == "stop" and self.live.active:
            self._cancel_pending_command()
            self.vk_paste(discard_trailing=True)

    def vk_paste(self, discard_trailing: bool = False) -> dict[str, Any]:
        """إيقاف الإملاء — يُصرَف آخر ما تبقّى (إلا عند الإيقاف الصوتي)."""
        from app import focus, insert

        self._cancel_pending_command()
        if discard_trailing:
            # إيقاف بأمر «إيقاف»: لا نكتب أي ذيل متأخّر أو صوت زائد بعد الأمر
            self._discard_writes = True
        st = self.live.stop()
        self._stop_writer()  # يُنهي ما في يده أولًا حتى لا يسبقه تصفير الهدف
        if discard_trailing:
            self.live.drain_new_chunks()
            self._deferred = []
        else:
            # نص أُلتزم أثناء الإيقاف نفسه — لا يُهمل عند الإيقاف بالزر
            for chunk in self.live.drain_new_chunks():
                self._write(chunk, focus, insert)
            self._flush_deferred(focus, insert)  # فرصة أخيرة للمؤجَّل قبل تصفير الهدف
        fg, self._fg = self._fg, None
        if self._beep:
            from app import system_actions

            system_actions.play_chime(False)
        self._tray_recording(False)
        self._tray_notify("انتهى الإملاء", f"كُتب {self._typed} حرف")
        print(
            f"[vk] إيقاف: كُتب {self._typed} حرف | هدف={fg!r} | "
            f"محرَّر={len(st.get('committed') or '')} حرف | خطأ={st.get('error')!r}",
            flush=True,
        )
        self._diag_replace(st)
        self._record_history(self._typed_text or st.get("committed") or "")
        return st

    def _diag_replace(self, st: dict[str, Any]) -> None:
        """قياس: هل النص المُحسَّن (full-context عند الإيقاف) يختلف عمّا كُتب؟

        إن اختلف كثيرًا فمعناه أن ما في التطبيق (نص جشِع أثناء الكلام) أدقّ
        ناقصًا من المُحسَّن — وهي إحدى فرضيتي انخفاض الدقة.
        """
        if self._mode != "dictate":
            return
        if self._modes_used - {"dictate"}:
            # خلط أوضاع في الجلسة: صيغ الأوامر تُنفَّذ كمفاتيح ولا تُكتب نصًا
            # (مقصود) — فـ`committed` يكبر على `_typed_text` بلا علاقة بالدقة.
            print(
                "[diag] replace: تُستثنى — وضع تغيّر أثناء الجلسة "
                f"({'، '.join(sorted(self._modes_used))})",
                flush=True,
            )
            return
        import difflib

        final = (st.get("committed") or "").strip()
        typed = self._typed_text.strip()
        if not final and not typed:
            return
        # إزالة أمر الإيقاف الصوتي من آخر النص المُلتزم حتى لا يفسد نسبة التطابق
        for stop_word in ("إيقاف.", "ايقاف.", "stop.", "إيقاف", "ايقاف", "stop"):
            if final.endswith(stop_word) and not typed.endswith(stop_word):
                final = final[: -len(stop_word)].strip()
                break
        if len(typed) > 20 and len(final) < len(typed) * 0.5:
            print(
                f"[diag] replace: كُتب={len(typed)} حرف | محرَّر={len(final)} حرف "
                "(مُختَصر بسبب مسح أثناء الجلسة)",
                flush=True,
            )
            return
        ratio = difflib.SequenceMatcher(None, typed, final).ratio()
        print(
            f"[diag] replace: كُتب={len(typed)} حرف | المُحسَّن={len(final)} حرف | "
            f"تطابق={ratio:.0%}",
            flush=True,
        )
        if ratio < 0.97:
            print(
                "[diag] النص المُحسَّن يختلف عمّا كُتب فعلًا — مؤشر على أن "
                "الجشِع أثناء الكلام أقل دقة (معالجة في المرحلة 2)",
                flush=True,
            )

    def vk_cancel(self) -> dict[str, Any]:
        """إيقاف دون كتابة ما تبقّى (إلغاء)."""
        # الإلغاء أولًا قبل أي انتظار: أي أمر معلّق يُسقط فورًا ولا يُنفَّذ
        # حتى لو تأخّر إيقاف الجلسة بعد نافذة الـ400ms.
        self._cancel_pending_command()
        self._grid.hide()
        self._discard_writes = True   # أي نص لاحق يُهمل — هذا إلغاء
        st = self.live.stop()
        self._stop_writer()
        self.live.drain_new_text()  # نُفرّغ حتى لا يكتبه الخيط التالي
        self._deferred = []  # الإلغاء يسقط المؤجَّل أيضًا
        self._fg = None
        self._tray_recording(False)
        print("[vk] إلغاء الإملاء", flush=True)
        return st

    def vk_state(self) -> dict[str, Any]:
        st = self.live.state()
        st["typed"] = self._typed
        st["has_target"] = self._fg is not None
        # عنوان التطبيق الذي سيُكتب فيه — ليعرضه تبويب الإملاء أيضًا
        st["target_title"] = ""
        st["app_profile"] = ""
        if self._fg:
            try:
                from app import focus, user_commands

                title = focus.get_title(self._fg) or ""
                st["target_title"] = title
                prof = user_commands.detect_profile(title)
                st["app_profile"] = prof[0] if prof else "عام"
            except Exception:  # noqa: BLE001
                pass
        st["sleeping"] = self._sleeping
        st["error"] = st.get("error") or self._vk_error
        st["mode"] = self._mode
        now = time.time()
        st["cmd"] = self._cmd_show if (self._cmd_show and now < self._cmd_until) else ""
        st["warn"] = self._live_warning()
        return st

    def set_mode(self, mode: str) -> dict[str, Any]:
        """تبديل وضع الزر: إملاء ✍️ · أوامر 🎛️ · كود ⌨️ (المايك نفسه)."""
        if mode in ("dictate", "command", "code") and mode != self._mode:
            self._mode = mode
            self._cmd_buf = ""
            self._cancel_pending_command()
            _save_settings({"mode": mode})
            # أثناء الكلام قد يغيّر الوضع لغة الجلسة (كود=إنجليزية) — نُبدّل
            # الجلسة فورًا، وإلا بقيت الجلسة العربية وكتبت نص الكود خامًا
            # («برنت» بدل print — رُصد فعلاً في سجل المستخدم).
            if self.live.active:
                self.live.switch_lang("en" if mode == "code" else self.current_lang)
            self._modes_used.add(mode)
            label = {"code": "⌨️ كود", "command": "🎛️ أوامر"}.get(mode, "✍️ إملاء")
            print(f"[vk] الوضع: {label}", flush=True)
            tray = self._win.get("tray")
            if tray is not None:
                tray.set_mode(mode)  # علامة ✓ في قائمة الـ tray
        return self.vk_state()

    def vk_first_run(self) -> bool:
        """إشارة أول تشغيل: تظهر مرة واحدة فوق الزر ثم تُخفى للأبد."""
        if _load_settings().get("seen"):
            return False
        _save_settings({"seen": True})
        return True

    def vk_reset_first_run(self) -> bool:
        """إعادة إشارة الترحيب (زر في الإعدادات) — تظهر فورًا عبر الـ tray."""
        _save_settings({"seen": True})
        self._tray_notify(
            "مرحبًا بك في مُملي",
            "نقر يسار على أيقونة الـ tray يبدأ الإملاء · يمينًا للقائمة",
        )
        return True

    # ------------------------- أيقونة الـ tray ------------------------- #
    def _tray_recording(self, on: bool) -> None:
        """تغيير أيقونة الـ tray: دائرة زرقاء أثناء الاستماع."""
        tray = self._win.get("tray")
        if tray is not None:
            try:
                tray.set_recording(on)
            except Exception:  # noqa: BLE001
                pass

    def _tray_notify(self, title: str, msg: str, kind: int = 1) -> None:
        """بالون في الزاوية — التغذية الراجعة بعد حذف النافئة العائمة.

        kind: 1=معلومات · 2=تحذير · 3=خطأ (NIIF_* في Win32).
        """
        tray = self._win.get("tray")
        if tray is not None:
            try:
                tray.notify(title, msg, kind)
            except Exception:  # noqa: BLE001
                pass

    def _live_warning(self) -> str:
        """تحذير على اللوحة: تأخر المعالجة أو صوت مفقود — سبب انخفاض الدقة."""
        if not self.live.active:
            return ""
        bits = []
        if self.live.lag > 2.0:
            bits.append(f"⚠ تأخر {self.live.lag:.1f}s — تكلّم أبطأ")
        if self.live.dropped:
            bits.append(f"⚠ فقد {self.live.dropped} عيّنة صوت")
        return " · ".join(bits)

    # --------------------------- نسخ وحفظ ------------------------------ #
    def copy_text(self, text: str) -> bool:
        try:
            import pyperclip

            pyperclip.copy(text)
            return True
        except Exception:  # noqa: BLE001
            return False

    def save_text(self, text: str) -> str | None:
        import webview

        win = self._win.get("window")
        if win is None:
            return None
        try:
            res = win.create_file_dialog(
                webview.SAVE_DIALOG,
                save_filename="مُملي-نص.txt",
                file_types=("ملف نصي (*.txt)",),
            )
        except Exception:
            return None
        if not res:
            return None
        target = Path(str(res[0]))
        if target.suffix.lower() != ".txt":
            target = target.with_suffix(".txt")
        try:
            target.write_text(text, encoding="utf-8")
            return str(target)
        except Exception as ex:  # noqa: BLE001
            return f"خطأ: {ex}"

    def save_vtt(self) -> str | None:
        import webview

        if not self._last_segments:
            return "خطأ: لا توجد مقاطع مؤقّتة لحفظها."
        win = self._win.get("window")
        if win is None:
            return None
        try:
            res = win.create_file_dialog(
                webview.SAVE_DIALOG,
                save_filename="مُملي-ترجمة.vtt",
                file_types=("ملف ترجمة ويب (*.vtt)",),
            )
        except Exception:
            return None
        if not res:
            return None
        target = Path(str(res[0]))
        if target.suffix.lower() != ".vtt":
            target = target.with_suffix(".vtt")
        try:
            from app.asr import segments_to_vtt

            target.write_text(segments_to_vtt(self._last_segments), encoding="utf-8")
            return str(target)
        except Exception as ex:  # noqa: BLE001
            return f"خطأ: {ex}"

    def save_srt(self) -> str | None:
        import webview

        if not self._last_segments:
            return "خطأ: لا توجد مقاطع مؤقّتة لحفظها."
        win = self._win.get("window")
        if win is None:
            return None
        try:
            res = win.create_file_dialog(
                webview.SAVE_DIALOG,
                save_filename="مُملي-ترجمة.srt",
                file_types=("ملف ترجمة (*.srt)",),
            )
        except Exception:
            return None
        if not res:
            return None
        target = Path(str(res[0]))
        if target.suffix.lower() != ".srt":
            target = target.with_suffix(".srt")
        try:
            from app.asr import segments_to_srt

            target.write_text(segments_to_srt(self._last_segments), encoding="utf-8")
            return str(target)
        except Exception as ex:  # noqa: BLE001
            return f"خطأ: {ex}"

    def shutdown(self) -> None:
        """إيقاف كل الخيوط عند الخروج — بلا نداءات مفقودة."""
        self._cancel_pending_command()
        self._grid.hide()
        self._discard_writes = True
        self._stop_writer()
        hk = self._win.get("hotkey")
        if hk is not None:
            try:
                hk.stop()
            except Exception:  # noqa: BLE001
                pass
        try:
            self._tracker.stop()
        except Exception:  # noqa: BLE001
            pass
        try:
            self.live.stop()
        except Exception:  # noqa: BLE001
            pass
        self.engines.unload()

    def quit(self) -> None:
        self.shutdown()
        self._win["quitting"] = True  # إغلاق حقيقي: حدث closing لا يُخفى
        tray = self._win.get("tray")
        if tray is not None:
            try:
                tray.stop()
            except Exception:  # noqa: BLE001
                pass
        win = self._win.get("window")
        if win is not None:
            win.destroy()


# --------------------------------------------------------------------------- #
#  التشغيل
# --------------------------------------------------------------------------- #
def run_gui(models_dir: Path, lib_path: Path | None, autotest: str | None = None,
            autotest_live: str | None = None, autotest_vk: str | None = None,
            autotest_focus: str | None = None) -> int:
    _boot("دخول run_gui")
    from app import system_actions

    print(
        f"[sys] المعالج: {os.cpu_count()} منطقي | خيوط المحرّك: {default_threads()} | "
        f"توفير الطاقة: {'نعم' if system_actions.is_power_saver() else 'لا'} | "
        f"SIMD: {_simd_info()}",
        flush=True,
    )
    ui = resource_dir() / "app" / "ui" / "index.html"
    if not ui.is_file():
        print(f"لم يتم العثور على الواجهة: {ui}", file=sys.stderr)
        return 1

    engines = EngineCache(models_dir, lib_path)
    holder: dict[str, Any] = {}
    api = Api(holder, engines)
    _boot("Api جاهز (webview والمحرّك لم يُحمَّلا بعد)")

    # اختصار لوحة مفاتيح عام (ويندوز فقط) لبدء/إيقاف الإملاء من أي برنامج
    if sys.platform.startswith("win"):
        from app.hotkey import GlobalHotkey

        hk = GlobalHotkey(on_trigger=api.vk_toggle, hotkey=api._hotkey)
        holder["hotkey"] = hk
        hk.start()

    # أيقونة الـ tray أولًا — ctypes خالص بدل الزر العائم (بلا WebView2 ثانية):
    # نقر يسار = بدء/إيقاف · يمين = قائمة (الوضع/فتح/خروج) · balloons بدل اللوحة.
    if sys.platform.startswith("win"):
        from app.tray import Tray

        def _open_window() -> None:
            win = holder.get("window")
            if win is None:
                return
            try:
                win.show()
                if hasattr(win, "restore"):
                    win.restore()
            except Exception as ex:  # noqa: BLE001
                print(f"[tray] فشل فتح النافذة: {ex}", flush=True)

        tray = Tray(
            on_toggle=api.vk_toggle,
            on_open=_open_window,
            on_quit=api.quit,
            on_mode=api.set_mode,
            mode=api.info().get("mode", "dictate"),
        )
        if tray.start():
            holder["tray"] = tray
            _boot("أيقونة الـ tray جاهزة")
            if api.vk_first_run():
                tray.notify(
                    "مرحبًا بك في مُملي",
                    "نقر يسار على أيقونة الـ tray يبدأ الإملاء · "
                    "يمينًا للقائمة (الوضع/الإعدادات/خروج)",
                )
        else:
            print("[tray] لم تظهر أيقونة الـ tray — استمر البرنامج بلاها", flush=True)

    import webview

    window = webview.create_window(
        "مُملي للكمبيوتر — تفريغ صوتي دون إنترنت",
        url=ui.as_uri(),
        js_api=api,
        width=1020,
        height=720,
        min_size=(720, 520),
        background_color="#0f1115",
        text_select=True,
    )
    holder["window"] = window
    _boot("نافئة الواجهة أُنشئت (WebView2 يبدأ تحميلها)")

    # إغلاق النافذة = إخفاء فوري وإعادة فتحها من الـ tray بلا انتظار.
    # حدث `closing` يُلغى بإرجاع False (راجع pywebview Event.set).
    def _on_closing(*_a: Any) -> Any:
        if holder.get("quitting"):
            return None  # خروج حقيقي من قائمة الـ tray
        try:
            window.hide()
        except Exception as ex:  # noqa: BLE001
            print(f"[ui] فشل إخفاء النافذة: {ex}", flush=True)
        return False  # يُلغى الإغلاق → تبقى حيّة مخفية

    window.events.closing += _on_closing

    def _on_before_load(*_a: Any) -> None:
        # فصل زمني: من دخول الحلقة إلى هنا = تشغيل عملية WebView2؛ ومن هنا
        # إلى `loaded` = تحميل الصفحة وJS — يكشف أين تُهدر الثواني.
        _boot("بدأ تحميل الصفحة (عملية WebView2 جاهزة)")

    window.events.before_load += _on_before_load

    def _on_loaded(*_a: Any) -> None:
        _boot("الواجهة حُمِّلت (WebView2 جاهز)")

        # تحميل اللغتين + تسخينهما في الخلفية: زر «بدء» فوري، وتبديل اللغة
        # أثناء الكلام استبدال فوري (لا تحميل1.6–6.8 ث ولا تسخين6–13 ث
        # وسط الجلسة كان يحرق النواتين مع خيط الصوت → تأخّر2.06 ث).
        def _preload() -> None:
            try:
                api.engines.get(api.current_lang)
                # على الأجهزة الضعيفة (≤ 2 نواة): لا نحمّل اللغة الثانية تلقائيًا
                # حتى لا نسحب النواتين وقت الإملاء ونرفع استهلاك الذاكرة؛ تُحمَّل عند الحاجة.
                preload_all = os.environ.get("MUMLI_PRELOAD_ALL") == "1"
                if (os.cpu_count() or 1) >= 4 or preload_all:
                    for l in LANG_MODELS:
                        if l == api.current_lang:
                            continue
                        while api.live.active:
                            time.sleep(0.5)
                        api.engines.get(l)
                else:
                    print("[boot] جهاز بنواتين — تحميل اللغة الثانية عند الطلب فقط", flush=True)
            except Exception as ex:  # noqa: BLE001
                print(f"[boot] التحميل المسبق فشل: {ex}", flush=True)

        threading.Thread(target=_preload, daemon=True, name="mumli-preload").start()

    window.events.loaded += _on_loaded

    if autotest:  # وضع الاختبار: بدء تفريغ تلقائي من الواجهة بعد تحميلها (بدون نافذة اختيار)
        import json as _json

        def _auto(_ev=None) -> None:
            def _later() -> None:
                time.sleep(1.5)
                js = f"startTranscription({_json.dumps(str(autotest))})"
                print(f"[autotest] evaluating: {js}", flush=True)
                try:
                    window.evaluate_js(js)
                    print("[autotest] evaluate_js done", flush=True)
                except Exception as ex:  # noqa: BLE001
                    print(f"[autotest] evaluate_js FAILED: {ex!r}", flush=True)

            threading.Thread(target=_later, daemon=True).start()

        window.events.loaded += _auto
        print("[autotest] handler registered", flush=True)

    if autotest_live:  # وضع الاختبار: محاكاة إملاء مباشر من ملف بدل المايك
        import json as _json

        def _auto_live(_ev=None) -> None:
            def _later() -> None:
                from app.audio import load_audio

                time.sleep(1.5)
                api._sim_audio = load_audio(autotest_live)
                js = ("document.querySelector('.tabs button[data-tab=\"live\"]').click();"
                      "toggleLive();")
                print(f"[autotest-live] evaluating: {js}", flush=True)
                try:
                    window.evaluate_js(js)
                    print("[autotest-live] evaluate_js done", flush=True)
                except Exception as ex:  # noqa: BLE001
                    print(f"[autotest-live] FAILED: {ex!r}", flush=True)
                    return

                # إيقاف تلقائي بعد انتهاء الصوت المحاكى
                duration = api._sim_audio.size / SAMPLE_RATE
                time.sleep(duration + 2.0)
                try:
                    window.evaluate_js("toggleLive()")
                    print("[autotest-live] auto-stop done", flush=True)
                except Exception as ex:  # noqa: BLE001
                    print(f"[autotest-live] auto-stop FAILED: {ex!r}", flush=True)

            threading.Thread(target=_later, daemon=True).start()

        window.events.loaded += _auto_live

    if autotest_vk:  # وضع الاختبار: محاكاة نقرة الزر (بدء ثم إيقاف)
        def _auto_vk(_ev=None) -> None:
            def _later() -> None:
                from app.audio import load_audio

                time.sleep(2.0)
                api._sim_audio = load_audio(autotest_vk)
                if autotest_focus:  # وضع الاختبار: نفعّل نافئة الهدف قبل البدء
                    from app import focus as _focus

                    _focus.activate_by_name(autotest_focus)
                    time.sleep(0.8)
                print("[autotest-vk] begin", flush=True)
                api.vk_toggle()
                duration = api._sim_audio.size / SAMPLE_RATE
                time.sleep(duration + 1.5)
                print("[autotest-vk] stop+paste", flush=True)
                api.vk_toggle()

            threading.Thread(target=_later, daemon=True).start()

        window.events.loaded += _auto_vk

    _boot("دخول حلقة pywebview")
    try:
        # ملف WebView2 ثابت بجانب البرنامج (private_mode=False): كاش V8/GPU
        # محفوظ بين التشغيلات → تشغيل أسرع، وبلا محاولة حذف مؤقتة تفشل في كل
        # خروج (`Failed to delete user data folder` في سجل المستخدم).
        webview.start(
            debug=bool(__import__("os").environ.get("MUMLI_DEBUG")),
            private_mode=False,
            storage_path=str(base_dir() / "webview_profile"),
        )
    finally:
        api.shutdown()
    return 0


def _simd_info() -> str:
    """ميزات SIMD في المعالج — تحدّد مسار التسريع الذي يستخدمه tinyasr.

    المحرّك يكتشف المستوى وقت التشغيل (AVX512 > AVX2 > AVX > SSE2). النسخة
    الأقدم من المعالج بلا AVX2 تعني مسار SSE2 أبطأ بـ~3.7 مرة، لذا نطبعه
    في السجل حتى نعرف سبب البطء عند قياس الأداء.
    """
    # مفاتيح numpy بأحرف كبيرة: AVX512F / AVX2 / FMA3 / AVX / SSE42
    names = (("AVX512F", "avx512"), ("AVX2", "avx2"), ("FMA3", "fma"),
             ("AVX", "avx"), ("SSE42", "sse4.2"))
    feats: dict[str, bool] = {}
    for mod in ("numpy._core._multiarray_umath", "numpy.core._multiarray_umath"):
        try:
            feats = dict(__import__(mod, fromlist=["x"]).__cpu_features__)
            break
        except Exception:  # noqa: BLE001 — بناء numpy بلا هذه الخاصية
            continue
    if not feats:
        return "غير معروف (numpy بلا __cpu_features__)"
    flags = " ".join(f"{label}={'نعم' if feats.get(key) else 'لا'}" for key, label in names)

    # نفس منطق `x86()` في المحرّك (engine-src/src/kernels.rs) — المسار المتوقع
    avx2 = bool(feats.get("AVX2")) and bool(feats.get("FMA3"))
    avx512 = (avx2 and all(feats.get(k) for k in
                           ("AVX512F", "AVX512BW", "AVX512DQ", "AVX512VL")))
    level = ("AVX512" if avx512 else "AVX2" if avx2
             else "AVX" if feats.get("AVX") else "SSE2 (الأبطأ ~3.7x)")
    return f"{flags} ← مسار المحرّك: {level}"


def run_cli(path: str, lang: str, models_dir: Path, lib_path: Path | None,
            max_seconds: float | None = None) -> int:
    """تفريغ ملف من سطر الأوامر. يعيد 0 عند النجاح و1 عند الفشل.

    نلتقط كل استثناء هنا عن قصد: في النسخة المجمّعة على ويندوز (windowed)
    يعرض PyInstaller نافذة خطأ عند أي استثناء غير مُعالَج، وهذه النافذة
    تُعلّق عمليات CI إلى الأبد.

    كل الطباعة هنا `flush=True` لأن المخرجات تُوجَّه إلى ملف في النسخة
    المجمّعة، وبدون ذلك لا تظهر النتائج إلا عند امتلاء المخزّن (8KB) — وهو
    ما يجعل قياس الأداء المستمر من CI مستحيلًا.
    """
    try:
        from app.asr import default_beam, resolve_langs
        from app.audio import load_audio

        # بلا تسخين: تفريغ الملف يمسّ النموذج بنفسه فلا فائدة من تشغيل
        # مسارات البث مسبقًا (يُضيف ثوانٍ بلا مقابل في مسار CLI/CI).
        engines = EngineCache(models_dir, lib_path, warm=False)
        print(f"الملف: {path}\nاللغة: {lang}", flush=True)
        print(f"النظام: {os.cpu_count()} منطقي | خيوط المحرّك: {engines.threads} | "
              f"beam={default_beam()} | langs={resolve_langs(lang) or 'auto'} | "
              f"SIMD: {_simd_info()}", flush=True)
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
        print(f"\n({took:.2f}s) | معامل السرعة {took / max(0.001, dur):.2f}x "
              f"(1.00x = الزمن الحقيقي)\n\n{text}", flush=True)
        engines.unload()
        if not text.strip():
            print("تحذير: لم يُرجع المحرّك أي نص", file=sys.stderr, flush=True)
            return 1
        return 0
    except Exception:  # noqa: BLE001
        import traceback

        traceback.print_exc()
        return 1


def ensure_stdio() -> None:
    """ضمان أن المخرجات قابلة للكتابة قبل أي `print`.

    نسخة ويندوز المجمّعة `windowed` (بلا وحدة تحكم) يكون فيها stdout = None
    أو غير صالح للكتابة، فينهار التطبيق عند أول طباعة. نوجّه المخرجات إلى
    `mumli.log` بجانب البرنامج — تُقرأ يدويًا عند المعالجة، وآليًا بواسطة CI.
    """
    frozen = bool(getattr(sys, "frozen", False))
    on_windows = sys.platform.startswith("win")

    if not (frozen and on_windows):
        # وضع طبيعي (طرفية): نترك المخرجات كما هي ما دامت موجودة وسليمة
        if getattr(sys, "stdout", None) is not None and getattr(sys, "stderr", None) is not None:
            return

    try:
        log_path = base_dir() / "mumli.log"
        # دورة السجل: نُبقي آخر ~100KB — السجل المتراكم من بناءات قديمة
        # يُضلّل التشخيص (سطور «الزر العائم» وTracebacks لم تعد موجودة).
        try:
            if log_path.exists() and log_path.stat().st_size > 100_000:
                old = base_dir() / "mumli.log.old"
                old.unlink(missing_ok=True)
                log_path.rename(old)
        except OSError:
            pass  # تدوير تجميلي — الكتابة أهم
        log = open(log_path, "a", encoding="utf-8", errors="replace")
        sys.stdout = log
        sys.stderr = log
    except Exception:  # noqa: BLE001 — مجلد غير قابل للكتابة (مثل Program Files)
        devnull = open(os.devnull, "w", encoding="utf-8", errors="replace")
        sys.stdout = devnull
        sys.stderr = devnull


def main(argv: list[str] | None = None) -> int:
    ensure_stdio()
    _boot("وحدات الأساس جاهزة — numpy والمحرّك وPyAV مؤجّلة")
    parser = argparse.ArgumentParser(description="مُملي للكمبيوتر")
    parser.add_argument("--transcribe", metavar="FILE", help="تفريغ ملف بدون واجهة")
    parser.add_argument("--max-seconds", type=float, default=None, metavar="N",
                        help="التفريغ أول N ثانية فقط من الملف (لقياس الأداء سريعًا)")
    parser.add_argument("--lang", default="ar", choices=sorted(LANG_MODELS))
    parser.add_argument("--models", type=Path, default=None, help="مجلد النماذج")
    parser.add_argument("--lib", type=Path, default=None, help="مسار مكتبة المحرّك")
    parser.add_argument("--autotest", metavar="FILE",
                        help="(اختبار) تفريغ تلقائي للملف بعد فتح الواجهة")
    parser.add_argument("--autotest-live", metavar="FILE",
                        help="(اختبار) محاكاة إملاء مباشر من ملف بدل المايك")
    parser.add_argument("--autotest-vk", metavar="FILE",
                        help="(اختبار) محاكاة اختصار الإملاء: بدء ثم لصق")
    parser.add_argument("--autotest-focus", metavar="NAME",
                        help="(اختبار) تفعيل نافئة بهذا العنوان قبل بدء الإملاء")
    parser.add_argument("--selftest", action="store_true",
                        help="فحص ذاتي بلا واجهة → selftest-report.txt (0=سليم)")
    args = parser.parse_args(argv)

    models_dir = args.models or (base_dir() / "models")
    if not (models_dir / "ar.tzf").is_file():
        print(f"النماذج غير موجودة في: {models_dir}", file=sys.stderr)
        return 1
    lib_path = args.lib or (base_dir() / "engine" / _lib_name())

    if args.selftest:
        from app.selftest import run_selftest

        return run_selftest(models_dir, lib_path)
    if args.transcribe:
        return run_cli(args.transcribe, args.lang, models_dir, lib_path,
                       max_seconds=args.max_seconds)
    return run_gui(models_dir, lib_path, autotest=args.autotest,
                   autotest_live=args.autotest_live, autotest_vk=args.autotest_vk,
                   autotest_focus=args.autotest_focus)


def _lib_name() -> str:
    if sys.platform.startswith("win"):
        return "tinyasr.dll"
    if sys.platform == "darwin":
        return "libtinyasr.dylib"
    return "libtinyasr.so"


if __name__ == "__main__":
    raise SystemExit(main())
