# -*- mode: python ; coding: utf-8 -*-
"""تغليف مُملي للكمبيوتر بـ PyInstaller (onedir — مجلد قابل للنقل).

البناء:
    python -m PyInstaller --noconfirm mumli.spec

النماذج (models/) ومكتبة المحرّك (engine/) تُوضع بجانب الملف التنفيذي
يدويًا بواسطة scripts/build_portable.py — لأنها ثقيلة وتبقى قابلة للاستبدال.
"""

import os
from pathlib import Path

ROOT = Path(SPECPATH)  # noqa: F821 — متغير يوفّره PyInstaller
TARGET = os.environ.get("MUMLI_TARGET", "linux")  # "windows" | "linux"

# على ليندوز/ماك: نفرض مكتبات OpenSSL الخاصة ببيئة Python نفسها، وإلا قد
# يلتقط PyInstaller نسخة من النظام أقدم ولا تتوافق مع `_ssl` (خطأ شهير).
BINARIES: list[tuple[str, str]] = []
if TARGET != "windows":
    import sys

    for _name in ("libcrypto.so.3", "libssl.so.3"):
        _p = Path(sys.prefix) / "lib" / _name
        if _p.is_file():
            BINARIES.append((str(_p), "."))

# كل ما لا يحتاجه البرنامج مستبعد — الهدف windows يعتمد على WebView2 فقط
EXCLUDES = [
    "tkinter", "test", "unittest", "pydoc",
    "webview.platforms.cef",
    "webview.platforms.mshtml",
    "webview.platforms.android",
    "engine-src", "tests",
]

if TARGET == "windows":
    # على ويندوز نعتمد على WebView2 (winforms) — لا نحتاج خلفيات أخرى إطلاقًا
    EXCLUDES += [
        "PySide6", "PyQt5", "PyQt6", "PyQt6.QtWebEngineCore",
        "webview.platforms.qt",
        "webview.platforms.gtk",
        "webview.platforms.cocoa",
    ]

HIDDEN = [
    "app", "app.config", "app.engine_cache", "app.live", "app.api", "app.cli",
    "app.asr", "app.audio", "app.focus", "app.insert",
    "app.sendinput", "app.commands", "app.formatters", "app.tray",
    "app.hotkey", "app.mouse", "app.user_commands",
    "app.grammar", "app.spacing", "app.storage", "app.system_actions",
    "app.talon_rules", "app.router",
    "av", "sounddevice", "pyperclip",
    "numpy", "numpy.core._methods",
]

if TARGET != "windows":
    # خلفية Qt للتجربة المحلية — qtpy يستوردها ديناميكيًا فلا يراها المحلل
    HIDDEN += [
        "qtpy", "qtpy.QtCore", "qtpy.QtGui", "qtpy.QtWidgets",
        "PySide6", "PySide6.QtCore", "PySide6.QtGui", "PySide6.QtWidgets",
        "PySide6.QtWebEngineWidgets", "PySide6.QtWebEngineCore",
        "PySide6.QtWebChannel", "PySide6.QtNetwork",
    ]

if TARGET == "windows":
    HIDDEN += [
        "webview.platforms.winforms",
        "webview.platforms.edgechromium",
        "clr",
    ]

a = Analysis(
    [str(ROOT / "main.py")],
    pathex=[str(ROOT)],
    binaries=BINARIES,
    datas=[
        # الواجهة العربية (HTML/CSS/JS)
        (str(ROOT / "app" / "ui"), "app/ui"),
        # كلام التسخين: يُشغّل مسارات البث الكاملة قبل أول جملة حيّة
        (str(ROOT / "app" / "warmup.wav"), "app"),
        # عيّنة صوت للفحص الذاتي (77KB) — `Mumli.exe --selftest`
        (str(ROOT / "tests" / "sample_ar.mp3"), "tests"),
    ],
    hiddenimports=HIDDEN,
    hookspath=[],
    hooksconfig={},
    runtime_hooks=[],
    excludes=EXCLUDES,
    noarchive=False,
    optimize=0,
)

pyz = PYZ(a.pure)

exe = EXE(
    pyz,
    a.scripts,
    [],
    exclude_binaries=True,
    name="Mumli",
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    upx=False,  # UPX يرفع احتمال تنبيهات مكافحة الفيروسات
    console=(TARGET != "windows"),  # ويندوز: بلا وحدة تحكم (المخرجات إلى mumli.log)
    disable_windowed_traceback=False,
    argv_emulation=False,
    target_arch=None,
    codesign_identity=None,
    entitlements_file=None,
)

coll = COLLECT(
    exe,
    a.binaries,
    a.datas,
    strip=False,
    upx=False,
    upx_exclude=[],
    name="mumli-desktop",
)
