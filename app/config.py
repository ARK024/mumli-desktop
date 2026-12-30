"""إعدادات وثوابت ومسارات برنامج مُملي للكمبيوتر."""

from __future__ import annotations

import sys
from pathlib import Path
from typing import Any

from app import __version__, storage

ROOT = Path(__file__).resolve().parent.parent
VERSION = __version__

SAMPLE_RATE = 16000
MAIN_TITLE = "مُملي للكمبيوتر — تفريغ صوتي دون إنترنت"
# احتياطي لتمييز نوافذنا على غير ويندوز (على ويندوز نطابق معرّف العملية PID)
OWN_TITLES = ("مُملي", "إملاء")

LANG_MODELS = {
    "ar": "ar.tzf",
    "en": "en-ru-uk.tzf",
}
LANG_LABELS = {"ar": "العربية", "en": "English"}
AR_DIALECTS = {
    "ar": "فصحى (قياسية)",
    "ar-EG": "مصري (يفهم الفصحى أيضًا — الأسرع)",
    "ar,ar-EG": "فصحى + مصري (تلقائي)",
    "ar-Levantine": "شامي",
    "ar-Gulf": "خليجي",
    "ar-IQ": "عراقي",
}

_SPEED_TO_LOW_CPU = {
    "fast": 2,      # سرعة قصوى: تمريرة واحدة عند الوقفة، أخف على البطارية والتأخير
    "balanced": 1,  # متوازن: نص مؤقت أثناء الكلام + دقة كاملة
    "accurate": 0,  # أعلى دقة: متابعة لحظية كاملة للأجهزة القوية
}

_DATA_DIR_CACHE: Path | None = None


def base_dir() -> Path:
    """مجلد البرنامج: بجانب الملف التنفيذي في النسخة المحمولة، أو جذر المشروع."""
    if getattr(sys, "frozen", False):
        return Path(sys.executable).resolve().parent
    return ROOT


def data_dir() -> Path:
    """مجلد البيانات القابل للكتابة: محمول بجانب البرنامج، أو LOCALAPPDATA كاحتياطي."""
    global _DATA_DIR_CACHE
    if _DATA_DIR_CACHE is None:
        _DATA_DIR_CACHE = storage.writable_data_dir(base_dir())
    return _DATA_DIR_CACHE


def resource_dir() -> Path:
    """مجلد الموارد داخل التغليف (واجهة HTML) — `_internal` في PyInstaller onedir."""
    meipass = getattr(sys, "_MEIPASS", None)
    return Path(meipass) if meipass else ROOT


def settings_path() -> Path:
    return data_dir() / "settings.json"


def load_settings() -> dict[str, Any]:
    """إعدادات محفوظة (اللغة ووضع الزر…) — تبقى بعد إعادة التشغيل."""
    return storage.load_settings(settings_path())


def save_settings(patch: dict[str, Any]) -> bool:
    """حفظ إعدادات بقفل وكتابة ذرّية تمنع التلف عند الإغلاق المفاجئ."""
    return storage.save_settings_patch(settings_path(), patch)


def lib_name() -> str:
    if sys.platform.startswith("win"):
        return "tinyasr.dll"
    if sys.platform == "darwin":
        return "libtinyasr.dylib"
    return "libtinyasr.so"
