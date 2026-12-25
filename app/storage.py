"""التخزين المحلّي والقواعد النصية للمستخدم (مفصولة عن `main.py`).

يجمع:
- سجل آخر الإملاءات (`history.json`)
- تحليل وتطبيق قواعد التصحيح التلقائي (`غلط = صح`)
- تحليل الاختصارات النصية الجاهزة (`اختصار = جملة`)
- التشغيل التلقائي مع ويندوز (سجل المستخدم فقط — بلا صلاحيات مدير)
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import time
from pathlib import Path

from app.commands import normalize

HISTORY_LIMIT = 20
NOTES_FILENAME = "notes.txt"


def notes_path(base_dir: Path) -> Path:
    return base_dir / NOTES_FILENAME


def append_note(base_dir: Path, note: str) -> Path | None:
    """إضافة ملاحظة صوتية سريعة بوقت وتاريخ إلى `notes.txt` (محلّي بالكامل)."""
    clean = (note or "").strip()
    if not clean:
        return None
    p = notes_path(base_dir)
    stamp = time.strftime("%Y-%m-%d %H:%M")
    try:
        base_dir.mkdir(parents=True, exist_ok=True)
        with p.open("a", encoding="utf-8") as f:
            f.write(f"- {stamp} — {clean}\n")
        return p
    except Exception as ex:  # noqa: BLE001 — مجلد غير قابل للكتابة
        print(f"[notes] تعذّر حفظ الملاحظة: {ex}", flush=True)
        return None


def open_notes_file(base_dir: Path) -> bool:
    """فتح ملف الملاحظات للمراجعة (ينشئه إن لم يوجد)."""
    p = notes_path(base_dir)
    try:
        base_dir.mkdir(parents=True, exist_ok=True)
        if not p.exists():
            p.write_text("# ملاحظات مُملي الصوتية\n", encoding="utf-8")
        if sys.platform.startswith("win"):
            os.startfile(str(p))  # noqa: S606 — طلب صريح من المستخدم
            return True
        subprocess.Popen(["xdg-open", str(p)], shell=False)
        return True
    except Exception as ex:  # noqa: BLE001
        print(f"[notes] تعذّر فتح ملف الملاحظات: {ex}", flush=True)
        return False


def load_history(base_dir: Path, limit: int = HISTORY_LIMIT) -> list[dict[str, str]]:
    """قراءة سجل آخر الإملاءات."""
    try:
        data = json.loads((base_dir / "history.json").read_text(encoding="utf-8"))
        if isinstance(data, list):
            return [x for x in data if isinstance(x, dict) and x.get("text")][:limit]
    except Exception:  # noqa: BLE001 — ملف غير موجود أو تالف
        pass
    return []


def save_history(base_dir: Path, items: list[dict[str, str]], limit: int = HISTORY_LIMIT) -> None:
    try:
        (base_dir / "history.json").write_text(
            json.dumps(items[:limit], ensure_ascii=False, indent=2), encoding="utf-8"
        )
    except Exception:  # noqa: BLE001 — مجلد غير قابل للكتابة
        pass


def parse_snippets(raw: str) -> dict[str, str]:
    """تحويل نص الاختصارات (`مفتاح = قيمة` أو `مفتاح: قيمة`) إلى قاموس مُطبَّع."""
    out: dict[str, str] = {}
    for line in (raw or "").splitlines():
        sep = "=" if "=" in line else (":" if ":" in line else "")
        if not sep:
            continue
        k, v = line.split(sep, 1)
        nk = normalize(k)
        val = v.strip()
        if nk and val:
            out[nk] = val
    return out


def parse_replacements(raw: str) -> list[tuple[str, str]]:
    """قواعد التصحيح التلقائي (`غلط = صح` لكل سطر) مرتّبة بالأطول أولًا."""
    out: list[tuple[str, str]] = []
    for line in (raw or "").splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        wrong, right = line.split("=", 1)
        w = wrong.strip()
        r = right.strip()
        if w:
            out.append((w, r))
    out.sort(key=lambda pair: len(pair[0]), reverse=True)
    return out


def apply_replacements(text: str, rules: list[tuple[str, str]]) -> str:
    if not text or not rules:
        return text
    out = text
    for wrong, right in rules:
        if wrong in out:
            out = out.replace(wrong, right)
    return out


def is_autostart_enabled() -> bool:
    if not sys.platform.startswith("win"):
        return False
    try:
        import winreg

        with winreg.OpenKey(
            winreg.HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            0,
            winreg.KEY_READ,
        ) as key:
            winreg.QueryValueEx(key, "Mumli")
            return True
    except OSError:
        return False


def set_autostart(enabled: bool, root_dir: Path) -> bool:
    if not sys.platform.startswith("win"):
        return False
    try:
        import winreg

        with winreg.OpenKey(
            winreg.HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            0,
            winreg.KEY_SET_VALUE,
        ) as key:
            if enabled:
                if getattr(sys, "frozen", False):
                    cmd = f'"{sys.executable}"'
                else:
                    cmd = f'"{sys.executable}" "{root_dir / "main.py"}"'
                winreg.SetValueEx(key, "Mumli", 0, winreg.REG_SZ, cmd)
            else:
                try:
                    winreg.DeleteValue(key, "Mumli")
                except FileNotFoundError:
                    pass
        return True
    except OSError as ex:
        print(f"[autostart] تعذّر التعديل: {ex}", flush=True)
        return False


def write_backup_json(target: Path, data: dict) -> str:
    """حفظ نسخة احتياطية للإعدادات في ملف JSON."""
    if target.suffix.lower() != ".json":
        target = target.with_suffix(".json")
    try:
        target.write_text(
            json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8"
        )
        return str(target)
    except Exception as ex:  # noqa: BLE001
        return f"خطأ: {ex}"


def read_backup_json(source: Path) -> tuple[dict | None, str]:
    """قراءة والتحقق من ملف نسخة احتياطية للإعدادات."""
    try:
        raw = json.loads(source.read_text(encoding="utf-8"))
        if not isinstance(raw, dict):
            return None, "ملف غير صالح."
        return raw, ""
    except Exception as ex:  # noqa: BLE001
        return None, str(ex)


def list_input_microphones() -> list[str]:
    """قائمة أسماء الميكروفونات المتاحة على الجهاز."""
    try:
        import sounddevice as sd

        names: list[str] = []
        for dev in sd.query_devices():
            if dev.get("max_input_channels", 0) > 0:
                nm = str(dev.get("name") or "").strip()
                if nm and nm not in names:
                    names.append(nm)
        return names
    except Exception:  # noqa: BLE001
        return []
