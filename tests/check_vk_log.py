#!/usr/bin/env python3
"""يتحقق من سجل اختبار الإملاء الصق (`--autotest-vk`) في CI.

الاختبار يشغّل النسخة المجمّعة: نافئة محاكاة صوت ← بدء إملاء ← لصق فعلي
عبر `sendinput` في نافئة Notepad ← إيقاف ← مقارنة النص (replace).

الناتج المتوقع في السجل:
  1. بدء الإملاء المتواصل ✓
  2. sendinput ✓ (كتابة فعلية — لا لصق احتياطي)
  3. إيقاف + تشخيص: تأخر صغير وعيّنات غير مهجورة
  4. replace: تطابق مقبول
  5. بلا Traceback

الاستخدام:
    python tests/check_vk_log.py dist/mumli-desktop/mumli.log
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path


def main() -> int:
    ap = argparse.ArgumentParser(description="فحص سجل اختبار الإملاء الصق")
    ap.add_argument("log", type=Path)
    args = ap.parse_args()

    if not args.log.is_file():
        print(f"❌ السجل غير موجود: {args.log}", file=sys.stderr)
        return 1

    text = args.log.read_text(encoding="utf-8", errors="replace")
    print("--- محتوى السجل ---")
    print(text)
    print("-------------------")

    problems: list[str] = []
    if "[vk] بدء الإملاء المتواصل" not in text:
        problems.append("لم يبدأ الإملاء المتواصل")
    if "sendinput ✓" not in text:
        problems.append("لا يوجد sendinput ✓ (الكتابة الفعلية لم تنجح)")
    if "[vk] إيقاف:" not in text:
        problems.append("لم يصل الإيقاف (الاختبار لم يكتمل)")

    lag = re.search(r"تأخر أقصى=([\d.]+)s", text)
    if not lag:
        problems.append("لا تشخيص تأخر في السجل")
    elif float(lag.group(1)) >= 8.0:
        problems.append(f"تأخر كبير أثناء الاختبار: {lag.group(1)}s ≥ 8")

    drops = re.search(r"عيّنات مهجورة=(\d+)", text)
    if drops and int(drops.group(1)) != 0:
        problems.append(f"عيّنات مهجورة={drops.group(1)} (0 المتوقع)")

    m = re.search(r"replace:.*?تطابق=(\d+)%", text)
    if not m:
        problems.append("لا يوجد replace (لم يُقارَن النص)")
    elif int(m.group(1)) < 50:
        problems.append(f"تطابق replace منخفض: {m.group(1)}% < 50%")

    if "Traceback" in text:
        problems.append("يوجد Traceback في السجل")

    if problems:
        for p in problems:
            print(f"❌ {p}", file=sys.stderr)
        return 1

    print(f"✅ سجل الإملاء الصق سليم (تأخر={lag.group(1)}s · تطابق={m.group(1)}%)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
