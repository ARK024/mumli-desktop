"""أوامر المستخدم الخاصة (ماكرو / فتح برامج ومواقع) + أوامر مخصّصة لكل برنامج.

صيغة الأوامر الخاصة (سطر لكل أمر):
    افتح جوجل = url:https://google.com
    افتح المفكرة = app:notepad
    احفظ واقفل = @ctrl+s, @ctrl+w
    تحية = أهلاً بكم، @enter

الأمان:
- `url:` يقبل روابط `http://` و`https://` فقط.
- `app:` يشغّل الملف التنفيذي مباشرة بدون shell (منع أي حقن أوامر).
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
import webbrowser
from typing import Any

from app.commands import _distance, normalize

_SAFE_APPS = {
    "notepad": "notepad.exe",
    "المفكرة": "notepad.exe",
    "مفكرة": "notepad.exe",
    "calc": "calc.exe",
    "الحاسبة": "calc.exe",
    "آلة حاسبة": "calc.exe",
    "explorer": "explorer.exe",
    "الملفات": "explorer.exe",
    "paint": "mspaint.exe",
    "الرسام": "mspaint.exe",
    "code": "code",
    "chrome": "chrome.exe",
    "edge": "msedge.exe",
    "firefox": "firefox.exe",
}
_DANGEROUS_EXTS = (".bat", ".cmd", ".ps1", ".vbs", ".js", ".jse", ".wsf", ".hta", ".msi", ".reg")

# --- أوامر سياقية مخصّصة لكل برنامج (بصيغة تالون) ----------------------- #
# (كلمات مفتاحية في عنوان النافذة، [(الاسم المعروض، [الصيغ]، [الإجراءات])])
APP_PROFILES: list[tuple[str, tuple[str, ...], list[tuple[str, list[str], list[str]]]]] = [
    (
        "متصفح",
        ("chrome", "edge", "firefox", "brave", "opera", "كروم", "إيدج", "فايرفوكس"),
        [
            ("🆕 تبويب جديد", ["تبويب جديد", "افتح تبويب"], ["@ctrl+t"]),
            ("❎ اقفل التبويب", ["اقفل التبويب", "إغلاق التبويب", "اقفل تبويب"], ["@ctrl+w"]),
            ("↩ رجوع للخلف", ["ارجع صفحة", "صفحة ورا", "رجوع للخلف"], ["@alt+left"]),
            ("↪ صفحة قدام", ["صفحة قدام", "للامام"], ["@alt+right"]),
            ("🔄 حدّث الصفحة", ["حدث الصفحة", "تحديث الصفحة", "اعادة تحميل"], ["@f5"]),
            ("🔍 شريط العنوان", ["شريط العنوان", "اكتب رابط"], ["@ctrl+l"]),
            ("🔎 تكبير", ["كبر الصفحة", "تكبير", "زوم"], ["@ctrl+="]),
            ("🔎 تصغير", ["صغر الصفحة", "تصغير"], ["@ctrl+-"]),
            ("🔁 التبويب التالي", ["التبويب التالي", "تبويب تاني"], ["@ctrl+tab"]),
            ("↩ رجّع التبويب", ["رجع التبويب", "افتح التبويب المقفول"], ["@ctrl+shift+t"]),
        ],
    ),
    (
        "جداول",
        (
            "excel", "إكسل", "اكسل", "libreoffice calc", "openoffice calc",
            "google sheets", "sheets", " - calc", "calc -",
        ),
        [
            ("💾 حفظ", ["احفظ", "احفظ الملف", "حفظ"], ["@ctrl+s"]),
            ("📄 ملف جديد", ["ملف جديد", "جدول جديد"], ["@ctrl+n"]),
            ("📂 فتح ملف", ["افتح ملف", "فتح ملف"], ["@ctrl+o"]),
            ("B خط عريض", ["خط عريض", "تخين", "بولد"], ["@ctrl+b"]),
            ("I خط مائل", ["خط مائل", "مائل"], ["@ctrl+i"]),
            ("U تحته خط", ["تحته خط", "سطر تحت الكلام"], ["@ctrl+u"]),
            ("🔍 بحث", ["ابحث", "دور على"], ["@ctrl+f"]),
            ("🔁 استبدال", ["استبدال", "استبدل"], ["@ctrl+h"]),
            ("🖨 طباعة", ["اطبع", "طباعة"], ["@ctrl+p"]),
            ("✏ تعديل الخلية", ["عدل الخلية", "تعديل الخلية", "افتح الخلية"], ["@f2"]),
            ("➡ الخلية التالية", ["الخلية التالية", "خانة يمين"], ["@tab"]),
            ("⬅ الخلية السابقة", ["الخلية السابقة", "خانة شمال"], ["@shift+tab"]),
            ("⬇ خلية تحت", ["انزل خلية", "الخلية اللي تحت", "خلية تحت"], ["@down"]),
            ("⬆ خلية فوق", ["اطلع خلية", "الخلية اللي فوق", "خلية فوق"], ["@up"]),
            ("↕ تحديد العمود", ["حدد العمود", "تحديد العمود"], ["@ctrl+space"]),
            ("↔ تحديد الصف", ["حدد الصف", "تحديد الصف"], ["@shift+space"]),
            ("📑 الورقة التالية", ["الورقة التالية", "الشيت التالي", "ورقة تانية"], ["@ctrl+pgdn"]),
            ("📑 الورقة السابقة", ["الورقة السابقة", "الشيت السابق"], ["@ctrl+pgup"]),
            ("🎨 تنسيق الخلايا", ["تنسيق الخلايا", "نسق الخلية", "تنسيق الخلية"], ["@ctrl+1"]),
            ("∑ جمع تلقائي", ["جمع تلقائي", "احسب المجموع", "مجموع تلقائي"], ["@alt+="]),
            ("⬇ املأ لتحت", ["املأ لتحت", "نسخ لتحت"], ["@ctrl+d"]),
            ("➡ املأ يمين", ["املأ يمين", "تعبئة يمين"], ["@ctrl+r"]),
            ("🔽 تصفية", ["تصفية", "فلتر", "فعل الفلتر"], ["@ctrl+shift+l"]),
            ("💬 تعليق على الخلية", ["أضف تعليق", "اضف تعليق", "تعليق على الخلية"], ["@shift+f2"]),
            ("🔗 إدراج رابط", ["أضف رابط", "اضف رابط", "إدراج رابط"], ["@ctrl+k"]),
            ("⌂ بداية الجدول", ["بداية الجدول", "أول خلية", "اول خلية"], ["@ctrl+home"]),
            ("⌄ نهاية الجدول", ["نهاية الجدول", "آخر خلية", "اخر خلية"], ["@ctrl+end"]),
            ("✓ تدقيق إملائي", ["تدقيق إملائي", "فحص الإملاء"], ["@f7"]),
            ("↵ سطر جوه الخلية", ["سطر جوه الخلية", "سطر داخل الخلية"], ["@alt+enter"]),
        ],
    ),
    (
        "عروض",
        (
            "powerpoint", "باوربوينت", "libreoffice impress", "openoffice impress",
            "impress", "google slides", "slides",
        ),
        [
            ("💾 حفظ", ["احفظ", "احفظ الملف", "حفظ"], ["@ctrl+s"]),
            ("📄 عرض جديد", ["عرض جديد", "ملف جديد"], ["@ctrl+n"]),
            ("➕ شريحة جديدة", ["شريحة جديدة", "ضيف شريحة", "أضف شريحة"], ["@ctrl+m"]),
            ("⧉ كرر الشريحة", ["كرر الشريحة", "نسخ الشريحة"], ["@ctrl+d"]),
            ("▶ ابدأ العرض", ["ابدأ العرض", "عرض الشرائح", "شغل العرض"], ["@f5"]),
            ("▶ من الشريحة الحالية", ["من الشريحة الحالية", "كمل العرض"], ["@shift+f5"]),
            ("⎋ انهاء العرض", ["اقفل العرض", "انهاء العرض", "اخرج من العرض"], ["@esc"]),
            ("⬇ شريحة تالية", ["شريحة تالية", "الشريحة التالية"], ["@pgdn"]),
            ("⬆ شريحة سابقة", ["شريحة سابقة", "الشريحة السابقة"], ["@pgup"]),
            ("B خط عريض", ["خط عريض", "تخين", "بولد"], ["@ctrl+b"]),
            ("I خط مائل", ["خط مائل", "مائل"], ["@ctrl+i"]),
            ("U تحته خط", ["تحته خط", "سطر تحت الكلام"], ["@ctrl+u"]),
            (
                "↔ توسيط",
                [
                    "توسيط", "في الوسط", "في المنتصف", "محاذاة وسط",
                    "محاذاة للمنتصف", "محاذا للمنتصف", "محاذاة المنتصف",
                ],
                ["@ctrl+e"],
            ),
            ("⇥ محاذاة يمين", ["محاذاة يمين", "خليه يمين"], ["@ctrl+r"]),
            ("⇤ محاذاة يسار", ["محاذاة يسار", "محاذاة شمال", "خليه شمال"], ["@ctrl+l"]),
            ("≡ ضبط الفقرة", ["ضبط الفقرة", "ضبط النص", "اضبط النص"], ["@ctrl+j"]),
            ("◫ تجميع العناصر", ["تجميع العناصر", "جمع العناصر"], ["@ctrl+g"]),
            ("◪ فك التجميع", ["فك التجميع"], ["@ctrl+shift+g"]),
            ("🔍 بحث", ["ابحث", "دور على"], ["@ctrl+f"]),
            ("🔁 استبدال", ["استبدال", "استبدل"], ["@ctrl+h"]),
            ("🔗 إدراج رابط", ["أضف رابط", "اضف رابط", "إدراج رابط"], ["@ctrl+k"]),
            ("✓ تدقيق إملائي", ["تدقيق إملائي", "فحص الإملاء"], ["@f7"]),
            ("🖨 طباعة", ["اطبع", "طباعة"], ["@ctrl+p"]),
        ],
    ),
    (
        "مستندات",
        (
            "word", "وورد", "docs", "libreoffice", "writer",
            "notepad", "مفكرة", "المفكرة",
        ),
        [
            ("💾 حفظ", ["احفظ", "احفظ الملف", "حفظ"], ["@ctrl+s"]),
            ("📄 مستند جديد", ["مستند جديد", "ملف جديد"], ["@ctrl+n"]),
            ("📂 فتح ملف", ["افتح ملف", "فتح ملف"], ["@ctrl+o"]),
            ("B خط عريض", ["خط عريض", "تخين", "بولد"], ["@ctrl+b"]),
            ("I خط مائل", ["خط مائل", "مائل"], ["@ctrl+i"]),
            ("U تحته خط", ["تحته خط", "سطر تحت الكلام"], ["@ctrl+u"]),
            (
                "↔ توسيط",
                [
                    "توسيط", "في الوسط", "في المنتصف", "محاذاة وسط",
                    "محاذاة للمنتصف", "محاذا للمنتصف", "محاذاة المنتصف",
                ],
                ["@ctrl+e"],
            ),
            ("⇥ محاذاة يمين", ["محاذاة يمين", "خليه يمين"], ["@ctrl+r"]),
            ("⇤ محاذاة يسار", ["محاذاة يسار", "محاذاة شمال", "خليه شمال"], ["@ctrl+l"]),
            ("≡ ضبط الفقرة", ["ضبط الفقرة", "ضبط النص", "اضبط النص"], ["@ctrl+j"]),
            ("A+ كبر حجم الخط", ["كبر حجم الخط", "زود حجم الخط"], ["@ctrl+]"]),
            ("A- صغر حجم الخط", ["صغر حجم الخط", "نقص حجم الخط"], ["@ctrl+["]),
            ("H1 عنوان رئيسي", ["عنوان رئيسي", "عنوان واحد"], ["@ctrl+alt+1"]),
            ("H2 عنوان فرعي", ["عنوان فرعي", "عنوان اتنين", "عنوان اثنين"], ["@ctrl+alt+2"]),
            ("H3 عنوان تالت", ["عنوان تالت", "عنوان ثلاثة", "عنوان تلاتة"], ["@ctrl+alt+3"]),
            ("¶ فقرة عادية", ["نص عادي", "فقرة عادية"], ["@ctrl+shift+n"]),
            ("• قائمة نقطية", ["قائمة نقطية", "نقاط", "ترقيم نقطي"], ["@ctrl+shift+l"]),
            ("⎌ فاصل صفحة", ["فاصل صفحة", "صفحة جديدة"], ["@ctrl+enter"]),
            ("🧹 مسح التنسيق", ["امسح التنسيق", "الغاء التنسيق", "شيل التنسيق"], ["@ctrl+space"]),
            ("🔗 إدراج رابط", ["أضف رابط", "اضف رابط", "إدراج رابط"], ["@ctrl+k"]),
            ("🔍 بحث", ["ابحث", "دور على"], ["@ctrl+f"]),
            ("🔁 استبدال", ["استبدال", "استبدل"], ["@ctrl+h"]),
            ("✓ تدقيق إملائي", ["تدقيق إملائي", "فحص الإملاء"], ["@f7"]),
            ("🖨 طباعة", ["اطبع", "طباعة"], ["@ctrl+p"]),
        ],
    ),
    (
        "برمجة",
        ("visual studio code", "vscode", "code", "pycharm", "intellij", "cursor", "sublime"),
        [
            # --- ملفات وتبويبات وتقسيم الشاشة ---
            ("💾 حفظ", ["احفظ", "احفظ الملف", "حفظ"], ["@ctrl+s"]),
            ("💾 حفظ الكل", ["احفظ الكل", "حفظ الكل"], ["@ctrl+k", "@s"]),
            ("📄 ملف جديد", ["ملف جديد"], ["@ctrl+n"]),
            ("🔍 فتح ملف", ["افتح ملف", "دور على ملف"], ["@ctrl+p"]),
            ("❎ اقفل الملف", ["اقفل الملف", "إغلاق الملف"], ["@ctrl+w"]),
            ("↩ رجّع التبويب", ["رجع التبويب", "افتح الملف المقفول"], ["@ctrl+shift+t"]),
            ("🔁 التبويب التالي", ["التبويب التالي", "الملف التالي"], ["@ctrl+pgdn"]),
            ("🔁 التبويب السابق", ["التبويب السابق", "الملف السابق"], ["@ctrl+pgup"]),
            ("◫ قسّم الشاشة", ["قسم الشاشة", "تقسيم الشاشة", "افتح جنب بعض"], ["@ctrl+\\"]),
            ("📁 المستكشف", ["افتح المستكشف", "شجرة الملفات", "اعرض الملفات"], ["@ctrl+shift+e"]),
            ("◧ الشريط الجانبي", ["اخفي الشريط", "الشريط الجانبي", "اقفل الشريط"], ["@ctrl+b"]),
            ("⌘ لوحة الأوامر", ["لوحة الأوامر", "قائمة الأوامر"], ["@ctrl+shift+p"]),
            # --- تحرير الأسطر والتنسيق وتعدد المؤشرات ---
            ("💬 تعليق", ["علق السطر", "تعليق", "اعمل تعليق"], ["@ctrl+/"]),
            ("✂ شيل السطر", ["شيل السطر", "احذف السطر كله"], ["@ctrl+shift+k"]),
            ("📋 كرر السطر تحت", ["كرر السطر", "انسخ السطر تحت"], ["@shift+alt+down"]),
            ("📋 كرر السطر فوق", ["انسخ السطر فوق"], ["@shift+alt+up"]),
            ("⬆ انقل السطر فوق", ["انقل السطر فوق", "طلع السطر"], ["@alt+up"]),
            ("⬇ انقل السطر تحت", ["انقل السطر تحت", "نزل السطر"], ["@alt+down"]),
            ("⇥ إزاحة يمين", ["إزاحة يمين", "زود الإزاحة"], ["@ctrl+]"]),
            ("⇤ إزاحة يسار", ["إزاحة يسار", "قلل الإزاحة"], ["@ctrl+["]),
            ("✨ نسق الكود", ["نسق الكود", "رتب الكود", "تنسيق الكود"], ["@shift+alt+f"]),
            ("💡 إصلاح سريع", ["إصلاح سريع", "صلح الخطأ", "اقتراح إصلاح"], ["@ctrl+."]),
            ("⬚ حدد المشابه", ["حدد المشابه", "اختار المشابه", "الكلمة التالية"], ["@ctrl+d"]),
            ("⬚ حدد كل المشابه", ["حدد كل المشابه", "اختار كل المشابه"], ["@ctrl+shift+l"]),
            ("⇄ غير الاسم", ["غير الاسم", "إعادة تسمية"], ["@f2"]),
            # --- بحث وتنقّل داخل المشروع ---
            ("🔍 بحث", ["ابحث", "دور على"], ["@ctrl+f"]),
            ("🔎 بحث في المشروع", ["بحث في المشروع", "دور في المشروع"], ["@ctrl+shift+f"]),
            ("🔁 استبدال", ["استبدال", "استبدل"], ["@ctrl+h"]),
            ("📍 اذهب لسطر", ["اذهب لسطر", "روح لسطر"], ["@ctrl+g"]),
            ("🎯 اذهب للتعريف", ["اذهب للتعريف", "افتح التعريف", "روح للتعريف"], ["@f12"]),
            ("↩ ارجع مكانك", ["ارجع مكانك", "ارجع للموضع"], ["@alt+left"]),
            ("↪ كمل مكانك", ["كمل مكانك", "للموضع التالي"], ["@alt+right"]),
            ("📑 قائمة الدوال", ["قائمة الدوال", "اعرض الدوال"], ["@ctrl+shift+o"]),
            # --- تشغيل وتتبع الأخطاء والطرفية ---
            ("▶ شغّل", ["شغل", "شغل الكود", "ران"], ["@f5"]),
            ("⏹ أوقف التشغيل", ["وقف التشغيل", "أوقف التشغيل", "اقفل التشغيل"], ["@shift+f5"]),
            ("● نقطة توقف", ["نقطة توقف", "بريك بوينت"], ["@f9"]),
            ("⤵ الخطوة التالية", ["الخطوة التالية", "خطوة قدام"], ["@f10"]),
            ("↴ ادخل الدالة", ["ادخل الدالة", "جوه الدالة"], ["@f11"]),
            ("⌨ طرفية جديدة", ["طرفية جديدة", "افتح طرفية", "تيرمينال"], ["@ctrl+shift+`"]),
            ("⚠ اعرض المشاكل", ["اعرض المشاكل", "الأخطاء"], ["@ctrl+shift+m"]),
            ("🌿 التغييرات", ["التغييرات", "اعرض التغييرات", "افتح التغييرات"], ["@ctrl+shift+g"]),
        ],
    ),
]


def _keyword_in_title(kw: str, title_low: str) -> bool:
    """مطابقة دقيقة لكلمات التطبيق الإنجليزية القصيرة (تمنع Barcode/Password/Stylesheets)."""
    if kw.isascii() and kw.replace(" ", "").isalpha() and len(kw) <= 6 and " " not in kw:
        return re.search(rf"(?<![a-z0-9]){re.escape(kw)}(?![a-z0-9])", title_low) is not None
    return kw in title_low


def detect_profile(window_title: str) -> tuple[str, list[tuple[str, list[str], list[str]]]] | None:
    """تحديد حزمة الأوامر المناسبة حسب عنوان النافذة النشطة."""
    t = (window_title or "").lower()
    if not t:
        return None
    for name, keywords, cmds in APP_PROFILES:
        if any(_keyword_in_title(kw, t) for kw in keywords):
            return name, cmds
    return None


def match_app_command(
    heard: str, window_title: str, allow_suffix: bool = False
) -> tuple[str, str, list[str]] | None:
    """مطابقة أمر مخصّص للبرنامج النشط فقط. يُرجع (اسم البرنامج، الاسم المعروض، الإجراءات)."""
    prof = detect_profile(window_title)
    if prof is None:
        return None
    buf = normalize(heard)
    if not buf:
        return None
    pname, cmds = prof
    for label, aliases, actions in cmds:
        for alias in aliases:
            na = normalize(alias)
            if not na:
                continue
            if buf == na or (allow_suffix and buf.endswith(" " + na)):
                return pname, label, actions
    # تسامح حرف واحد للأوامر متعددة الكلمات
    if len(buf.split()) >= 2 and len(buf) >= 8:
        for label, aliases, actions in cmds:
            for alias in aliases:
                na = normalize(alias)
                if len(na.split()) >= 2 and len(na) >= 8 and abs(len(buf) - len(na)) <= 1:
                    if _distance(buf, na) == 1:
                        return pname, label, actions
    return None


# --------------------------------------------------------------------------- #
#  أوامر المستخدم الخاصة (ماكرو / برامج / مواقع) + نطاقات برامج [chrome]
# --------------------------------------------------------------------------- #
def parse_user_commands(raw: str) -> dict[str, list[str]]:
    """تحويل نص الأوامر الخاصة إلى قاموس `{أمر_مُطبَّع: [إجراءات]}`.

    يدعم ترويسات برامج بأسلوب تالون مثل `[chrome]` أو `[code]`؛ تُحفَظ بمفتاح
    `scope::command` وتُفصل عبر `parse_user_commands_scoped`.
    """
    global_cmds, scoped = parse_user_commands_scoped(raw)
    out = dict(global_cmds)
    for scope, mapping in scoped.items():
        for k, v in mapping.items():
            out[f"{scope}::{k}"] = v
    return out


def parse_user_commands_scoped(
    raw: str,
) -> tuple[dict[str, list[str]], dict[str, dict[str, list[str]]]]:
    """إرجاع (أوامر عامة, أوامر مخصّصة لكل برنامج `{scope: {cmd: actions}}`)."""
    global_cmds: dict[str, list[str]] = {}
    scoped: dict[str, dict[str, list[str]]] = {}
    cur_scope = ""
    for line in (raw or "").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("[") and line.endswith("]") and len(line) > 2:
            cur_scope = line[1:-1].strip().lower()
            continue
        if "=" not in line:
            continue
        name, rhs = line.split("=", 1)
        nk = normalize(name)
        if not nk:
            continue
        from app.talon_rules import split_actions

        actions = split_actions(rhs)
        if not actions:
            continue
        if cur_scope:
            scoped.setdefault(cur_scope, {})[nk] = actions
        else:
            global_cmds[nk] = actions
    return global_cmds, scoped


def match_user_command(
    heard: str,
    cmds: dict[str, list[str]],
    allow_suffix: bool = False,
    window_title: str = "",
) -> tuple[str, list[str]] | None:
    """مطابقة أمر خاص — تعطي الأولوية لأوامر البرنامج النشط إن وُجدت."""
    if not cmds:
        return None
    buf = normalize(heard)
    if not buf:
        return None

    title_low = (window_title or "").lower()
    active_cmds: dict[str, list[str]] = {}
    scoped_first: dict[str, list[str]] = {}
    for key, actions in cmds.items():
        if "::" in key:
            scope, real_key = key.split("::", 1)
            if title_low and scope in title_low:
                scoped_first[real_key] = actions
        else:
            active_cmds[key] = actions

    for pool in (scoped_first, active_cmds):
        if not pool:
            continue
        if buf in pool:
            return buf, pool[buf]
        if allow_suffix:
            for key, actions in pool.items():
                if buf.endswith(" " + key):
                    return key, actions
        if len(buf.split()) >= 2 and len(buf) >= 8:
            for key, actions in pool.items():
                if len(key.split()) >= 2 and len(key) >= 8 and abs(len(buf) - len(key)) <= 1:
                    if _distance(buf, key) == 1:
                        return key, actions
    return None


def _open_url(url: str) -> bool:
    u = url.strip()
    if not (u.startswith("https://") or u.startswith("http://")):
        print(f"[user-cmd] رابط مرفوض (مسموح http/https فقط): {u!r}", flush=True)
        return False
    try:
        return bool(webbrowser.open(u))
    except Exception as ex:  # noqa: BLE001
        print(f"[user-cmd] تعذّر فتح الرابط: {ex}", flush=True)
        return False


def _open_app(spec: str) -> bool:
    key = spec.strip().lower()
    if not key:
        return False
    target = _SAFE_APPS.get(key)
    if target is None:
        allow_custom = os.environ.get("MUMLI_ALLOW_CUSTOM_APPS") == "1"
        raw = spec.strip()
        if not allow_custom:
            print(
                f"[user-cmd] تم رفض تشغيل برنامج غير مدرج في القائمة الآمنة: {raw!r} "
                "(فعّل MUMLI_ALLOW_CUSTOM_APPS=1 إن كنت تثق بالمصدر)",
                flush=True,
            )
            return False
        if raw.lower().endswith(_DANGEROUS_EXTS) or "://" in raw:
            print(f"[user-cmd] تم رفض امتداد/مسار غير آمن: {raw!r}", flush=True)
            return False
        target = raw
    try:
        if sys.platform.startswith("win"):
            os.startfile(target)  # noqa: S606 — طلب صريح من المستخدم لفتح برنامج
            return True
        exe = shutil.which(target)
        if not exe:
            return False
        subprocess.Popen([exe], shell=False)
        return True
    except Exception as ex:  # noqa: BLE001
        print(f"[user-cmd] تعذّر فتح البرنامج {target!r}: {ex}", flush=True)
        return False


def execute_user_actions(
    actions: list[str],
    write_text_fn: Any = None,
    notes_dir: Any = None,
) -> bool:
    """تنفيذ سلسلة خطوات أمر خاص (روابط · برامج · انتظار · ملاحظات · مفاتيح · نصوص)."""
    import time

    from app import sendinput, storage, system_actions

    ok = True
    for act in actions:
        expanded = system_actions.expand_placeholders(act)
        low = expanded.lower()
        if low.startswith("url:"):
            if not _open_url(expanded[4:]):
                ok = False
        elif low.startswith("app:"):
            if not _open_app(expanded[4:]):
                ok = False
        elif low.startswith("sleep:") or low.startswith("wait:"):
            val = expanded.split(":", 1)[1].strip()
            try:
                secs = max(0.0, min(2.0, float(val)))
                time.sleep(secs)
            except ValueError:
                ok = False
        elif low.startswith("note:"):
            if notes_dir is None or storage.append_note(notes_dir, expanded[5:]) is None:
                ok = False
        elif expanded.startswith("@"):
            keys = [k for k in expanded[1:].split("+") if k]
            if not sendinput.send_chord(keys):
                ok = False
        elif write_text_fn is not None:
            write_text_fn(expanded)
        elif not sendinput.type_text(expanded):
            ok = False
    return ok


def build_command_action(kind: str, value: str) -> tuple[str | None, str]:
    """تحويل اختيار الواجهة السهلة إلى إجراء صالح مع رسالة خطأ عربية واضحة."""
    k = (kind or "text").strip().lower()
    v = (value or "").strip()
    if not v:
        return None, "اكتب المطلوب تنفيذه أولًا."
    if k == "url":
        if not (v.startswith("http://") or v.startswith("https://")):
            v = "https://" + v
        if " " in v or "." not in v:
            return None, "اكتب رابط موقع صحيح مثل: youtube.com"
        return f"url:{v}", ""
    if k == "app":
        return f"app:{v}", ""
    if k == "keys":
        cleaned = v.lstrip("@").replace(" ", "").lower()
        if not cleaned:
            return None, "اكتب الاختصار مثل: ctrl+s أو alt+f4"
        return f"@{cleaned}", ""
    if k == "note":
        return f"note:{v}", ""
    return v, ""


def append_command_line(raw: str, phrase: str, action: str, scope: str = "") -> str:
    """إضافة أمر جديد إلى نص الأوامر الخاصة (عام أو داخل نطاق [برنامج])."""
    p = (phrase or "").strip()
    a = (action or "").strip()
    s = (scope or "").strip().lower()
    if not p or not a:
        return raw or ""
    entry = f"{p} = {a}"
    lines = [ln for ln in (raw or "").splitlines() if ln.strip()]
    if not s:
        # ضعه قبل أول [نطاق] حتى لا يُحسب ضمن برنامج بالخطأ
        insert_at = len(lines)
        for idx, ln in enumerate(lines):
            if ln.strip().startswith("[") and ln.strip().endswith("]"):
                insert_at = idx
                break
        lines.insert(insert_at, entry)
        return "\n".join(lines)

    header = f"[{s}]"
    for idx, ln in enumerate(lines):
        if ln.strip().lower() == header:
            end = idx + 1
            while end < len(lines) and not (
                lines[end].strip().startswith("[") and lines[end].strip().endswith("]")
            ):
                end += 1
            lines.insert(end, entry)
            return "\n".join(lines)
    lines.extend([header, entry])
    return "\n".join(lines)


def list_command_entries(raw: str) -> list[dict[str, str]]:
    """قائمة مبسّطة بالأوامر المحفوظة للعرض والحذف السريع في الواجهة."""
    entries: list[dict[str, str]] = []
    scope = ""
    for idx, line in enumerate((raw or "").splitlines()):
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        if stripped.startswith("[") and stripped.endswith("]"):
            scope = stripped[1:-1].strip().lower()
            continue
        sep = "=" if "=" in stripped else (":" if ":" in stripped else "")
        if not sep:
            continue
        k, v = stripped.split(sep, 1)
        phrase = k.strip()
        action = v.strip()
        if phrase and action:
            entries.append(
                {
                    "line": str(idx),
                    "phrase": phrase,
                    "action": action,
                    "scope": scope,
                }
            )
    return entries


def remove_command_line(raw: str, line_index: int) -> str:
    """حذف سطر أمر معيّن (وتنظيف عنوان [نطاق] إن أصبح فارغًا)."""
    lines = (raw or "").splitlines()
    if 0 <= line_index < len(lines):
        del lines[line_index]
    # إزالة أي عنوان [نطاق] لم يعد تحته أوامر
    cleaned: list[str] = []
    for i, ln in enumerate(lines):
        st = ln.strip()
        if st.startswith("[") and st.endswith("]"):
            has_item = False
            for nxt in lines[i + 1 :]:
                nst = nxt.strip()
                if not nst or nst.startswith("#"):
                    continue
                if nst.startswith("[") and nst.endswith("]"):
                    break
                has_item = True
                break
            if not has_item:
                continue
        cleaned.append(ln)
    return "\n".join(cleaned).strip()


def cheat_sheet() -> list[dict[str, Any]]:
    """دليل مختصر للأوامر الجاهزة للعرض في الإعدادات."""
    return [
        {
            "group": "نوم واستيقاظ + نظام",
            "items": (
                "نام / اصحى · إيقاف · أوامر · إملاء · كود · عربي · إنجليزي"
            ),
        },
        {
            "group": "تعديل ذكي جوه الإملاء",
            "items": (
                "امسح · امسح آخر كلمة · امسح آخر جملة · امسح السطر · "
                "اختار آخر كلمة · اختار السطر · تحديد الكل · "
                "سطر جديد · مسافة · تراجع · انسخ · الصق · قص"
            ),
        },
        {
            "group": "التحكم في الماوس والشبكة",
            "items": (
                "الشبكة (أرقام 1–9 للتقريب) · اضغط / كليك · كليك يمين · "
                "دبل كليك · انزل · اطلع · حرك يمين/يسار/فوق/تحت · "
                "اسحب / سيب الماوس · اقفل الشبكة"
            ),
        },
        {
            "group": "التحكم في الجهاز والنوافذ والصوت",
            "items": (
                "علي الصوت · وطي الصوت · اكتم الصوت · شغل/وقف الموسيقى · "
                "لقطة شاشة · سطح المكتب · اقفل الشاشة · التطبيق الآخر · "
                "كبر النافذة · صغر النافذة · نص يمين · نص شمال · اقفل النافذة"
            ),
        },
        {
            "group": "أدوات تالون ودراغون الذكية",
            "items": (
                "تاني / كرر (يعيد آخر أمر) · سجل ملاحظة [نص] · افتح ملاحظاتي · "
                "دور على [كلمة] · ابحث في جوجل عن [كلمة] · ترجم [كلام] · "
                "افتح يوتيوب / واتساب / جيميل · اقرا ده · "
                "تاريخ اليوم · الساعة كام · يوم إيه النهارده · "
                "كبر الخط / صغر الخط / حجم عادي · انسخ الكل · "
                "حرف ألف / letter alpha · "
                "بين قوسين · بين تنصيص · كله كابيتال · كله صغير · شيل المسافات"
            ),
        },
        {
            "group": "التنقّل السريع جوه الإملاء",
            "items": (
                "أول السطر · آخر السطر · أول الملف · آخر الملف · "
                "صفحة فوق · صفحة تحت · كلمة يمين · كلمة يسار · "
                "سطرين · سطر جديد فوق · احفظ الملف · تراجع مرتين · أعد · امسح كل النص"
            ),
        },
        {
            "group": "أوامر ذكية حسب البرنامج",
            "items": (
                "متصفح: تبويب جديد · اقفل التبويب · ارجع صفحة · تكبير | "
                "مستندات (وورد / رايتر): احفظ · مستند جديد · تخين · مائل · تحته خط · "
                "توسيط · محاذاة يمين/يسار · ضبط الفقرة · كبر/صغر حجم الخط · "
                "عنوان رئيسي/فرعي/تالت · قائمة نقطية · فاصل صفحة · مسح التنسيق · "
                "إدراج رابط · استبدال · تدقيق إملائي · اطبع | "
                "جداول (إكسل / كالك): عدل الخلية · الخلية التالية/السابقة · "
                "تحديد العمود/الصف · الورقة التالية/السابقة · تنسيق الخلايا · "
                "جمع تلقائي · املأ لتحت/يمين · تصفية/فلتر · تعليق على الخلية · "
                "بداية/نهاية الجدول · تدقيق إملائي | "
                "عروض (باوربوينت / إمبريس): شريحة جديدة · كرر الشريحة · "
                "ابدأ العرض · من الشريحة الحالية · انهاء العرض · شريحة تالية/سابقة · "
                "توسيط · محاذاة · تجميع العناصر · فك التجميع | "
                "برمجة (زي تالون بالعربي): احفظ/حفظ الكل · افتح ملف · اقفل الملف · "
                "قسم الشاشة · لوحة الأوامر · علق السطر · شيل/كرر/انقل السطر · "
                "نسق الكود · إصلاح سريع · حدد المشابه/كل المشابه · غير الاسم · "
                "بحث في المشروع · اذهب لسطر/للتعريف · قائمة الدوال · "
                "شغّل/أوقف التشغيل · نقطة توقف · الخطوة التالية · ادخل الدالة · "
                "طرفية جديدة · اعرض المشاكل · التغييرات"
            ),
        },
    ]
