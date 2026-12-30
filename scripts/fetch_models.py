#!/usr/bin/env python3
"""ينزّل نماذج مُملي إلى مجلد `models/` (مرّة واحدة).

المصدر المفضّل: نسخة tinyasr المحلية في `engine-src/models/` (تعمل دون إنترنت).
وإذا لم تتوفر، يُنزّل من مستودع tinyasr على GitHub ثم يفكّ الضغط.

الاستخدام:
    python scripts/fetch_models.py
    python scripts/fetch_models.py --dest /path/to/models
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import shutil
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_DEST = ROOT / "models"
LOCAL_SRC = ROOT / "engine-src" / "models"
# مرجع ثابت لـ commit محدّد (يمنع تغيّر الملفات بصمت عند إعادة البناء)
REMOTE_BASE = "https://raw.githubusercontent.com/dkaraush/tinyasr/27a9038d667b49350b529dfcadb45c210f98be75/models"

# ما يحتاجه البرنامج فعليًا
MODELS = ["ar.tzf", "en-ru-uk.tzf", "silero_vad.onnx", "tinypar.tpar"]

# بصمات SHA-256 للتحقق من سلامة الملفات بعد فك الضغط (حدّثها عند ترقية النماذج)
EXPECTED_SHA256: dict[str, str] = {
    "ar.tzf": "9d7104277ee5cb5e6e2b66ad135ea1eea841ea43b1eb4108227e1ad47bcfaf41",
    "en-ru-uk.tzf": "78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69",
    "silero_vad.onnx": "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
    "tinypar.tpar": "0a1d94dd4580a67ba3a38946ff66681e2640bf02e411604410a12b6103896ac9",
}


def _sha256(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

USER_AGENT = "mumli-desktop/1.0"


def find_local(name: str, use_local: bool = True) -> Path | None:
    """يبحث عن النموذج محليًا (المفكّك أولًا، ثم المضغوط)."""
    if not use_local or not LOCAL_SRC.is_dir():
        return None
    for cand in (LOCAL_SRC / name, LOCAL_SRC / f"{name}.gz"):
        if cand.is_file():
            return cand
    return None


def download(name: str, dest_dir: Path) -> Path:
    """ينزّل `name.gz` من GitHub ويُرجع مساره النهائي (مفكوك لاحقًا)."""
    url = f"{REMOTE_BASE}/{name}.gz"
    part = dest_dir / f".{name}.gz.part"
    final = dest_dir / f"{name}.gz"
    print(f"  ⬇️  {url}", flush=True)
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=120) as resp, open(part, "wb") as out:
        shutil.copyfileobj(resp, out)
    part.replace(final)  # الاسم يجب أن ينتهي بـ .gz حتى يُكتشف كملف مضغوط
    return final


def _is_gzip(path: Path) -> bool:
    """يتحقق من توقيع gzip (0x1f 0x8b) — أدق من الاعتماد على الامتداد."""
    try:
        with open(path, "rb") as fh:
            return fh.read(2) == b"\x1f\x8b"
    except OSError:
        return False


def unpack(src: Path, dest: Path) -> None:
    """يفكّ ضغط gzip إلى `dest`، أو ينسخه كما هو إن لم يكن مضغوطًا."""
    if _is_gzip(src):
        with gzip.open(src, "rb") as fin, open(dest, "wb") as fout:
            shutil.copyfileobj(fin, fout)
    else:
        shutil.copy2(src, dest)


def main() -> int:
    ap = argparse.ArgumentParser(description="تنزيل نماذج مُملي")
    ap.add_argument("--dest", type=Path, default=DEFAULT_DEST)
    ap.add_argument("--force", action="store_true", help="إعادة التنزيل حتى لو كانت موجودة")
    ap.add_argument("--no-local", action="store_true",
                    help="تجاهل النسخة المحلية في engine-src/ ونزّل من الشبكة (لبيئة CI)")
    args = ap.parse_args()

    dest: Path = args.dest
    dest.mkdir(parents=True, exist_ok=True)

    missing = [m for m in MODELS if args.force or not (dest / m).is_file()]
    if not missing:
        print(f"✅ النماذج جاهزة في: {dest}")
        for m in MODELS:
            print(f"   {m:<18} {(dest / m).stat().st_size / 1e6:.1f} MB")
        return 0

    print(f"==> تنزيل {len(missing)} نموذج(ات) إلى {dest}", flush=True)
    failed: list[str] = []
    for name in missing:
        print(f"— {name}", flush=True)
        src = find_local(name, use_local=not args.no_local)
        if src is None:
            try:
                src = download(name, dest)
            except Exception as ex:  # noqa: BLE001
                print(f"  ❌ فشل التنزيل: {ex}", file=sys.stderr)
                failed.append(name)
                continue
        try:
            unpack(src, dest / name)
            expected = EXPECTED_SHA256.get(name)
            if expected and _sha256(dest / name) != expected.lower():
                raise ValueError(f"فشل التحقق من بصمة SHA-256 للملف {name}")
        except Exception as ex:  # noqa: BLE001
            print(f"  ❌ فشل فك الضغط: {ex}", file=sys.stderr)
            failed.append(name)
            continue
        size = (dest / name).stat().st_size
        origin = "محلي (engine-src)" if src.parent == LOCAL_SRC else "تنزيل من GitHub"
        print(f"  ✅ {name} ({size / 1e6:.1f} MB) — {origin}", flush=True)

    if failed:
        print(f"\n❌ نماذج مفقودة: {', '.join(failed)}", file=sys.stderr)
        return 1

    print(f"\n✅ اكتمل. النماذج في: {dest}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
