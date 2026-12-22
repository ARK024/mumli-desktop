#!/usr/bin/env python3
"""مُملي للكمبيوتر — تفريغ صوتي وإملاء عربي/إنجليزي دون إنترنت.

التشغيل:
    python main.py                    # تشغيل الواجهة
    python main.py --transcribe FILE  # تفريغ بدون واجهة (سطر أوامر)
"""

from __future__ import annotations

import argparse
import os
import queue
import sys
import threading
import time
from pathlib import Path
from typing import Any

import numpy as np

ROOT = Path(__file__).resolve().parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from app.asr import Engine, default_beam, resolve_langs, words_to_text  # noqa: E402
from app.audio import load_audio  # noqa: E402

SAMPLE_RATE = 16000
HOTKEY = "<ctrl>+<shift>+<space>"     # صيغة pynput للاختصار العام
HOTKEY_LABEL = "Ctrl + Shift + Space"
LANG_MODELS = {  # اللغة → ملف النموذج
    "ar": "ar.tzf",
    "en": "en-ru-uk.tzf",
}
LANG_LABELS = {"ar": "العربية", "en": "English"}


def base_dir() -> Path:
    """مجلد البرنامج: بجانب الملف التنفيذي في النسخة المحمولة، أو جذر المشروع."""
    if getattr(sys, "frozen", False):
        return Path(sys.executable).resolve().parent
    return ROOT


def resource_dir() -> Path:
    """مجلد الموارد داخل التغليف (واجهة HTML) — `_internal` في PyInstaller onedir."""
    meipass = getattr(sys, "_MEIPASS", None)
    return Path(meipass) if meipass else ROOT


class EngineCache:
    """نموذج واحد نشط في كل مرة (سلوك مُملي) — يُحمَّل عند الطلب ويُفرَّغ عند التبديل."""

    def __init__(self, models_dir: Path, lib_path: Path | None = None, threads: int = 0):
        self.models_dir = models_dir
        self.lib_path = lib_path
        self.threads = threads or default_threads()
        self._engines: dict[str, Engine] = {}
        self._lock = threading.Lock()

    def get(self, lang: str) -> Engine:
        if lang not in LANG_MODELS:
            raise ValueError(f"لغة غير مدعومة: {lang}")
        with self._lock:
            eng = self._engines.get(lang)
            if eng is None:
                models = self.models_dir
                eng = Engine(
                    asr_path=models / LANG_MODELS[lang],
                    vad_path=models / "silero_vad.onnx",
                    para_path=models / "tinypar.tpar",
                    lib_path=self.lib_path,
                    threads=self.threads,
                )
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


