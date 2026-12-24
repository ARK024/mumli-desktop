#!/usr/bin/env python3
"""الفحص الذاتي لمُملي — فحوصات بلا واجهة تُخرج تقريرًا واحدًا قابلًا للنسخ.

يعمل في النسختين بنفس الدالة:
    python -m app.selftest          # من المصدر (CI والتطوير)
    Mumli.exe --selftest            # النسخة المجمّعة على ويندوز

الناتج:
  * أسطر منظّمة على المخرجات (في النسخة المجمّعة تذهب إلى `mumli.log`)
  * ملف `selftest-report.txt` بجانب البرنامج — انسخه كاملًا وأرسله

الفحوصات الحرجة (فشلها = رمز خروج 1):
    الملفات · التفريغ · الأوامر · الإملاء الحي · بوابة تبديل اللغة البطيء
الفحوصات البيئية (معلومات/تحذير فقط، لا تؤثر على الرمز):
    البيئة · السجل التاريخي · استبعادات Defender
"""

from __future__ import annotations

import os
import platform
import re
import subprocess
import sys
import time
import traceback
from pathlib import Path
from typing import Any, Callable

# علامة تفصل محتوى هذا التشغيل عن السجل التاريخي عند مسح `mumli.log`
_MARK = "[selftest] === بداية الفحص الذاتي ==="

# عتبات الفحوصات الحيّة (مقيسة: نظيف=0.09ث · تبديل بطيء=0.17ث بعد الإصلاح)
_LAG_LIMIT = 8.0        # أقصى تأخر مقبول في جلسة مباشرة بلا تبديل
_SWITCH_LIMIT = 1.5     # حدّ التبديل الأدنى (أجهزة سريعة: أساس≈0.1ث)
_SWITCH_FACTOR = 2.5    # على جهاز بطيء: الحدّ =2.5× تأخره الأساسي المقيس
_SWITCH_SIM = 4.0       # محاكاة تحميل نموذج بطيء (ثوانٍ) — تقع خارج القفل بعد الإصلاح
_MIN_CHARS = 40         # أقل نص مُلتزم متوقع من العيّنة (المقيس 77 حرف)


def _fmt_size(n: int) -> str:
    return f"{n // 1024**2}MB" if n >= 1024**2 else f"{n // 1024}KB"


def _root() -> Path:
    """جذر الموارد: `_internal` في التغليف، أو مجلد المشروع في المصدر."""
    meipass = getattr(sys, "_MEIPASS", None)
    return Path(meipass) if meipass else Path(__file__).resolve().parents[1]


def _base_dir() -> Path:
    """بجانب الملف التنفيذي في النسخة المحمولة، أو جذر المشروع."""
    if getattr(sys, "frozen", False):
        return Path(sys.executable).resolve().parent
    return _root()


def _main_mod() -> Any:
    """وحدة `main` (EngineCache/LiveDictation): مستوردة في المصدر، أو
    `__main__` في النسخة المجمّعة حيث تكون `main` هي سكربت الإدخال."""
    try:
        import main

        return main
    except Exception:  # noqa: BLE001 — في التغليف لا يوجد ملف `main` قابل للاستيراد
        mod = sys.modules.get("__main__")
        if mod is not None and hasattr(mod, "EngineCache"):
            return mod
        raise


class _Report:
    """يجمع أسطر التقرير ويعدّ الحالات: ✓ مقبول · ⚠ ملاحظة · ✗ فشل حرج · ℹ معلومة."""

    def __init__(self) -> None:
        self.lines: list[str] = []
        self.ok = 0
        self.warn = 0
        self.fail = 0

    def add(self, status: str, name: str, detail: str = "") -> None:
        line = f"{status} {name}" + (f" — {detail}" if detail else "")
        self.lines.append(line)
        print(line, flush=True)
        if status == "✓":
            self.ok += 1
        elif status == "⚠":
            self.warn += 1
        elif status == "✗":
            self.fail += 1


# --------------------------------------------------------------------- #
#  الفحوصات
# --------------------------------------------------------------------- #
def _check_env(rep: _Report) -> None:
    ram = _ram_gb()
    rep.add(
        "ℹ",
        "البيئة",
        f"{platform.platform()} | {platform.processor() or '?'} | "
        f"{os.cpu_count()} منطقية | "
        f"{f'{ram:.1f}GB' if ram else 'RAM ?'} | Python {platform.python_version()}",
    )


