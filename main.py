#!/usr/bin/env python3
"""مُملي للكمبيوتر — نقطة الدخول الرئيسية (تفريغ صوتي وإملاء دون إنترنت).

التشغيل:
    python main.py                    # تشغيل الواجهة
    python main.py --transcribe FILE  # تفريغ بدون واجهة (سطر أوامر)
    python main.py --selftest         # فحص ذاتي بلا واجهة
"""

from __future__ import annotations

import argparse
import os
import sys
import threading
import time
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from app.api import Api
from app.cli import (
    acquire_single_instance,
    ensure_stdio,
    focus_existing_instance,
    release_single_instance,
    run_cli,
)
from app.config import (
    AR_DIALECTS,
    LANG_LABELS,
    LANG_MODELS,
    MAIN_TITLE,
    OWN_TITLES,
    SAMPLE_RATE,
    VERSION,
    base_dir,
    data_dir,
    lib_name,
    resource_dir,
)
from app.engine_cache import (
    EngineCache,
    _boot,
    _simd_info,
    default_low_cpu,
    default_threads,
)
from app.live import LiveDictation

__all__ = [
    "Api",
    "AR_DIALECTS",
    "EngineCache",
    "LANG_LABELS",
    "LANG_MODELS",
    "LiveDictation",
    "MAIN_TITLE",
    "OWN_TITLES",
    "SAMPLE_RATE",
    "VERSION",
    "base_dir",
    "data_dir",
    "default_low_cpu",
    "default_threads",
    "resource_dir",
    "run_cli",
    "run_gui",
    "main",
]


def run_gui(
    models_dir: Path,
    lib_path: Path | None,
    autotest: str | None = None,
    autotest_live: str | None = None,
    autotest_vk: str | None = None,
    autotest_focus: str | None = None,
) -> int:
    _boot("دخول run_gui")
    from app import system_actions

    print(
        f"[sys] الإصدار: {VERSION} | المعالج: {os.cpu_count()} منطقي | "
        f"خيوط المحرّك: {default_threads()} | "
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

    if sys.platform.startswith("win"):
        from app.hotkey import GlobalHotkey

        hk = GlobalHotkey(on_trigger=api.vk_toggle, hotkey=api._hotkey)
        holder["hotkey"] = hk
        hk.start()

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
        MAIN_TITLE,
        url=ui.as_uri(),
        js_api=api,
        width=1020,
        height=720,
        min_size=(720, 520),
        background_color="#0f1115",
        text_select=True,
    )
    holder["window"] = window
    _boot("نافذة الواجهة أُنشئت (WebView2 يبدأ تحميلها)")

    def _on_closing(*_a: Any) -> Any:
        if holder.get("quitting"):
            return None
        try:
            window.hide()
        except Exception as ex:  # noqa: BLE001
            print(f"[ui] فشل إخفاء النافذة: {ex}", flush=True)
        return False

    window.events.closing += _on_closing
    window.events.before_load += lambda *_a: _boot("بدأ تحميل الصفحة (عملية WebView2 جاهزة)")

    def _on_loaded(*_a: Any) -> None:
        _boot("الواجهة حُمِّلت (WebView2 جاهز)")

        def _preload() -> None:
            try:
                api.engines.get(api.current_lang)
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

    if autotest:
        import json as _json

        def _auto(_ev=None) -> None:
            def _later() -> None:
                time.sleep(1.5)
                js = f"startTranscription({_json.dumps(str(autotest))})"
                print(f"[autotest] evaluating: {js}", flush=True)
                try:
                    window.evaluate_js(js)
                except Exception as ex:  # noqa: BLE001
                    print(f"[autotest] evaluate_js FAILED: {ex!r}", flush=True)

            threading.Thread(target=_later, daemon=True).start()

        window.events.loaded += _auto

    if autotest_live:
        def _auto_live(_ev=None) -> None:
            def _later() -> None:
                from app.audio import load_audio

                time.sleep(1.5)
                api._sim_audio = load_audio(autotest_live)
                js = (
                    'document.querySelector(\'.tabs button[data-tab="live"]\').click();'
                    "toggleLive();"
                )
                try:
                    window.evaluate_js(js)
                except Exception as ex:  # noqa: BLE001
                    print(f"[autotest-live] FAILED: {ex!r}", flush=True)
                    return
                time.sleep(api._sim_audio.size / SAMPLE_RATE + 2.0)
                try:
                    window.evaluate_js("toggleLive()")
                except Exception as ex:  # noqa: BLE001
                    print(f"[autotest-live] auto-stop FAILED: {ex!r}", flush=True)

            threading.Thread(target=_later, daemon=True).start()

        window.events.loaded += _auto_live

    if autotest_vk:
        def _auto_vk(_ev=None) -> None:
            def _later() -> None:
                from app.audio import load_audio

                time.sleep(2.0)
                api._sim_audio = load_audio(autotest_vk)
                if autotest_focus:
                    from app import focus as _focus

                    _focus.activate_by_name(autotest_focus)
                    time.sleep(0.8)
                print("[autotest-vk] begin", flush=True)
                api.vk_toggle()
                time.sleep(api._sim_audio.size / SAMPLE_RATE + 1.5)
                print("[autotest-vk] stop+paste", flush=True)
                api.vk_toggle()

            threading.Thread(target=_later, daemon=True).start()

        window.events.loaded += _auto_vk

    _boot("دخول حلقة pywebview")
    try:
        webview.start(
            debug=bool(os.environ.get("MUMLI_DEBUG")),
            private_mode=False,
            storage_path=str(data_dir() / "webview_profile"),
        )
    finally:
        api.shutdown()
    return 0


