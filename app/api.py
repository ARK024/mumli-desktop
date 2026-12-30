"""واجهة JavaScript (جسر pywebview) — كل العمل الثقيل في خيوط منفصلة."""

from __future__ import annotations

import os
import sys
import threading
import time
from pathlib import Path
from typing import TYPE_CHECKING, Any

from app.config import (
    _SPEED_TO_LOW_CPU,
    AR_DIALECTS,
    LANG_LABELS,
    LANG_MODELS,
    OWN_TITLES,
    VERSION,
    data_dir,
    load_settings,
    save_settings,
)
from app.engine_cache import EngineCache
from app.live import LiveDictation

if TYPE_CHECKING:
    import numpy as np


class JobCancelled(Exception):
    """أُلغيت عملية التفريغ من المستخدم."""


class Api:
    """تُستدعى من الواجهة (خيط pywebview) — كل العمل الثقيل في خيوط منفصلة."""

    def __init__(self, window_holder: dict[str, Any], engines: EngineCache):
        self._win = window_holder
        self.engines = engines
        self.live = LiveDictation(engines, on_error=self._on_live_error)
        self._job_lock = threading.Lock()
        self._toggle_lock = threading.Lock()
        self._state_lock = threading.Lock()
        self._cmds_lock = threading.Lock()
        self._shutdown_done = False
        self._cancel = threading.Event()
        self._sim_audio: np.ndarray | None = None
        settings = load_settings()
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
        from app import focus, mouse, spacing, storage, talon_rules, user_commands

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
        self._notes_dir = data_dir()
        self._rules = talon_rules.RuleRegistry(self._notes_dir / "commands")
        self._rules.reload()
        self._history: list[dict[str, str]] = storage.load_history(self._notes_dir)
        self._last_segments: list[dict[str, Any]] = []
        self._fg: Any = None
        self._vk_error: str | None = None
        self._tracker = focus.ForegroundTracker(OWN_TITLES)
        self._tracker.start()
        self._writer_stop: threading.Event | None = None
        self._writer_thread: threading.Thread | None = None
        self._discard_writes = False
        self._write_lock = threading.Lock()
        self._typed = 0
        self._typed_text = ""
        self._focus_warned = False
        mode = settings.get("mode")
        self._mode = mode if mode in ("dictate", "command", "code") else "dictate"
        self.live.set_mode(self._mode)
        self._modes_used: set[str] = {self._mode}
        self._cmd_buf = ""
        self._cmd_timer: threading.Timer | None = None
        self._cmd_show: str = ""
        self._cmd_until = 0.0
        self._cmd_pending: str = ""
        self._cmd_run: Any = None
        self._fmt: str = ""
        self._fmt_until = 0.0
        self._lag_warned = False
        self._deferred: list[tuple[float, str]] = []
        self._state: dict[str, Any] = {
            "phase": "idle", "progress": 0.0, "text": "", "error": None
        }

    def _on_live_error(self, err: str) -> None:
        self._vk_error = err
        self._tray_recording(False)
        self._tray_notify("توقّف الإملاء بسبب خطأ", err[:200], kind=3)

    # ------------------------------ اللغات والوضع ---------------------- #
    def set_lang(self, lang: str) -> bool:
        if lang in LANG_MODELS:
            if lang != self.current_lang:
                self.current_lang = lang
                save_settings({"lang": lang})
                if self.live.active and self._mode != "code":
                    self.live.switch_lang_async(lang)
            return True
        return False

    def set_dialect(self, dialect: str) -> bool:
        if dialect not in AR_DIALECTS:
            return False
        if dialect != self._dialect:
            self._dialect = dialect
            self.live.set_dialect(dialect)
            save_settings({"dialect": dialect})
            print(f"[lang] اللهجة العربية ← {AR_DIALECTS[dialect]} ({dialect})", flush=True)
            if self.live.active and self.current_lang == "ar" and self._mode != "code":
                self.live.switch_lang_async("ar", force=True)
        return True

    # ------------------------------ المعلومات -------------------------- #
    def info(self) -> dict[str, Any]:
        from app import storage, user_commands
        from app.hotkey import hotkey_label

        return {
            "version": VERSION,
            "languages": [{"code": k, "label": v} for k, v in LANG_LABELS.items()],
            "dialects": [{"code": k, "label": v} for k, v in AR_DIALECTS.items()],
            "models_dir": str(self.engines.models_dir),
            "data_dir": str(data_dir()),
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
            "command_entries": user_commands.list_command_entries(self._user_cmds_raw),
            "autofix": self._autofix_raw,
            "rules_stats": self._rules.stats,
            "autostart": storage.is_autostart_enabled(),
            "mic": self._mic,
            "microphones": self.list_microphones(),
            "commands_help": user_commands.cheat_sheet(),
            "last_diag": dict(self.live.last_diag) if self.live.last_diag else None,
        }

    def open_commands_folder(self) -> dict[str, Any]:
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

    def reload_rules(self) -> dict[str, Any]:
        self._rules.reload(force=True)
        st = self._rules.stats
        print(f"[rules] أُعيد التحميل: {st['files']} ملف · {st['rules']} قاعدة", flush=True)
        return st

    def set_autofix(self, text: str) -> bool:
        from app import storage

        with self._cmds_lock:
            self._autofix_raw = (text or "").strip()
            self._autofix = storage.parse_replacements(self._autofix_raw)
        save_settings({"autofix": self._autofix_raw})
        print(f"[ctx] قواعد تصحيح تلقائي: {len(self._autofix)}", flush=True)
        return True

    def set_autostart(self, enabled: bool) -> bool:
        from app import storage
        from app.config import ROOT

        ok = storage.set_autostart(bool(enabled), ROOT)
        return storage.is_autostart_enabled() if ok else False

    def speak(self, text: str) -> bool:
        from app import system_actions

        return system_actions.speak_text(text)

    def stop_speak(self) -> bool:
        from app import system_actions

        return system_actions.stop_speaking()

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
        except Exception:  # noqa: BLE001
            return None
        if not res:
            return None
        return storage.write_backup_json(Path(str(res[0])), load_settings())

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
        except Exception:  # noqa: BLE001
            return {"ok": False, "error": ""}
        if not res:
            return {"ok": False, "error": ""}
        raw, err = storage.read_backup_json(Path(str(res[0])))
        if raw is None:
            return {"ok": False, "error": err}
        risks = storage.inspect_backup_risks(raw)
        save_settings(raw)
        self._reload_settings_from_disk()
        return {"ok": True, "info": self.info(), "app_risks": risks}

    def _reload_settings_from_disk(self) -> None:
        from app import storage, user_commands
        from app.hotkey import normalize_hotkey

        s = load_settings()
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
            self.live.set_mode(self._mode)
        self._hotkey = normalize_hotkey(s.get("hotkey"))
        hk = self._win.get("hotkey")
        if hk is not None:
            hk.set_hotkey(self._hotkey)
        self._beep = bool(s.get("beep", True))
        self._hotwords = str(s.get("hotwords") or "").strip()
        self.live.set_hotwords(self._hotwords)
        with self._cmds_lock:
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
        save_settings({"mic": self._mic})
        print(f"[audio] الميكروفون ← {self._mic or 'الافتراضي'}", flush=True)
        return True

    def export_history(self) -> str | None:
        if not self._history:
            return "خطأ: السجل فارغ."
        lines = [f"[{it.get('time', '')}] {it.get('text', '')}" for it in self._history]
        return self.save_text("\n".join(lines))

    def set_user_commands(self, text: str) -> bool:
        from app import user_commands

        with self._cmds_lock:
            self._user_cmds_raw = (text or "").strip()
            self._user_cmds = user_commands.parse_user_commands(self._user_cmds_raw)
        save_settings({"user_commands": self._user_cmds_raw})
        print(f"[user-cmd] أوامر خاصة محفوظة: {len(self._user_cmds)}", flush=True)
        return True

    def add_quick_command(
        self, phrase: str, kind: str, value: str, scope: str = ""
    ) -> dict[str, Any]:
        from app import user_commands

        p = (phrase or "").strip()
        if not p:
            return {"ok": False, "error": "اكتب الجملة اللي هتقولها أولًا."}
        action, err = user_commands.build_command_action(kind, value)
        if action is None:
            return {"ok": False, "error": err}
        with self._cmds_lock:
            self._user_cmds_raw = user_commands.append_command_line(
                self._user_cmds_raw, p, action, scope=scope
            )
            self._user_cmds = user_commands.parse_user_commands(self._user_cmds_raw)
            raw = self._user_cmds_raw
        save_settings({"user_commands": raw})
        print(f"[user-cmd] أُضيف أمر جديد: {p!r} ← {action!r}", flush=True)
        return {
            "ok": True,
            "user_commands": raw,
            "entries": user_commands.list_command_entries(raw),
        }

    def remove_quick_command(self, line_index: int) -> dict[str, Any]:
        from app import user_commands

        with self._cmds_lock:
            self._user_cmds_raw = user_commands.remove_command_line(
                self._user_cmds_raw, int(line_index)
            )
            self._user_cmds = user_commands.parse_user_commands(self._user_cmds_raw)
            raw = self._user_cmds_raw
        save_settings({"user_commands": raw})
        return {
            "ok": True,
            "user_commands": raw,
            "entries": user_commands.list_command_entries(raw),
        }

    def set_snippets(self, text: str) -> bool:
        from app import storage

        with self._cmds_lock:
            self._snippets_raw = (text or "").strip()
            self._snippets = storage.parse_snippets(self._snippets_raw)
        save_settings({"snippets": self._snippets_raw})
        print(f"[ctx] اختصارات نصية محفوظة: {len(self._snippets)}", flush=True)
        return True

    def get_history(self) -> list[dict[str, str]]:
        return list(self._history)

    def clear_history(self) -> bool:
        from app import storage

        self._history = []
        storage.save_history(data_dir(), [])
        return True

    def _record_history(self, text: str) -> None:
        from app import storage

        clean = (text or "").strip()
        if not clean:
            return
        entry = {"time": time.strftime("%H:%M"), "text": clean}
        self._history.insert(0, entry)
        self._history = self._history[:storage.HISTORY_LIMIT]
        storage.save_history(data_dir(), self._history)

    def set_speed(self, speed: str) -> bool:
        if speed in _SPEED_TO_LOW_CPU:
            self._speed = speed
            self.live.set_speed(speed)
            save_settings({"speed": speed})
            print(f"[vk] وضع السرعة ← {speed}", flush=True)
            return True
        return False

    def set_hotkey(self, hotkey: str) -> dict[str, Any]:
        from app.hotkey import hotkey_label, normalize_hotkey

        hk = normalize_hotkey(hotkey)
        self._hotkey = hk
        save_settings({"hotkey": hk})
        listener = self._win.get("hotkey")
        ok = True
        if listener is not None:
            ok = bool(listener.set_hotkey(hk))
        print(f"[hotkey] اختيار: {hotkey_label(hk)} ({'✓' if ok else '✗'})", flush=True)
        return {"ok": ok, "hotkey": hk, "label": hotkey_label(hk)}

    def set_beep(self, enabled: bool) -> bool:
        self._beep = bool(enabled)
        save_settings({"beep": self._beep})
        return self._beep

    def test_beep(self) -> bool:
        from app import system_actions

        system_actions.play_chime(True)
        return True

    def open_app_folder(self) -> bool:
        folder = str(data_dir())
        try:
            if sys.platform.startswith("win"):
                os.startfile(folder)  # noqa: S606
                return True
            return False
        except Exception:  # noqa: BLE001
            return False

    def reformat_text(self, text: str, style: str = "clean") -> str:
        from app import spacing

        return spacing.reformat_text(
            text or "",
            style if style in ("clean", "paragraph", "single_line") else "clean",
        )

    def set_hotwords(self, text: str) -> bool:
        clean = (text or "").strip()
        self._hotwords = clean
        self.live.set_hotwords(clean)
        save_settings({"hotwords": clean})
        parts = clean.replace("،", "\n").replace(",", "\n").splitlines()
        count = sum(1 for p in parts if p.strip())
        print(f"[ctx] كلمات خاصة محفوظة: {count}", flush=True)
        return True

    # ------------------------------ الملفات ---------------------------- #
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
        except Exception:  # noqa: BLE001
            res = None
        if not res:
            return None
        return str(res[0])

    def _set_state(self, **kw: Any) -> None:
        with self._state_lock:
            self._state = dict(kw)

    def _update_progress(self, p: float) -> None:
        with self._state_lock:
            self._state["progress"] = round(p, 3)

    def transcribe(self, path: str, lang: str = "ar") -> dict[str, Any]:
        if lang not in LANG_MODELS:
            return {"ok": False, "error": f"لغة غير مدعومة: {lang}"}
        if not self._job_lock.acquire(blocking=False):
            return {"ok": False, "error": "هناك عملية تفريغ تعمل بالفعل."}
        self._cancel.clear()
        threading.Thread(
            target=self._transcribe_worker, args=(path, lang), daemon=True, name="mumli-file-asr"
        ).start()
        return {"ok": True}

    def cancel(self) -> bool:
        self._cancel.set()
        return True

    def _transcribe_worker(self, path: str, lang: str) -> None:
        from app.asr import join_words, resolve_langs
        from app.audio import audio_duration_seconds, iter_audio_chunks

        try:
            self._set_state(
                phase="decoding", progress=0.0, text="", error=None, file=path
            )
            duration = audio_duration_seconds(path)
            self._set_state(
                phase="transcribing",
                progress=0.0,
                text="",
                error=None,
                file=path,
                duration=round(duration, 1),
            )
            engine = self.engines.get(lang)
            last = {"p": -1.0}

            def on_progress(p: float) -> None:
                if self._cancel.is_set():
                    raise JobCancelled()
                if p - last["p"] >= 0.02 or p >= 1.0:
                    last["p"] = p
                    self._update_progress(p)

            segments = engine.transcribe_stream_segments(
                iter_audio_chunks(path, chunk_seconds=5.0),
                total_seconds=duration,
                langs=resolve_langs(lang, self._dialect),
                progress=on_progress,
                hotwords=self._hotwords or None,
            )
            self._last_segments = segments
            text = join_words(seg.get("text", "") for seg in segments)
            self._set_state(
                phase="done",
                progress=1.0,
                text=text,
                error=None,
                file=path,
                duration=round(duration, 1),
                has_srt=bool(segments),
            )
        except JobCancelled:
            self._set_state(phase="idle", progress=0.0, text="", error=None)
        except Exception as ex:  # noqa: BLE001
            self._set_state(phase="error", progress=0.0, text="", error=str(ex), file=path)
        finally:
            self._job_lock.release()

    def state(self) -> dict[str, Any]:
        with self._state_lock:
            return dict(self._state)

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
        self._typed_text = ""
        self._typed = 0
        return self.live.clear()

    # ------------------- أيقونة الـ tray: إملاء متواصل ------------------ #
    def vk_toggle(self) -> dict[str, Any]:
        with self._toggle_lock:
            if self.live.active:
                return self.vk_paste()
            return self.vk_begin()

    def _capture_target(self) -> Any:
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
        from app import focus

        target = self._capture_target()
        self._fg = target
        self._typed = 0
        self._typed_text = ""
        self._sleeping = False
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

        lang = "en" if self._mode == "code" else self.current_lang
        st = self.live_start(lang)
        if st.get("error") or not st.get("active"):
            self._fg = None
            self._vk_error = st.get("error") or "تعذّر بدء الإملاء"
            print(f"[vk] بدء فاشل: {self._vk_error}", flush=True)
            self._tray_notify("تعذّر بدء الإملاء", str(self._vk_error), kind=3)
            return st

        if self._beep:
            from app import system_actions

            system_actions.play_chime(True)
        self._tray_recording(True)
        self._tray_notify(
            "بدأ الإملاء",
            "تكلّم الآن… نقر يسار على أيقونة الـ tray للإيقاف",
        )

        if target:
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
        if not self._deferred:
            return
        now = time.time()
        pending, self._deferred = self._deferred, []
        for t0, text in pending:
            if now - t0 > 3.0:
                print("[vk] أُلغي نص — تعذّر الوصول لهدفه:", text[:40], flush=True)
                self._tray_notify(
                    "تعذّرت الكتابة في الهدف",
                    "فقد التركيز — تأكد من فتح البرنامج المستهدف ثم أعد الكلام",
                    kind=2,
                )
                continue
            self._write(text, focus, insert, allow_defer=False)

    def _check_lag(self) -> None:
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
        t = self._cmd_timer
        if t is not None:
            t.cancel()
            self._cmd_timer = None
            if self._cmd_show:
                print("[cmd] أُلغي الأمر المعلّق قبل التنفيذ", flush=True)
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
        from app import router

        router.dispatch_command(self, text, dest)

    def _cancel_pending_command_timer_only(self) -> None:
        t = self._cmd_timer
        if t is not None:
            t.cancel()
            self._cmd_timer = None
        self._cmd_run = None

    def _arm_pending(self, show: str, run: Any) -> None:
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
        with self._write_lock:
            if self._discard_writes:
                print("[vk] مُلغى — أُهمل النص:", text[:40], flush=True)
                return
            fg = focus.get_foreground()
            dest = fg
            if not fg or focus.is_own(fg, OWN_TITLES):
                if self._fg and not focus.exists(self._fg):
                    print(f"[vk] الهدف {self._fg!r} أُغلق — تحرير الهدف", flush=True)
                    self._fg = None
                dest = self._fg
                if not dest:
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
                self._command(text, dest)
                return
            if self._mode == "code":
                self._code_write(text, dest, focus, insert)
                return
            if self._mode == "dictate":
                self._dictate_write(text, dest, insert)
                return
            self._write_text(text, dest, insert)

    def _write_text(self, text: str, dest: Any, insert: Any) -> None:
        from app import storage

        with self._cmds_lock:
            autofix = self._autofix
        out = storage.apply_replacements(text, autofix) if autofix else text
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
        from app import router

        router.dispatch_code(self, text, dest, insert)

    def _dictate_write(self, text: str, dest: Any, insert: Any) -> None:
        from app import router

        router.dispatch_dictate(self, text, dest, insert)

    def _run_symbol(self, actions: list[str], dest: Any, insert: Any) -> None:
        from app import commands

        with self._write_lock:
            if self._discard_writes:
                return
            for act in actions:
                if act.startswith("@"):
                    commands.execute([act])
                    if act == "@space":
                        self._spacer.note_space()
                        self._typed += 1
                        self._typed_text += " "
                        self._last_written_len = 1
                    elif act == "@enter":
                        self._spacer.note_newline()
                else:
                    self._write_text(act, dest, insert)
            if any(x.startswith("@") for x in actions):
                keys = [x for x in actions if x.startswith("@")]
                self._last_action = lambda a=keys: commands.execute(a)
        print(f"[cmd] تنفيذ رمز: {' '.join(actions)!r}", flush=True)

    def _run_meta(self, kind: str, value: str) -> None:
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
        from app import focus, insert

        self._cancel_pending_command()
        if discard_trailing:
            self._discard_writes = True
        st = self.live.stop()
        self._stop_writer()
        if discard_trailing:
            self.live.drain_new_chunks()
            self._deferred = []
        else:
            for chunk in self.live.drain_new_chunks():
                self._write(chunk, focus, insert)
            self._flush_deferred(focus, insert)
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
        if self._mode != "dictate":
            return
        if self._modes_used - {"dictate"}:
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
                "الجشِع أثناء الكلام أقل دقة",
                flush=True,
            )

    def vk_cancel(self) -> dict[str, Any]:
        self._cancel_pending_command()
        self._grid.hide()
        self._discard_writes = True
        st = self.live.stop()
        self._stop_writer()
        self.live.drain_new_text()
        self._deferred = []
        self._fg = None
        self._tray_recording(False)
        print("[vk] إلغاء الإملاء", flush=True)
        return st

    def vk_state(self) -> dict[str, Any]:
        st = self.live.state()
        st["typed"] = self._typed
        st["has_target"] = self._fg is not None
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
        st["speed"] = self._speed
        now = time.time()
        st["cmd"] = self._cmd_show if (self._cmd_show and now < self._cmd_until) else ""
        st["pending"] = bool(self._cmd_timer is not None)
        st["warn"] = self._live_warning()
        return st

    def set_mode(self, mode: str) -> dict[str, Any]:
        if mode in ("dictate", "command", "code") and mode != self._mode:
            self._mode = mode
            self.live.set_mode(mode)
            self._cmd_buf = ""
            self._cancel_pending_command()
            save_settings({"mode": mode})
            if self.live.active:
                self.live.switch_lang_async("en" if mode == "code" else self.current_lang)
            self._modes_used.add(mode)
            label = {"code": "⌨️ كود", "command": "🎛️ أوامر"}.get(mode, "✍️ إملاء")
            print(f"[vk] الوضع: {label}", flush=True)
            tray = self._win.get("tray")
            if tray is not None:
                tray.set_mode(mode)
        return self.vk_state()

    def vk_first_run(self) -> bool:
        if load_settings().get("seen"):
            return False
        save_settings({"seen": True})
        return True

    def vk_reset_first_run(self) -> bool:
        save_settings({"seen": True})
        self._tray_notify(
            "مرحبًا بك في مُملي",
            "نقر يسار على أيقونة الـ tray يبدأ الإملاء · يمينًا للقائمة",
        )
        return True

    # ------------------------- أيقونة الـ tray ------------------------- #
    def _tray_recording(self, on: bool) -> None:
        tray = self._win.get("tray")
        if tray is not None:
            try:
                tray.set_recording(on)
            except Exception:  # noqa: BLE001
                pass

    def _tray_notify(self, title: str, msg: str, kind: int = 1) -> None:
        tray = self._win.get("tray")
        if tray is not None:
            try:
                tray.notify(title, msg, kind)
            except Exception:  # noqa: BLE001
                pass

    def _live_warning(self) -> str:
        if not self.live.active:
            return ""
        bits = []
        if self.live.lag > 2.0:
            bits.append(f"تأخر {self.live.lag:.1f}s — تكلّم أبطأ")
        if self.live.dropped:
            bits.append(f"فقد {self.live.dropped} عيّنة صوت")
        if self.live.switching:
            bits.append("جارٍ تبديل اللغة…")
        return " · ".join(bits)

    # --------------------------- نسخ وحفظ ------------------------------ #
    def copy_text(self, text: str) -> bool:
        try:
            import pyperclip

            pyperclip.copy(text)
            return True
        except Exception:  # noqa: BLE001
            return False

    def _save_dialog(self, filename: str, file_type: str, content: str, ext: str) -> str | None:
        import webview

        win = self._win.get("window")
        if win is None:
            return None
        try:
            res = win.create_file_dialog(
                webview.SAVE_DIALOG,
                save_filename=filename,
                file_types=(file_type,),
            )
        except Exception:  # noqa: BLE001
            return None
        if not res:
            return None
        target = Path(str(res[0]))
        if target.suffix.lower() != ext:
            target = target.with_suffix(ext)
        try:
            target.write_text(content, encoding="utf-8")
            return str(target)
        except Exception as ex:  # noqa: BLE001
            return f"خطأ: {ex}"

    def save_text(self, text: str) -> str | None:
        return self._save_dialog("مُملي-نص.txt", "ملف نصي (*.txt)", text, ".txt")

    def save_vtt(self) -> str | None:
        if not self._last_segments:
            return "خطأ: لا توجد مقاطع مؤقّتة لحفظها."
        from app.asr import segments_to_vtt

        return self._save_dialog(
            "مُملي-ترجمة.vtt",
            "ملف ترجمة ويب (*.vtt)",
            segments_to_vtt(self._last_segments),
            ".vtt",
        )

    def save_srt(self) -> str | None:
        if not self._last_segments:
            return "خطأ: لا توجد مقاطع مؤقّتة لحفظها."
        from app.asr import segments_to_srt

        return self._save_dialog(
            "مُملي-ترجمة.srt",
            "ملف ترجمة (*.srt)",
            segments_to_srt(self._last_segments),
            ".srt",
        )

    def shutdown(self) -> None:
        if self._shutdown_done:
            return
        self._shutdown_done = True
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
        self._win["quitting"] = True
        tray = self._win.get("tray")
        if tray is not None:
            try:
                tray.stop()
            except Exception:  # noqa: BLE001
                pass
        win = self._win.get("window")
        if win is not None:
            win.destroy()