def _ram_gb() -> float | None:
    try:
        if sys.platform.startswith("win"):
            import ctypes

            class _Mem(ctypes.Structure):
                _fields_ = [
                    ("dwLength", ctypes.c_ulong),
                    ("dwMemoryLoad", ctypes.c_ulong),
                    ("ullTotalPhys", ctypes.c_ulonglong),
                    ("ullAvailPhys", ctypes.c_ulonglong),
                    ("ullTotalPageFile", ctypes.c_ulonglong),
                    ("ullAvailPageFile", ctypes.c_ulonglong),
                    ("ullTotalVirtual", ctypes.c_ulonglong),
                    ("ullAvailVirtual", ctypes.c_ulonglong),
                    ("ullAvailExtendedVirtual", ctypes.c_ulonglong),
                ]

            m = _Mem()
            m.dwLength = ctypes.sizeof(_Mem)
            if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(m)):  # noqa: SL001
                return m.ullTotalPhys / 1024**3
            return None
        for line in Path("/proc/meminfo").read_text().splitlines():
            if line.startswith("MemTotal:"):
                return int(line.split()[1]) / 1024**2
    except Exception:  # noqa: BLE001
        return None
    return None


def _check_files(rep: _Report, models_dir: Path, lib_path: Path | None) -> None:
    need = ["ar.tzf", "en-ru-uk.tzf", "silero_vad.onnx", "tinypar.tpar"]
    missing = [n for n in need if not (models_dir / n).is_file()]
    sizes = [
        f"{n}={_fmt_size((models_dir / n).stat().st_size)}"
        for n in need
        if (models_dir / n).is_file()
    ]
    if lib_path is not None and lib_path.is_file():
        sizes.append(f"{lib_path.name}={_fmt_size(lib_path.stat().st_size)}")
    elif lib_path is not None:
        missing.append(lib_path.name)
    if missing:
        rep.add("✗", "الملفات", f"مفقود: {', '.join(missing)} | موجود: {', '.join(sizes)}")
    else:
        rep.add("✓", "الملفات", " · ".join(sizes))


def _find_sample(root: Path, base: Path) -> Path | None:
    for cand in (root / "tests" / "sample_ar.mp3", base / "tests" / "sample_ar.mp3"):
        if cand.is_file():
            return cand
    return None


def _check_transcribe(
    rep: _Report, cache: Any, sample: Path | None, low_cpu: int
) -> None:
    if sample is None:
        rep.add("✗", "التفريغ", "عيّنة tests/sample_ar.mp3 غير موجودة (تعُدّ التغليف ناقصًا)")
        return
    from app.audio import load_audio

    from app.asr import resolve_langs

    pcm = load_audio(sample)
    dur = pcm.size / 16000.0
    eng = cache.get("ar")  # warm=True: يُشغّل التسخين أيضًا ويثبت مساره
    t0 = time.perf_counter()
    text = eng.transcribe(pcm, langs=resolve_langs("ar"))
    dt = time.perf_counter() - t0
    ok = text.startswith("مرحبا")
    status = "✓" if ok else "✗"
    rep.add(
        status,
        "التفريغ",
        f"{dur:.1f}ث صوت في {dt:.1f}ث (RTF {dt / dur:.2f}) | low_cpu={low_cpu} | "
        f"«{text[:48]}»" + ("" if ok else " | لا يبدأ بـ«مرحبا»!"),
    )


def _check_commands(rep: _Report) -> None:
    from app import commands

    def meta(h: str, mode: str) -> tuple[str, str, str] | None:
        return commands.match_meta(h, mode)

    def kind_of(h: str, mode: str) -> str:
        return (meta(h, mode) or ("", "", ""))[1]

    def kv_of(h: str, mode: str) -> tuple[str, str]:
        return (meta(h, mode) or ("", "", ""))[1:3]

    cases: list[tuple[str, Callable[[], bool]]] = [
        ("أمر: «تمام انسخ» يُطابَق", lambda: commands.match("تمام انسخ", "command") is not None),
        ("حارس F5: «حدد» لا تُطابَق (كانت تُطابَق «حدث»)",
         lambda: commands.match("حدد", "command") is None),
        ("أمر: «حدث» → تحديث F5 مشروع", lambda: commands.match("حدث", "command") is not None),
        ("رمز: «يساوي» → =", lambda: (commands.match_symbol("يساوي") or ("", []))[1] == ["="]),
        (
            "رمز: «المبلغ يساوي مئة» جملة لا رمز",
            lambda: commands.match_symbol("المبلغ يساوي مئة") is None,
        ),
        ("نظام: «إيقاف» في الإملاء = توقف",
         lambda: kind_of("إيقاف.", "dictate") == "stop"),
        ("نظام: «الإنجليزية» في الإملاء = لغة en",
         lambda: kv_of("الإنجليزية.", "dictate") == ("lang", "en")),
        ("نظام: «وضع الأوامر» في الإملاء = وضع",
         lambda: kv_of("وضع الأوامر.", "dictate") == ("mode", "command")),
        ("كود: «save» تامة فقط", lambda: commands.match("save", "code") is not None),
        ("كود: «x = run save» ليست أمرًا", lambda: commands.match("x = run save", "code") is None),
    ]
    failed = [name for name, fn in cases if not _safe(fn)]
    if failed:
        bad = ", ".join(failed)
        rep.add("✗", "الأوامر", f"{len(cases) - len(failed)}/{len(cases)} — فشل: {bad}")
    else:
        ok = f"{len(cases)}/{len(cases)} مطابقات (أوامر · رموز · نظام · كود · حارس F5)"
        rep.add("✓", "الأوامر", ok)