def main(argv: list[str] | None = None) -> int:
    ensure_stdio()
    _boot("وحدات الأساس جاهزة — numpy والمحرّك وPyAV مؤجّلة")
    parser = argparse.ArgumentParser(description="مُملي للكمبيوتر")
    parser.add_argument("--transcribe", metavar="FILE", help="تفريغ ملف بدون واجهة")
    parser.add_argument(
        "--max-seconds", type=float, default=None, metavar="N",
        help="التفريغ أول N ثانية فقط من الملف (لقياس الأداء سريعًا)",
    )
    parser.add_argument("--lang", default="ar", choices=sorted(LANG_MODELS))
    parser.add_argument("--models", type=Path, default=None, help="مجلد النماذج")
    parser.add_argument("--lib", type=Path, default=None, help="مسار مكتبة المحرّك")
    parser.add_argument("--autotest", metavar="FILE", help="(اختبار) تفريغ تلقائي للملف")
    parser.add_argument("--autotest-live", metavar="FILE", help="(اختبار) محاكاة إملاء مباشر")
    parser.add_argument("--autotest-vk", metavar="FILE", help="(اختبار) محاكاة اختصار الإملاء")
    parser.add_argument("--autotest-focus", metavar="NAME", help="(اختبار) تفعيل نافذة قبل البدء")
    parser.add_argument(
        "--selftest", action="store_true",
        help="فحص ذاتي بلا واجهة → selftest-report.txt (0=سليم)",
    )
    args = parser.parse_args(argv)

    models_dir = args.models or (base_dir() / "models")
    if not (models_dir / "ar.tzf").is_file():
        print(f"النماذج غير موجودة في: {models_dir}", file=sys.stderr)
        return 1
    lib_path = args.lib or (base_dir() / "engine" / lib_name())

    if args.selftest:
        from app.selftest import run_selftest

        return run_selftest(models_dir, lib_path)
    if args.transcribe:
        return run_cli(
            args.transcribe, args.lang, models_dir, lib_path, max_seconds=args.max_seconds
        )

    # منع تشغيل نسختين من الواجهة معًا (يحمي mumli.log والاختصار وأيقونة الـ tray)
    is_test = bool(args.autotest or args.autotest_live or args.autotest_vk)
    if not is_test and not acquire_single_instance():
        print("[sys] توجد نسخة أخرى من مُملي قيد التشغيل بالفعل — إظهارها والخروج.", flush=True)
        focus_existing_instance()
        return 0
    try:
        return run_gui(
            models_dir,
            lib_path,
            autotest=args.autotest,
            autotest_live=args.autotest_live,
            autotest_vk=args.autotest_vk,
            autotest_focus=args.autotest_focus,
        )
    finally:
        if not is_test:
            release_single_instance()


if __name__ == "__main__":
    raise SystemExit(main())
