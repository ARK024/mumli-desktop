#!/usr/bin/env python3
"""يجمّع نسخة مُملي المحمولة (مجلد + ملف zip جاهز للتوزيع).

الخطوات:
  1. بناء التطبيق بـ PyInstaller (onedir).
  2. نسخ النماذج (بدون ملفات .gz) ومكتبة المحرّك بجانب الملف التنفيذي.
  3: ضغط كل شيء في `dist/mumli-desktop-<إصدار>-<نظام>.zip`.

الاستخدام:
    python scripts/build_portable.py [--version 1.1.0] [--target windows|linux]

قبل بناء نسخة ويندوز على ليندوز (cross-compile):
    cargo build --release --features c-api --target x86_64-pc-windows-gnu
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIST = ROOT / "dist"
BUILD = ROOT / "build"

sys.path.insert(0, str(ROOT))
try:
    from app import __version__ as APP_VERSION
except Exception:  # noqa: BLE001
    APP_VERSION = "1.1.0"

ENGINE_LIBS = {
    "windows": [
        ROOT / "engine" / "tinyasr.dll",
        ROOT / "engine-src" / "target" / "release" / "tinyasr.dll",          # cargo على ويندوز
        ROOT / "engine-src" / "target" / "x86_64-pc-windows-gnu" / "release" / "tinyasr.dll",
    ],
    "linux": [
        ROOT / "engine" / "libtinyasr.so",
        ROOT / "engine-src" / "target" / "release" / "libtinyasr.so",
    ],
    "macos": [
        ROOT / "engine" / "libtinyasr.dylib",
        ROOT / "engine-src" / "target" / "release" / "libtinyasr.dylib",
    ],
}

# الملفات التي لا نريدها في النسخة المحمولة
SKIP_SUFFIXES = {".gz", ".pyc", ".pyo"}
SKIP_DIRS = {"__pycache__"}


def platform_target() -> str:
    if sys.platform.startswith("win"):
        return "windows"
    if sys.platform == "darwin":
        return "macos"
    return "linux"


def find_engine(target: str) -> Path | None:
    for cand in ENGINE_LIBS.get(target, []):
        if cand.is_file():
            return cand
    return None


def run_pyinstaller(target: str) -> Path:
    """يبني التطبيق ويعيد مجلد النتيجة."""
    env = os.environ.copy()
    env["MUMLI_TARGET"] = target
    cmd = [sys.executable, "-m", "PyInstaller", "--noconfirm", "--clean", "mumli.spec"]
    print(f"$ {' '.join(cmd)}   (MUMLI_TARGET={target})", flush=True)
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    out = DIST / "mumli-desktop"
    if not out.is_dir():
        raise SystemExit(f"لم يُنشأ مجلد البناء: {out}")
    return out


def copy_models(dest: Path) -> int:
    """ينسخ النماذج (الأصلية فقط — بدون نسخ .gz المضغوطة)."""
    src = ROOT / "models"
    total = 0
    if not src.is_dir():
        raise SystemExit(f"مجلد النماذج غير موجود: {src}")
    for f in sorted(src.iterdir()):
        if f.is_file() and f.suffix not in SKIP_SUFFIXES:
            shutil.copy2(f, dest / f.name)
            total += f.stat().st_size
    return total


def copy_engine(dest: Path, target: str) -> Path:
    lib = find_engine(target)
    if lib is None:
        raise SystemExit(
            "مكتبة المحرّك غير موجودة.\n"
            "  بناؤها:\n"
            "    cargo build --release --features c-api"
            + (" --target x86_64-pc-windows-gnu" if target == "windows" else "")
            + "\n  ثم انسخ الناتج إلى engine/ وأعد تشغيل هذا السكربت."
        )
    out = dest / lib.name
    shutil.copy2(lib, out)
    if target == "windows":
        # نزيل الرموز غير الضرورية من *النسخة* فقط (لا نمسّ ملف المصدر)
        for strip in ("x86_64-w64-mingw32-strip", "strip"):
            try:
                subprocess.run([strip, str(out)], check=True, capture_output=True)
                break
            except Exception:  # noqa: BLE001
                continue
    return out


def fix_openssl(folder: Path, target: str) -> None:
    """يستبدل مكتبي OpenSSL المضمّنين بأحدث نسخة من بيئة Python.

    قد يلتقط PyInstaller نسخة من النظام أقدم، فيفشل `_ssl` عند التشغيل
    بخطأ `version OPENSSL_x.y.z not found`. (لا حاجة لها على ويندوز.)
    """
    if target != "linux" and target != "macos":
        return
    libdir = Path(sys.prefix) / "lib"
    for name in ("libcrypto.so.3", "libssl.so.3"):
        src = libdir / name
        if not src.is_file():
            continue
        for dest in (folder / name, folder / "_internal" / name):
            if dest.exists():  # نستبدل فقط ما أنشأه PyInstaller فعلًا
                try:
                    shutil.copy2(src, dest)
                except Exception:  # noqa: BLE001
                    pass


def prune(folder: Path) -> None:
    """يزيل الملفات غير المرغوبة من مجلد البناء."""
    for p in sorted(folder.rglob("*"), reverse=True):
        if p.is_dir() and p.name in SKIP_DIRS:
            shutil.rmtree(p, ignore_errors=True)
        elif p.is_file() and p.suffix in SKIP_SUFFIXES:
            p.unlink(missing_ok=True)


def make_zip(folder: Path, name: str, exclude: tuple[str, ...] = (),
             out_dir: Path | None = None) -> Path:
    """يضغط `folder` في `<out_dir>/<name>.zip` (الافتراضي `dist/`).

    `exclude` أسماء مجلدات في الجذر تُترك خارج الضغط — تُستخدم لصناعة حزمة
    «البرنامج فقط» التي تُستبدل عند كل تحديث بينما تبقى النماذج (88MB لا
    تتغيّر بين البناءات) في مكانها.

    `out_dir` يُستخدم للحزمة الكاملة حتى تخرج عن `dist/` فلا يرفعها CI ضمن
    أثره (`dist/*.zip`) — فالنسخة الكاملة تُنزَّل مرة واحدة فقط.
    """
    out = (out_dir or DIST) / f"{name}.zip"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.unlink(missing_ok=True)
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
        for p in sorted(folder.rglob("*")):
            if not p.is_file():
                continue
            rel = p.relative_to(folder)
            if exclude and rel.parts and rel.parts[0] in exclude:
                continue
            zf.write(p, p.relative_to(folder.parent))
    return out


def human(n: int) -> str:
    for unit in ("B", "KB", "MB", "GB"):
        if n < 1024 or unit == "GB":
            return f"{n:.1f} {unit}" if unit != "B" else f"{n} {unit}"
        n /= 1024
    return f"{n} B"


def main() -> int:
    ap = argparse.ArgumentParser(description="تجميع نسخة مُملي المحمولة")
    ap.add_argument("--version", default=APP_VERSION)
    ap.add_argument("--target", default=platform_target(),
                    choices=["windows", "linux", "macos"])
    ap.add_argument("--skip-build", action="store_true",
                    help="إعادة استخدام مجلد dist الحالي بدون إعادة البناء")
    args = ap.parse_args()

    target = args.target
    print(f"==> الهدف: {target}", flush=True)

    folder = DIST / "mumli-desktop" if args.skip_build else run_pyinstaller(target)
    prune(folder)
    fix_openssl(folder, target)

    print("==> النسخ: النماذج + مكتبة المحرّك", flush=True)
    (folder / "models").mkdir(exist_ok=True)
    (folder / "engine").mkdir(exist_ok=True)
    msize = copy_models(folder / "models")
    lib = copy_engine(folder / "engine", target)
    print(f"    النماذج: {human(msize)} | المحرّك: {lib.name}", flush=True)

    exe = folder / ("Mumli.exe" if target == "windows" else "Mumli")
    if not exe.exists():
        print(f"⚠️  لم يُعثر على الملف التنفيذي: {exe}", flush=True)

    name = f"mumli-desktop-{args.version}-{target}"
    print("==> الضغط في zip…", flush=True)
    # الحزمة الكاملة خارج dist/ حتى لا يرفعها CI — نمطه dist/*.zip يمتد إلى
    # المجلدات الفرعية أيضًا (قِيس: ضمّ dist/full/*.zip إلى الأثر فصار 177MB).
    # المستخدم ينزّلها مرة واحدة، وكل تحديث لاحق = حزمة البرنامج فقط.
    z = make_zip(folder, name, out_dir=ROOT / "release")
    za = make_zip(folder, f"{name}-app", exclude=("models",))
    print(f"\n✅ النسخة المحمولة: {folder}")
    print(f"✅ الحزمة الكاملة (تنزيل أول فقط): {z} ({human(z.stat().st_size)})")
    print(f"✅ حزمة التحديث (بلا نماذج — أثر CI): {za} ({human(za.stat().st_size)})")
    print(f"\nللتجربة: {exe}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