def _safe(fn: Callable[[], bool]) -> bool:
    try:
        return bool(fn())
    except Exception:  # noqa: BLE001 — أي استثناء = حالة فشل
        return False


def _check_live(rep: _Report, cache: Any, sample: Path | None) -> float:
    """جلسة مباشرة نظيفة: صوت كامل بلا تبديل — النص والتأخير والمهجور.

    يُرجع تأخر الجهاز الأساسي (لحساب حدّ بوابة التبديل عليه).
    """
    if sample is None:
        rep.add("✗", "الإملاء الحي", "العيّنة مفقودة — الفحص متخطّى")
        return 0.0
    from app.audio import load_audio

    pcm = load_audio(sample)
    mod = _main_mod()
    ld = mod.LiveDictation(cache)
    ld.start_simulated("ar", pcm)
    time.sleep(pcm.size / 16000.0 + 2.5)
    st = ld.stop()
    committed = st.get("committed") or ""
    problems = []
    if st.get("dropped"):
        problems.append(f"مهجور={st['dropped']}")
    if float(st.get("max_lag") or 0) >= _LAG_LIMIT:
        problems.append(f"تأخر={st['max_lag']}s≥{_LAG_LIMIT}")
    if "مرحبا" not in committed or len(committed) < _MIN_CHARS:
        problems.append(f"نص={len(committed)} حرف («{committed[:30]}»)")
    detail = (
        f"تأخر أقصى={st.get('max_lag')}s | مهجور={st.get('dropped')} | "
        f"{len(committed)} حرف | «{committed[:36]}»"
    )
    if problems:
        detail += f" | ❌ {', '.join(problems)}"
    rep.add("✗" if problems else "✓", "الإملاء الحي", detail)
    return float(st.get("max_lag") or 0.0)


def _check_switch(rep: _Report, cache: Any, sample: Path | None, baseline: float) -> None:
    """بوابة انحدار تبديل اللغة: تحميل نموذج بطيء يجب ألّا يُوقف الصوت.

    قبل الإصلاح كان التحميل داخل قفل المعالجة → تأخر = زمن التحميل كاملًا
    وعيّنات مهجورة. بعد الإصلاح: التحميل خارج القفل فيبقى التأخر عند أساس
    الجهاز. التحميل الفعلي يقع **مسبقًا** هنا (كما تفعل الواجهة عند الإقلاع
    في بناء 7) — تُحاكى حالة أسوأ: تبديل يطول 4ث. الحدّ تكيّفي:
    `max(1.5ث, 2.5× الأساس المقيس)` — فلا يُفشل جهازًا بطيء سليم، ولا يمرّر
    تراجعًا (القفل يمسك النوم كله → تأخر ≥4ث).
    """
    if sample is None:
        rep.add("✗", "تبديل اللغة", "العيّنة مفقودة — الفحص متخطّى")
        return
    from app.audio import load_audio

    pcm = load_audio(sample)
    dur = pcm.size / 16000.0
    mod = _main_mod()
    cache.get("en")  # تحميل مسبق + تسخين — كما تفعل الواجهة عند الإقلاع
    limit = max(_SWITCH_LIMIT, baseline * _SWITCH_FACTOR)
    orig = cache.get

    def slow_get(lang: str) -> Any:
        if lang == "en":
            time.sleep(_SWITCH_SIM)  # حالة أسوأ: تبديل بطيء أثناء الكلام
        return orig(lang)

    cache.get = slow_get  # type: ignore[method-assign]
    try:
        ld = mod.LiveDictation(cache)
        ld.start_simulated("ar", pcm)
        time.sleep(3.0)  # دخول في الكلام قبل التبديل
        t0 = time.perf_counter()
        ok = ld.switch_lang("en")
        dt = time.perf_counter() - t0
        # انتظار يغطي الصوت المتبقي + زمن المحاكاة الطويل
        time.sleep(max(0.0, dur - 3.0) + 2.5)
        st = ld.stop()
    finally:
        cache.get = orig  # type: ignore[method-assign]
    problems = []
    if not ok:
        problems.append("التبديل رُفض")
    if st.get("dropped"):
        problems.append(f"مهجور={st['dropped']}")
    if float(st.get("max_lag") or 0) >= limit:
        problems.append(f"تأخر={st['max_lag']}s≥{limit:.1f}")
    detail = (
        f"زمن التبديل={dt:.2f}ث (منها{_SWITCH_SIM:.0f} محاكاة — التحميل مسبق) | "
        f"الحد={limit:.1f}s | تأخر أقصى={st.get('max_lag')}s | "
        f"مهجور={st.get('dropped')}"
    )
    if problems:
        detail += f" | ❌ {', '.join(problems)}"
    rep.add("✗" if problems else "✓", "تبديل اللغة (بوابة بطيء)", detail)


