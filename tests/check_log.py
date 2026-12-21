#!/usr/bin/env python3
"""يتحقق من سجل النسخة المجمّعة (`mumli.log`) بعد اختبار التفريغ في CI.

النسخة المجمّعة على ويندوز `windowed` فلا مخرجات لها على الطرفية، لذا نفحص
السجل المكتوب. نتحقق من:
  1. اكتمال التفريغ (رمز الخروج 0 يُمرَّر كوسائط).
  2. وجود النص العربي المتوقع (يمنع اكتفاء CI بمجرد عدم الانهيار).

الاستخدام:
    python tests/check_log.py dist/mumli-desktop/mumli.log --exit-code 0
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

# جزء من تفريغ tests/sample_ar.mp3 المعروف مسبقًا (يُنتج من gTTS)
EXPECTED = "مرحبا"


def main() -> int:
    ap = argparse.ArgumentParser(description="فحص سجل النسخة المجمّعة")
    ap.add_argument("log", type=Path)
    ap.add_argument("--exit-code", type=int, default=0, required=True)
    args = ap.parse_args()

    if not args.log.is_file():
        print(f"❌ السجل غير موجود: {args.log}", file=sys.stderr)
        return 1

    text = args.log.read_text(encoding="utf-8", errors="replace")
    print("--- محتوى السجل ---")
    print(text)
    print("-------------------")

    problems: list[str] = []
    if args.exit_code != 0:
        problems.append(f"رمز خروج غير متوقع: {args.exit_code}")
    if EXPECTED not in text:
        problems.append(f"لم يظهر النص العربي المتوقع ({EXPECTED!r}) في الناتج")
    if "Traceback" in text:
        problems.append("يوجد Traceback في السجل")

    if problems:
        for p in problems:
            print(f"❌ {p}", file=sys.stderr)
        return 1

    print(f"✅ السجل سليم ويحتوي على: {EXPECTED}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
