"""الإملاء المباشر: مايك ← طابور ← محرّك ← حالة للواجهة."""

from __future__ import annotations

import os
import queue
import threading
import time
from typing import TYPE_CHECKING, Any, Callable

from app.config import _SPEED_TO_LOW_CPU, AR_DIALECTS, SAMPLE_RATE
from app.engine_cache import EngineCache, default_low_cpu

if TYPE_CHECKING:
    import numpy as np


class LiveDictation:
    """بث مباشر من المايك بخيط التقاط منفصل (100ms chunks)."""

    CHUNK_MS = 100

    def __init__(
        self,
        engines: EngineCache,
        on_error: Callable[[str], None] | None = None,
    ):
        self.engines = engines
        self._on_error = on_error
        self._lock = threading.RLock()
        self._switch_lock = threading.Lock()
        self._session = None
        # 30 ث صوت: يتسع لذروة تحميل بلا هدر عيّنات
        self._queue: queue.Queue[Any] = queue.Queue(maxsize=300)
        self._worker: threading.Thread | None = None
        self._stream = None
        self._lang = "ar"
        self.committed: list[dict[str, Any]] = []
        self.partial: list[dict[str, Any]] = []
        self._new: list[str] = []
        self.active = False
        self.switching = False
        self.error: str | None = None
        self.started_at = 0.0
        self.dropped = 0
        self.lag = 0.0
        self.max_lag = 0.0
        self.max_queued = 0
        self.level = 0.0  # مستوى الصوت اللحظي (0.0..1.0) لمؤشر المايك
        self.last_diag: dict[str, Any] = {}
        self._new_lock = threading.Lock()
        self.text_ready = threading.Event()
        self._prio_prev: int | None = None
        self._speed: str = "fast"
        self._hotwords: str = ""
        self._dialect: str = "ar"
        self._mode: str = "dictate"
        self._mic: str = ""

    def set_dialect(self, dialect: str) -> None:
        if dialect in AR_DIALECTS:
            self._dialect = dialect

    def set_speed(self, speed: str) -> None:
        if speed in _SPEED_TO_LOW_CPU:
            self._speed = speed

    def set_mode(self, mode: str) -> None:
        if mode not in ("dictate", "command", "code"):
            return
        self._mode = mode
        with self._lock:
            if self._session is not None:
                hw = self._effective_hotwords() or ""
                try:
                    self._session.set_context(hw)
                except Exception:  # noqa: BLE001
                    pass

    def set_hotwords(self, text: str) -> None:
        self._hotwords = (text or "").strip()
        with self._lock:
            if self._session is not None:
                hw = self._effective_hotwords() or ""
                try:
                    self._session.set_context(hw)
                except Exception:  # noqa: BLE001
                    pass

    def _effective_hotwords(self) -> str | None:
        from app import commands
        from app.asr import merge_hotwords

        if os.environ.get("MUMLI_NO_CMD_HINTS") == "1":
            return merge_hotwords(self._hotwords)
        return merge_hotwords(self._hotwords, commands.context_hints(self._mode))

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

        if system_actions.is_power_saver():
            return 2
        val = default_low_cpu(self._speed)
        if val == 0 and (os.cpu_count() or 1) <= 2:
            return 1
        return val

    def _restore_priority(self) -> None:
        from app import system_actions

        if self._prio_prev is not None:
            system_actions.set_process_priority(self._prio_prev)
            self._prio_prev = None
        system_actions.set_power_throttling(False)

    # ------------------------------ التحكم ----------------------------- #
    def _prepare(self, lang: str) -> None:
        self._lang = lang
        self.committed, self.partial, self.error = [], [], None
        with self._new_lock:
            self._new = []
        self.dropped, self.lag, self.max_lag = 0, 0.0, 0.0
        self.max_queued = 0
        self.level = 0.0
        self.switching = False
        engine = self.engines.get(lang)
        from app.asr import resolve_langs

        eff_hw = self._effective_hotwords()
        self._session = engine.create_session(
            langs=resolve_langs(self._lang, self._dialect),
            low_cpu=self._effective_low_cpu(),
            hotwords=eff_hw,
            prefer_quality=True,
        )
        if eff_hw:
            self._session.set_context(eff_hw)
        self._queue = queue.Queue(maxsize=300)
        self.active = True
        self.started_at = time.time()

    def _calc_level(self, chunk: np.ndarray) -> float:
        try:
            import numpy as np

            rms = float(np.sqrt(np.mean(np.square(chunk))))
            return min(1.0, rms * 8.0)
        except Exception:  # noqa: BLE001
            return 0.0

    def start(self, lang: str = "ar") -> dict[str, Any]:
        import sounddevice as sd

        with self._lock:
            if self.active:
                return self.state()
            self._prepare(lang)
            block = SAMPLE_RATE * self.CHUNK_MS // 1000

            def _on_audio(indata, _frames, _time_info, status) -> None:
                if status:
                    pass
                samples = indata[:, 0].copy()
                self.level = self._calc_level(samples)
                try:
                    self._queue.put_nowait((time.time(), samples))
                    q = self._queue.qsize()
                    if q > self.max_queued:
                        self.max_queued = q
                except queue.Full:
                    self.dropped += 1

            self._worker = threading.Thread(
                target=self._run, daemon=True, name="mumli-asr-worker"
            )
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
            except Exception:  # noqa: BLE001
                stream_kw.pop("device", None)
                self._stream = sd.InputStream(**stream_kw)
            self._stream.start()
        from app import system_actions

        self._prio_prev = system_actions.get_process_priority()
        system_actions.set_process_priority(system_actions.ABOVE_NORMAL_CLASS)
        system_actions.set_power_throttling(True)
        return self.state()

    def start_simulated(self, lang: str, pcm: np.ndarray) -> dict[str, Any]:
        """وضع اختبار: بثّ محاكى من ملف صوتي بنفس إيقاع المايك."""
        from app import system_actions

        with self._lock:
            if self.active:
                return self.state()
            self._prepare(lang)
            self._worker = threading.Thread(
                target=self._run, daemon=True, name="mumli-asr-worker"
            )
            self._worker.start()
        threading.Thread(
            target=self._feed_sim, args=(pcm,), daemon=True, name="mumli-sim-feed"
        ).start()
        self._prio_prev = system_actions.get_process_priority()
        system_actions.set_process_priority(system_actions.ABOVE_NORMAL_CLASS)
        system_actions.set_power_throttling(True)
        return self.state()

    def _feed_sim(self, pcm: np.ndarray) -> None:
        step = SAMPLE_RATE * self.CHUNK_MS // 1000
        for i in range(0, pcm.size, step):
            if not self.active:
                break
            chunk = pcm[i:i + step]
            self.level = self._calc_level(chunk)
            try:
                self._queue.put_nowait((time.time(), chunk))
            except queue.Full:
                self.dropped += 1
            time.sleep(self.CHUNK_MS / 1000)
        try:
            self._queue.put_nowait(None)
        except queue.Full:
            pass

    def switch_lang(self, lang: str, force: bool = False) -> bool:
        """تبديل لغة/لهجة الجلسة أثناء الكلام — التحميل خارج قفل العامل."""
        with self._switch_lock:
            if not self.active or (not force and lang == self._lang):
                return False
            self.switching = True
            try:
                from app.asr import resolve_langs

                engine = self.engines.get(lang)
                eff_hw = self._effective_hotwords()
                new = engine.create_session(
                    langs=resolve_langs(lang, self._dialect),
                    low_cpu=self._effective_low_cpu(),
                    hotwords=eff_hw,
                    prefer_quality=True,
                )
                if eff_hw:
                    new.set_context(eff_hw)
            except Exception as ex:  # noqa: BLE001
                self.switching = False
                print(f"[vk] تعذّر تبديل لغة الجلسة: {ex}", flush=True)
                return False
            with self._lock:
                if not self.active or (not force and lang == self._lang):
                    old, stale = None, new
                else:
                    old, self._session = self._session, new
                    self._lang = lang
                    self.partial = []
                    stale = None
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
            # نأخذ commit من الجلسة القديمة فقط — نتجاهل replace حتى لا يطغى
            # على نص الجلسة الجديدة أو يخلط بين اللغتين.
            if old_events and stale is None:
                with self._lock:
                    for ev in old_events:
                        if ev.get("type") == "commit":
                            self._apply(ev)
            self.switching = False
            if stale is not None:
                return False
            print(
                f"[vk] لغة الجلسة ← {lang} (تبديل الوضع أثناء الكلام)",
                flush=True,
            )
            return True

    def switch_lang_async(self, lang: str, force: bool = False) -> None:
        """تبديل لغة الجلسة في خيط خلفي حتى لا تتجمّد الواجهة أو أيقونة الـ tray."""
        threading.Thread(
            target=self.switch_lang,
            args=(lang,),
            kwargs={"force": force},
            daemon=True,
            name="mumli-lang-switch",
        ).start()

    def stop(self) -> dict[str, Any]:
        with self._lock:
            if not self.active:
                return self.state()
            self.active = False
            self.switching = False
            self.level = 0.0
            stream, self._stream = self._stream, None
        if stream is not None:
            try:
                stream.stop()
                stream.close()
            except Exception:  # noqa: BLE001
                pass
        try:
            self._queue.put(None, timeout=1.0)
        except queue.Full:
            pass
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
        from app.asr import words_to_text

        self._restore_priority()
        chars = len(words_to_text(self.committed))
        max_lag = round(max(self.max_lag, self.lag), 2)
        self.last_diag = {
            "max_lag": max_lag,
            "dropped": self.dropped,
            "max_queued": self.max_queued,
            "chars": chars,
        }
        print(
            f"[diag] تشخيص: تأخر أقصى={max_lag:.2f}s | "
            f"عيّنات مهجورة={self.dropped} (كل عيّنة 0.1s صوت) | "
            f"أقصى طابور={self.max_queued} | "
            f"محرَّر={chars} حرف",
            flush=True,
        )
        return self.state()

    # ------------------------------ التشغيل ---------------------------- #
    def _handle_worker_failure(self, err: str) -> None:
        """إيقاف المايك وتحديث الحالة عند أي خطأ غير متوقع في خيط المحرّك."""
        with self._lock:
            self.error = err
            self.active = False
            self.switching = False
            self.level = 0.0
            stream, self._stream = self._stream, None
            sess, self._session = self._session, None
        if stream is not None:
            try:
                stream.stop()
                stream.close()
            except Exception:  # noqa: BLE001
                pass
        if sess is not None:
            try:
                sess.close()
            except Exception:  # noqa: BLE001
                pass
        self._restore_priority()
        self.text_ready.set()
        print(f"[live] خطأ غير متوقع في خيط المعالجة — أُوقف الإملاء: {err}", flush=True)
        if self._on_error is not None:
            try:
                self._on_error(err)
            except Exception:  # noqa: BLE001
                pass

    def _run(self) -> None:
        from app import system_actions

        system_actions.set_thread_priority(system_actions.THREAD_ABOVE_NORMAL)
        while True:
            item = self._queue.get()
            if item is None:
                return
            captured, chunk = item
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
                    err = str(ex)
                    break
        self._handle_worker_failure(err)

    def _apply(self, ev: dict[str, Any]) -> None:
        from app.asr import words_to_text

        t = ev.get("type")
        if t == "commit":
            words = ev.get("words", [])
            self.committed.extend(words)
            chunk = words_to_text(words)
            if chunk:
                with self._new_lock:
                    self._new.append(chunk)
                self.text_ready.set()
            self.partial = []
        elif t == "replace":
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
        with self._new_lock:
            if not self._new:
                return []
            chunks = list(self._new)
            self._new = []
            return chunks

    def drain_new_text(self) -> str:
        chunks = self.drain_new_chunks()
        return " ".join(c.strip() for c in chunks if c.strip()) if chunks else ""

    # ------------------------------ الحالة ----------------------------- #
    def state(self) -> dict[str, Any]:
        from app.asr import words_to_text

        with self._lock:
            return {
                "active": self.active,
                "switching": self.switching,
                "lang": self._lang,
                "committed": words_to_text(self.committed),
                "partial": words_to_text(self.partial),
                "seconds": round(time.time() - self.started_at, 1) if self.active else 0.0,
                "error": self.error,
                "lag": round(self.lag, 2),
                "max_lag": round(self.max_lag, 2),
                "dropped": self.dropped,
                "level": round(self.level, 3) if self.active else 0.0,
                "last_diag": dict(self.last_diag) if self.last_diag else None,
            }

    def final_text(self) -> str:
        from app.asr import words_to_text

        with self._lock:
            return words_to_text(self.committed)

    def clear(self) -> bool:
        """مسح النص الحالي والمقاطع المعلّقة التي لم تُكتب بعد."""
        with self._lock:
            if self.active and self.committed:
                print("[vk] مسح النص أثناء الجلسة", flush=True)
            self.committed, self.partial = [], []
        with self._new_lock:
            self._new = []
        return True