# --------------------------------------------------------------------- #
#  فحوصات بيئية — معلومات فقط لا تُغيّر رمز الخروج
# --------------------------------------------------------------------- #
def _scan_log(rep: _Report, base: Path) -> None:
    """مسح السجل التاريخي: WebView2 · تأخّرات · استبدال · أخطاء."""
    chunks: list[str] = []
    for name in ("mumli.log", "mumli.log.old"):
        p = base / name
        if p.is_file():
            try:
                text = p.read_text(encoding="utf-8", errors="replace")
            except OSError:
                continue
            # محتوى هذا التشغيل فقط يُستبعد (قد يتضمّن أسطر الفحص الذاتي)
            chunks.append(text.split(_MARK)[0] if _MARK in text else text)
    text = "\n".join(chunks)
    if not text.strip():
        rep.add("ℹ", "السجل", "لا سجل بعد (mumli.log) — يُملأ أول تشغيل للواجهة")
        return

    # أزواج تحميل WebView2: «بدأ تحميل الصفحة» ← «الواجهة حُمِّلت»
    # الصيغة `+{x:5.2f}s` تضع مساحة للأرقام الصغيرة (`+ 0.38s` بلا مسافة ≥10)
    boots = [
        (float(m.group(1)), m.group(2))
        for m in re.finditer(r"\[boot\] \+ ?([\d.]+)s ([^|\n]+)", text)
    ]
    loads: list[float] = []
    for i, (t0, label) in enumerate(boots):
        if "بدأ تحميل الصفحة" in label:
            for t1, label2 in boots[i + 1:]:
                if "الواجهة حُمِّلت" in label2:
                    loads.append(t1 - t0)
                    break
    if loads:
        worst = max(loads)
        status = "⚠" if worst > 30 else "✓"
        extra = " — استبعاد Defender غير مُفعّل؟" if worst > 30 else ""
        rep.add(status, "السجل: تحميل WebView2", f"أخطر={worst:.1f}ث (آخر={loads[-1]:.1f}ث){extra}")

    lags = [float(x) for x in re.findall(r"تأخر أقصى=([\d.]+)s", text)]
    if lags:
        worst = max(lags)
        rep.add(
            "⚠" if worst > 2 else "✓",
            "السجل: أعلى تأخر سابق",
            f"{worst:.2f}ث (آخر={lags[-1]:.2f}ث | {len(lags)} جلسة)",
        )
    drops = [int(x) for x in re.findall(r"عيّنات مهجورة=(\d+)", text)]
    if drops and max(drops):
        rep.add("⚠", "السجل: عيّنات مهجورة سابقًا", f"أعلى={max(drops)}")
    reps = [int(x) for x in re.findall(r"تطابق=(\d+)%", text)]
    if reps:
        rep.add("ℹ", "السجل: آخر استبدال (tinypar)", f"{reps[-1]}% (أدنى={min(reps)}%)")
    tb = text.count("Traceback")
    if tb:
        rep.add("⚠", "السجل: أخطاء", f"{tb} Traceback")