# --------------------------------------------------------------------------- #
#  الإملاء المباشر: مايك → طابور → محرك → حالة للواجهة
# --------------------------------------------------------------------------- #
class LiveDictation:
    """بث مباشر من المايك بخيط التقاط منفصل (سلوكي مُملي: 100ms chunks)."""

    CHUNK_MS = 100

    def __init__(self, engines: EngineCache):
        self.engines = engines
        self._lock = threading.Lock()
        self._session = None
        self._queue: queue.Queue[np.ndarray] = queue.Queue(maxsize=100)
        self._worker: threading.Thread | None = None
        self._stream = None
        self._lang = "ar"
        self.committed: list[dict[str, Any]] = []
        self.partial: list[dict[str, Any]] = []
        self.active = False
        self.error: str | None = None
        self.started_at = 0.0

    # ------------------------------ التحكم ----------------------------- #
    def _prepare(self, lang: str) -> None:
        """تجهيز جلسة + طابور + خيط العامل (تُفترض قفل `self._lock`)."""
        self._lang = lang
        self.committed, self.partial, self.error = [], [], None
        engine = self.engines.get(lang)
        self._session = engine.create_session(langs=resolve_langs(self._lang))
        self._queue = queue.Queue(maxsize=100)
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
                    self._queue.put_nowait(indata[:, 0].copy())
                except queue.Full:
                    pass  # الطابور ممتلئ: نهمل العيّنة بدل نوقف الصوت

            self._worker = threading.Thread(target=self._run, daemon=True)
            self._worker.start()
            self._stream = sd.InputStream(
                samplerate=SAMPLE_RATE, channels=1, dtype="float32",
                blocksize=block, callback=_on_audio,
            )
            self._stream.start()
        return self.state()

    def start_simulated(self, lang: str, pcm: np.ndarray) -> dict[str, Any]:
        """وضع اختبار: بثّ محاكى من ملف صوتي بنفس إيقاع المايك (بدون جهاز صوت)."""
        with self._lock:
            if self.active:
                return self.state()
            self._prepare(lang)
            self._worker = threading.Thread(target=self._run, daemon=True)
            self._worker.start()
        threading.Thread(target=self._feed_sim, args=(pcm,), daemon=True).start()
        return self.state()

    def _feed_sim(self, pcm: np.ndarray) -> None:
        step = SAMPLE_RATE * self.CHUNK_MS // 1000
        for i in range(0, pcm.size, step):
            if not self.active:
                break
            try:
                self._queue.put_nowait(pcm[i:i + step])
            except queue.Full:
                pass
            time.sleep(self.CHUNK_MS / 1000)  # إيقاع حقيقي كأن المايك يعمل
        try:
            self._queue.put_nowait(None)  # type: ignore[arg-type]
        except queue.Full:
            pass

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
        return self.state()

    # ------------------------------ التشغيل ---------------------------- #
    def _run(self) -> None:
        while True:
            chunk = self._queue.get()
            if chunk is None:
                return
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
        t = ev.get("type")
        if t == "commit":
            self.committed.extend(ev.get("words", []))
            self.partial = []
        elif t == "replace":
            self.committed = list(ev.get("words", []))
            self.partial = []
        elif t == "partial":
            self.partial = list(ev.get("open", [])) + list(ev.get("tail", []))

    # ------------------------------ الحالة ----------------------------- #
    def state(self) -> dict[str, Any]:
        with self._lock:
            return {
                "active": self.active,
                "lang": self._lang,
                "committed": words_to_text(self.committed),
                "partial": words_to_text(self.partial),
                "seconds": round(time.time() - self.started_at, 1) if self.active else 0.0,
                "error": self.error,
            }

    def final_text(self) -> str:
        with self._lock:
            return words_to_text(self.committed)

    def clear(self) -> bool:
        """مسح النص الحالي (يبقى التسجيل شغّالًا إن كان)."""
        with self._lock:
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
        self.current_lang = "ar"
        self._fg: Any = None  # النافئة النشطة عند بدء الإملاء (لإعادتها قبل اللصق)
        self._hotkey_listener: Any = None
        self._vk_error: str | None = None
        self._state: dict[str, Any] = {"phase": "idle", "progress": 0.0, "text": "", "error": None}

    def set_lang(self, lang: str) -> bool:
        if lang in LANG_MODELS:
            self.current_lang = lang
            return True
        return False

    # ------------------------------ الملفات ---------------------------- #
    def info(self) -> dict[str, Any]:
        from app.audio import is_audio_file  # noqa: F401

        return {
            "languages": [{"code": k, "label": v} for k, v in LANG_LABELS.items()],
            "models_dir": str(self.engines.models_dir),
        }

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
                    "ملفات صوتية (*.mp3;*.m4a;*.wav;*.ogg;*.flac;*.3gp;*.opus;*.aac;*.wma;*.amr)",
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

            text = engine.transcribe(pcm, langs=resolve_langs(lang), progress=on_progress)
            self._state = {"phase": "done", "progress": 1.0, "text": text, "error": None,
                           "file": path, "duration": round(duration, 1)}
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

    # --------------------- لوحة الإملاء الصوتية العالمية ---------------- #
    def vk_toggle(self) -> dict[str, Any]:
        """تُستدعى من اختصار لوحة المفاتيح (في خيط منفصل)."""
        if self.live.active:
            return self.vk_paste()
        return self.vk_begin()

    def vk_begin(self) -> dict[str, Any]:
        from app import focus

        self._fg = focus.get_foreground()  # قبل أن تسرق نافئتُنا التركيز
        st = self.live_start(self.current_lang)
        if st.get("error") or not st.get("active"):
            self._fg = None
            return st
        ov = self._win.get("overlay")
        if ov is not None:
            try:
                ov.show()
            except Exception:  # noqa: BLE001
                pass
        return st

    def vk_paste(self) -> dict[str, Any]:
        """إيقاف + لصق النص في التطبيق الذي كان مركّزًا."""
        st = self.live.stop()
        self._hide_overlay()
        text = (st.get("committed") or "").strip()
        fg, self._fg = self._fg, None
        print(f"[vk] paste: text_len={len(text)} fg={fg!r} err={st.get('error')!r}", flush=True)
        if text and fg is not None:
            threading.Thread(
                target=self._restore_and_paste, args=(fg, text), daemon=True
            ).start()
        return st

    def vk_cancel(self) -> dict[str, Any]:
        """إيقاف بدون لصق (إلغاء الإملاء)."""
        st = self.live.stop()
        self._hide_overlay()
        self._fg = None
        return st

    def vk_state(self) -> dict[str, Any]:
        st = self.live.state()
        st["hotkey"] = HOTKEY_LABEL
        st["error"] = st.get("error") or self._vk_error
        return st

    def _hide_overlay(self) -> None:
        ov = self._win.get("overlay")
        if ov is not None:
            try:
                ov.hide()
            except Exception:  # noqa: BLE001
                pass

    @staticmethod
    def _restore_and_paste(fg: Any, text: str) -> None:
        from app import focus, insert

        focus.restore(fg)
        time.sleep(0.4)
        insert.paste(text)

    # ------------------------- الاختصار العالمي ------------------------ #
    def start_hotkey(self) -> bool:
        """تسجيل اختصار الإملاء العام (pynput). يُرجع False عند التعذّر."""
        try:
            from pynput.keyboard import GlobalHotKeys
        except Exception as ex:  # noqa: BLE001
            print(f"[hotkey] pynput غير متاح: {ex}", flush=True)
            return False
        try:
            self._hotkey_listener = GlobalHotKeys(
                {HOTKEY: lambda: threading.Thread(target=self.vk_toggle, daemon=True).start()}
            )
            self._hotkey_listener.start()
            return True
        except Exception as ex:  # noqa: BLE001
            print(f"[hotkey] تعذّر تسجيل الاختصار {HOTKEY_LABEL}: {ex}", flush=True)
            self._hotkey_listener = None
            return False

    def stop_hotkey(self) -> None:
        if self._hotkey_listener is not None:
            try:
                self._hotkey_listener.stop()
            except Exception:  # noqa: BLE001
                pass
            self._hotkey_listener = None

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

    def quit(self) -> None:
        self.stop_hotkey()
        self.live.stop()
        self.engines.unload()
        win = self._win.get("window")
        if win is not None:
            win.destroy()