def _check_defender(rep: _Report) -> None:
    if not sys.platform.startswith("win"):
        rep.add("ℹ", "استبعادات Defender", "لا ينطبق (ويندوز فقط)")
        return
    try:
        out = subprocess.run(
            [
                "powershell", "-NoProfile", "-Command",
                "(Get-MpPreference).ExclusionProcess; (Get-MpPreference).ExclusionPath",
            ],
            capture_output=True, text=True, encoding="utf-8", errors="replace",
            timeout=25,
        )
        if out.returncode != 0:
            rep.add("⚠", "استبعادات Defender", "تعذّر القراءة (قد تحتاج صلاحيات مدير)")
            return
        excl = out.stdout.lower()
        proc_ok = "msedgewebview2" in excl
        path_ok = "edgewebview" in excl
        if proc_ok and path_ok:
            rep.add("✓", "استبعادات Defender", "msedgewebview2 + EdgeWebView مستبعدة")
        else:
            miss = [] if proc_ok else ["msedgewebview2.exe"]
            miss += [] if path_ok else ["EdgeWebView"]
            rep.add(
                "⚠",
                "استبعادات Defender",
                "غير مُفعّلة: "
                + " + ".join(miss)
                + " — شغّل كمسؤول: Add-MpPreference -ExclusionProcess "
                '"msedgewebview2.exe" ; Add-MpPreference -ExclusionPath '
                '"${env:ProgramFiles(x86)}\\Microsoft\\EdgeWebView"',
            )
    except Exception as ex:  # noqa: BLE001
        rep.add("⚠", "استبعادات Defender", f"تعذّر الفحص ({ex})")


# --------------------------------------------------------------------- #
#  المدخل
# --------------------------------------------------------------------- #
def run_selftest(
    models_dir: Path, lib_path: Path | None, report_path: Path | None = None
) -> int:
    """يُنفّذ كل الفحوصات ويعيد 0 إذا كانت الحرجة كلها سليمة."""
    rep = _Report()
    base = _base_dir()
    root = _root()
    report_path = report_path or (base / "selftest-report.txt")
    header = [
        "مُملي — الفحص الذاتي",
        f"التاريخ: {time.strftime('%Y-%m-%d %H:%M:%S')} | "
        f"مجمَّد={bool(getattr(sys, 'frozen', False))} | Python {platform.python_version()}",
        f"النماذج: {models_dir} | المحرّك: {lib_path}",
        _MARK,
    ]
    print(_MARK, flush=True)
    try:
        _check_env(rep)
        _check_files(rep, models_dir, lib_path)
        mod = _main_mod()
        cache = mod.EngineCache(models_dir, lib_path)  # warm=True: تسخين مضمون
        sample = _find_sample(root, base)
        _check_transcribe(rep, cache, sample, mod.default_low_cpu())
        _check_commands(rep)
        baseline = _check_live(rep, cache, sample)
        _check_switch(rep, cache, sample, baseline)
        _scan_log(rep, base)
        _check_defender(rep)
    except Exception:  # noqa: BLE001 — أي انهيار = فشل حرج مسجَّل
        rep.add("✗", "انهيار غير متوقع", traceback.format_exc(limit=3).strip().splitlines()[-1])

    summary = f"النتيجة: {rep.ok}✓ · {rep.warn}⚠ · {rep.fail}✗"
    verdict = "✅ الفحص الذاتي سليم" if rep.fail == 0 else "❌ الفحص الذاتي فيه فشل حرج"
    print(summary, flush=True)
    print(verdict, flush=True)
    body = header + rep.lines + ["", summary, verdict]
    if rep.fail:
        body += ["", "انسخ هذا الملف كاملًا وأرسله للتشخيص."]
    try:
        report_path.write_text("\n".join(body) + "\n", encoding="utf-8")
        print(f"[selftest] التقرير: {report_path}", flush=True)
    except OSError as ex:  # noqa: BLE001
        print(f"[selftest] تعذّر كتابة التقرير: {ex}", flush=True)
    return 0 if rep.fail == 0 else 1


def _lib_name() -> str:
    if sys.platform.startswith("win"):
        return "tinyasr.dll"
    if sys.platform == "darwin":
        return "libtinyasr.dylib"
    return "libtinyasr.so"


if __name__ == "__main__":
    # تشغيل من المصدر: python -m app.selftest [--models DIR] [--lib FILE]
    # (في النسخة المجمّعة يمرّ عبر `Mumli.exe --selftest` — main.main())
    argv = sys.argv[1:]
    models = (
        Path(argv[argv.index("--models") + 1])
        if "--models" in argv
        else _base_dir() / "models"
    )
    lib = (
        Path(argv[argv.index("--lib") + 1])
        if "--lib" in argv
        else _base_dir() / "engine" / _lib_name()
    )
    raise SystemExit(run_selftest(models, lib))