# --------------------------------------------------------------------------- #
#  التشغيل
# --------------------------------------------------------------------------- #
def run_gui(models_dir: Path, lib_path: Path | None, autotest: str | None = None,
            autotest_live: str | None = None, autotest_vk: str | None = None,
            autotest_focus: str | None = None) -> int:
    import webview

    ui = resource_dir() / "app" / "ui" / "index.html"
    if not ui.is_file():
        print(f"لم يتم العثور على الواجهة: {ui}", file=sys.stderr)
        return 1

    engines = EngineCache(models_dir, lib_path)
    holder: dict[str, Any] = {}
    api = Api(holder, engines)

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

    # نافذة الإملاء العائمة (تظهر عند ضغط الاختصار)
    overlay = webview.create_window(
        "إملاء مُملي",
        url=(resource_dir() / "app" / "ui" / "vk.html").as_uri(),
        js_api=api,
        width=560,
        height=250,
        on_top=True,
        hidden=True,
        focus=False,
        background_color="#12151b",
    )
    holder["overlay"] = overlay

    hotkey_ok = api.start_hotkey()
    print(f"[hotkey] {HOTKEY_LABEL}: {'مُسجّل ✅' if hotkey_ok else 'غير متاح ⚠️'}", flush=True)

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

    if autotest_vk:  # وضع الاختبار: محاكاة ضغط الاختصار (بدء ثم لصق)
        def _auto_vk(_ev=None) -> None:
            def _later() -> None:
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

    try:
        webview.start(debug=bool(__import__("os").environ.get("MUMLI_DEBUG")))
    finally:
        api.stop_hotkey()
        engines.unload()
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
        engines = EngineCache(models_dir, lib_path)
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
        log = open(base_dir() / "mumli.log", "a", encoding="utf-8", errors="replace")
        sys.stdout = log
        sys.stderr = log
    except Exception:  # noqa: BLE001 — مجلد غير قابل للكتابة (مثل Program Files)
        devnull = open(os.devnull, "w", encoding="utf-8", errors="replace")
        sys.stdout = devnull
        sys.stderr = devnull


def main(argv: list[str] | None = None) -> int:
    ensure_stdio()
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
    args = parser.parse_args(argv)

    models_dir = args.models or (base_dir() / "models")
    if not (models_dir / "ar.tzf").is_file():
        print(f"النماذج غير موجودة في: {models_dir}", file=sys.stderr)
        return 1
    lib_path = args.lib or (base_dir() / "engine" / _lib_name())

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
