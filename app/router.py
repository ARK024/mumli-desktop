"""موجّه الأوامر الصوتية (ماوس · نوم/استيقاظ · جهاز · نوافذ · قواعد ديناميكية).

مفصول عن `main.py` ليبقى ملف التشغيل الرئيسي صغيرًا، وتصبح إضافة أو اختبار أي
أمر أسهل وأأمن.
"""

from __future__ import annotations

import time
from typing import Any

from app import commands, formatters, grammar, mouse, sendinput, storage, system_actions


def _tail_after_prefix(raw: str, norm: str, prefixes: tuple[str, ...]) -> str:
    """استخراج النص الأصلي بعد بادئة أمر مع الحفاظ على التهجئة والتاء المربوطة."""
    raw_words = (raw or "").strip().split()
    for prefix in prefixes:
        if norm.startswith(prefix):
            pwc = len(prefix.split())
            if len(raw_words) > pwc:
                return " ".join(raw_words[pwc:]).strip(".,،؛;:!?؟")
            return norm[len(prefix):].strip()
    return ""


def _notes_dir(api: Any) -> Any:
    return getattr(api, "_notes_dir", None)


def handle_mouse(api: Any, text: str, allow_suffix: bool = False) -> bool:
    """التحكم في الماوس والشبكة المرقّمة بالصوت — يعمل في كل الأوضاع."""
    norm = commands.normalize(text)
    if not norm:
        return False

    def _hit(phrases: tuple[str, ...]) -> bool:
        if norm in phrases:
            return True
        if allow_suffix:
            return any(norm.endswith(" " + p) for p in phrases)
        return False

    if api._grid.active:
        digit = mouse.parse_grid_digit(norm)
        if digit is not None:
            api._grid.zoom(digit)
            api._cmd_show = f"⊞ {digit}"
            api._cmd_until = time.time() + 1.0
            print(f"[mouse] تقريب الشبكة ← مربع {digit}", flush=True)
            return True
        if _hit(("دبل كليك", "اضغط مرتين", "نقر مزدوج")):
            api._grid.click_center(button="left", double=True)
            print("[mouse] دبل كليك وسط المربع ✓", flush=True)
            return True
        if _hit(("كليك يمين", "اضغط يمين", "نقر يمين")):
            api._grid.click_center(button="right")
            print("[mouse] كليك يمين وسط المربع ✓", flush=True)
            return True
        if _hit(("اضغط", "كليك", "انقر", "اختيار")):
            api._grid.click_center(button="left")
            print("[mouse] كليك وسط المربع ✓", flush=True)
            return True
        if _hit(("رجع", "تراجع", "اعاده", "من الاول")):
            api._grid.reset()
            print("[mouse] إعادة الشبكة للشاشة كلها", flush=True)
            return True
        if _hit(("اقفل الشبكه", "اقفل", "الغاء", "خروج", "اغلق الشبكه")):
            api._grid.hide()
            print("[mouse] إغلاق الشبكة", flush=True)
            return True
        return False

    if _hit(("الشبكه", "شبكه الماوس", "افتح الشبكه", "ماوس جريد")):
        api._grid.show()
        print("[mouse] فتح شبكة الماوس 3×3 ✓", flush=True)
        return True
    if _hit(("دبل كليك", "اضغط مرتين", "نقر مزدوج")):
        mouse.click(button="left", double=True)
        print("[mouse] دبل كليك ✓", flush=True)
        return True
    if _hit(("كليك يمين", "اضغط يمين", "نقر يمين")):
        mouse.click(button="right")
        print("[mouse] كليك يمين ✓", flush=True)
        return True
    if _hit(("اضغط", "كليك")):
        mouse.click(button="left")
        print("[mouse] كليك ✓", flush=True)
        return True
    if _hit(("انزل", "اسكرول تحت", "نزل الصفحه")):
        mouse.scroll(-5)
        print("[mouse] تمرير لأسفل ✓", flush=True)
        return True
    if _hit(("اطلع", "اسكرول فوق", "طلع الصفحه")):
        mouse.scroll(5)
        api._flash_cmd("⬆ تمرير لأعلى")
        print("[mouse] تمرير لأعلى ✓", flush=True)
        return True
    nudge_map = {
        ("حرك يمين", "حرك الماوس يمين", "يمين شويه"): (60, 0, "➡ تحريك يمين"),
        ("حرك يسار", "حرك الماوس يسار", "يسار شويه"): (-60, 0, "⬅ تحريك يسار"),
        ("حرك فوق", "حرك الماوس فوق", "فوق شويه"): (0, -60, "⬆ تحريك فوق"),
        ("حرك تحت", "حرك الماوس تحت", "تحت شويه"): (0, 60, "⬇ تحريك تحت"),
    }
    for phrases, (dx, dy, lbl) in nudge_map.items():
        if _hit(phrases):
            mouse.nudge(dx, dy)
            api._flash_cmd(lbl)
            return True
    if _hit(("اسحب", "امسك الماوس", "ابدا السحب")):
        mouse.drag_start()
        api._flash_cmd("✊ سحب الماوس")
        return True
    if _hit(("سيب الماوس", "افلت", "فلت الماوس")):
        mouse.drag_end()
        api._flash_cmd("✋ إفلات الماوس")
        return True
    return False


def handle_sleep_wake(api: Any, text: str) -> bool:
    """وضع «نام / اصحى» بالصوت — يبقى مفتوحًا بلا كتابة حتى الاستيقاظ."""
    norm = commands.normalize(text)
    if not norm:
        return False
    if api._sleeping:
        if norm in ("اصحي", "استيقظ", "ارجع", "كمل", "استانف", "صحيني", "صحى"):
            api._sleeping = False
            api._flash_cmd("🟢 استيقظ — جاهز للكتابة")
            api._tray_notify("استيقظ مُملي", "عاد للاستماع والكتابة")
            print("[vk] استيقظ من وضع النوم", flush=True)
            return True
        if norm in ("ايقاف", "وقف الاملاء", "ايقاف الاملاء"):
            api._sleeping = False
            api._run_meta("stop", "")
            return True
        return True  # نائم: تجاهل باقي الكلام
    if norm in ("نام", "وضع النوم", "اسكت", "توقف مؤقت", "نوم"):
        api._sleeping = True
        api._cancel_pending_command()
        api._flash_cmd("🌙 وضع النوم — قل «اصحى»", secs=60.0)
        api._tray_notify("وضع النوم", "قل «اصحى» للعودة للكتابة")
        print("[vk] دخول وضع النوم", flush=True)
        return True
    return False


def _exec_grammar_action(api: Any, act: grammar.GrammarAction) -> bool:
    if act.kind == "spell":
        sendinput.type_text(act.text)
        api._last_written_len = len(act.text)
        return True
    if act.kind == "repeat_last":
        if api._last_action is None:
            return False
        for _ in range(act.count):
            api._last_action()
        return True
    if act.kind == "scroll":
        step = -5 if act.keys == ("down",) else 5
        for _ in range(act.count):
            mouse.scroll(step)
        api._last_action = lambda st=step: mouse.scroll(st)
        return True
    if act.kind == "chord" and act.keys:
        keys = list(act.keys)
        for _ in range(act.count):
            sendinput.send_chord(keys)
        if keys == ["enter"]:
            api._spacer.note_newline()
        elif keys == ["space"]:
            api._spacer.note_space()
        api._last_action = lambda k=keys: sendinput.send_chord(k)
        return True
    return False


def handle_system_and_smart(api: Any, text: str, allow_suffix: bool = False) -> bool:
    """أوامر التحكم في الجهاز والنوافذ والتاريخ والبحث والقواعد الديناميكية."""
    norm = commands.normalize(text)
    if not norm:
        return False

    def _hit(phrases: tuple[str, ...]) -> bool:
        if norm in phrases:
            return True
        if allow_suffix:
            return any(norm.endswith(" " + p) for p in phrases)
        return False

    # --- حذف وتحديد ذكي ---
    if _hit(("امسح اخر جمله", "احذف اخر جمله", "امسح الجمله")):
        n = api._last_written_len
        if n > 0:
            sendinput.backspace_n(n)
            api._last_written_len = 0
            api._flash_cmd("⌫ مسح آخر جملة")
            print(f"[cmd] مسح آخر جملة ({n} حرف)", flush=True)
            return True
        return False
    if _hit(("اختار اخر كلمه", "حدد اخر كلمه", "صحح اخر كلمه")):
        sendinput.send_chord(["ctrl", "shift", "left"])
        api._flash_cmd("⬚ تحديد آخر كلمة")
        return True
    if _hit(("اختار السطر", "حدد السطر")):
        sendinput.send_chord(["home"])
        sendinput.send_chord(["shift", "end"])
        api._flash_cmd("⬚ تحديد السطر")
        return True

    # --- الصوت والوسائط والجهاز ---
    if _hit(("علي الصوت", "ارفع الصوت", "زود الصوت")):
        for _ in range(3):
            sendinput.send_chord(["volup"])
        api._flash_cmd("🔊 رفع الصوت")
        return True
    if _hit(("وطي الصوت", "خفض الصوت", "نزل الصوت")):
        for _ in range(3):
            sendinput.send_chord(["voldown"])
        api._flash_cmd("🔉 خفض الصوت")
        return True
    if _hit(("اكتم الصوت", "كتم الصوت", "ميوت")):
        sendinput.send_chord(["volmute"])
        api._flash_cmd("🔇 كتم الصوت")
        return True
    if _hit(("شغل الموسيقي", "وقف الموسيقي", "شغل الصوت", "وقف الصوت", "بلاي")):
        sendinput.send_chord(["playpause"])
        api._flash_cmd("⏯ تشغيل / إيقاف")
        return True
    if _hit(("لقطه شاشه", "صور الشاشه", "سكرين شوت")):
        sendinput.send_chord(["win", "shift", "s"])
        api._flash_cmd("📸 لقطة شاشة")
        return True
    if _hit(("سطح المكتب", "صغر الكل", "اخفي النوافذ")):
        sendinput.send_chord(["win", "d"])
        api._flash_cmd("🖥 سطح المكتب")
        return True
    if _hit(("اقفل الشاشه", "قفل الشاشه", "قفل الجهاز")):
        sendinput.lock_screen()
        api._flash_cmd("🔒 قفل الشاشة")
        return True
    if _hit(("التطبيق الاخر", "بدل التطبيق", "البرنامج التاني")):
        def _act() -> None:
            sendinput.send_chord(["alt", "tab"])
        _act()
        api._last_action = _act
        api._flash_cmd("🔁 تبديل التطبيق")
        return True
    if _hit(("تاني", "كرر", "كرر الامر", "عيد الامر", "مره تانيه")):
        if api._last_action is not None:
            api._last_action()
            api._flash_cmd("↻ تكرار الأمر")
            print("[cmd] تكرار آخر أمر ✓", flush=True)
            return True
        return False

    # --- إدارة النوافذ ---
    win_map = {
        ("كبر النافذه", "كبر الشاشه", "ملء الشاشه"): (["win", "up"], "⤢ تكبير النافذة"),
        ("صغر النافذه", "نزل النافذه"): (["win", "down"], "⤡ تصغير النافذة"),
        ("نص يمين", "ودي النافذه يمين", "اقسم يمين"): (["win", "right"], "◧ نصف يمين"),
        ("نص شمال", "نص يسار", "ودي النافذه شمال", "اقسم شمال"): (["win", "left"], "◨ نصف يسار"),
        ("اقفل النافذه", "اغلق النافذه", "اقفل البرنامج"): (["alt", "f4"], "✖ إغلاق النافذة"),
    }
    for phrases, (keys, lbl) in win_map.items():
        if _hit(phrases):
            sendinput.send_chord(keys)
            api._flash_cmd(lbl)
            return True

    # --- بحث صوتي مباشر: «دور على ...» ---
    find_q = _tail_after_prefix(text, norm, ("دور علي ", "ابحث عن "))
    if find_q:
        def _find(q: str = find_q) -> None:
            sendinput.send_chord(["ctrl", "f"])
            time.sleep(0.08)
            sendinput.type_text(q)
            sendinput.send_chord(["enter"])
        _find()
        api._last_action = _find
        api._flash_cmd(f"🔍 {find_q[:20]}")
        return True

    # --- ملاحظات صوتية فورية (محلّية في notes.txt بلا إنترنت) ---
    note_body = _tail_after_prefix(
        text,
        norm,
        ("سجل ملاحظه ", "اكتب ملاحظه ", "ملاحظه جديده ", "ضيف ملاحظه "),
    )
    if note_body:
        ndir = _notes_dir(api)
        if ndir is not None and storage.append_note(ndir, note_body) is not None:
            api._flash_cmd(f"📝 {note_body[:22]}")
            print(f"[notes] حُفظت ملاحظة: {note_body[:40]!r}", flush=True)
            return True
        return False
    if _hit(("افتح ملاحظاتي", "اعرض ملاحظاتي", "افتح الملاحظات")):
        ndir = _notes_dir(api)
        if ndir is not None and storage.open_notes_file(ndir):
            api._flash_cmd("📒 فتح الملاحظات")
            return True
        return False

    # --- تكبير / تصغير الخط ونسخ الكل ---
    zoom_map = {
        ("كبر الخط", "زود الخط"): (["ctrl", "="], "🔎 تكبير الخط"),
        ("صغر الخط", "نقص الخط"): (["ctrl", "-"], "🔎 تصغير الخط"),
        ("حجم عادي", "ارجع الحجم", "الحجم الطبيعي"): (["ctrl", "0"], "🔎 حجم عادي"),
    }
    for phrases, (keys, lbl) in zoom_map.items():
        if _hit(phrases):
            sendinput.send_chord(keys)
            api._last_action = lambda k=keys: sendinput.send_chord(k)
            api._flash_cmd(lbl)
            return True
    if _hit(("انسخ الكل", "انسخ كل النص", "حدد وانسخ")):
        def _copy_all() -> None:
            sendinput.send_chord(["ctrl", "a"])
            time.sleep(0.03)
            sendinput.send_chord(["ctrl", "c"])
        _copy_all()
        api._last_action = _copy_all
        api._flash_cmd("📋 نسخ الكل")
        return True

    # --- ترجمة سريعة للجملة ---
    tr_q = _tail_after_prefix(text, norm, ("ترجم ", "ترجملي "))
    if tr_q:
        import urllib.parse
        import webbrowser

        webbrowser.open(
            "https://translate.google.com/?sl=auto&tl=ar&text="
            + urllib.parse.quote_plus(tr_q)
        )
        api._flash_cmd(f"🌐 {tr_q[:20]}")
        return True

    # --- تحويل وتغليف النص المحدّد ---
    wrap_map = {
        "بين قوسين": ("(", ")"),
        "حطها بين قوسين": ("(", ")"),
        "بين تنصيص": ('"', '"'),
        "حطها بين تنصيص": ('"', '"'),
        "بين معقوفين": ("[", "]"),
    }
    if norm in wrap_map:
        pre, post = wrap_map[norm]
        system_actions.transform_selection(lambda s, a=pre, b=post: f"{a}{s}{b}")
        api._flash_cmd(f"{pre}…{post}")
        return True
    if _hit(("كله كابيتال", "حروف كبيره", "كابيتال")):
        system_actions.transform_selection(str.upper)
        api._flash_cmd("AA حروف كبيرة")
        return True
    if _hit(("كله صغير", "حروف صغيره")):
        system_actions.transform_selection(str.lower)
        api._flash_cmd("aa حروف صغيرة")
        return True
    if _hit(("شيل المسافات", "امسح المسافات")):
        system_actions.transform_selection(lambda s: s.replace(" ", ""))
        api._flash_cmd("⎵ بلا مسافات")
        return True

    # --- قراءة النص بصوت الجهاز ---
    if _hit(("اقرا ده", "اقرا النص", "اقراه")):
        sample = api._typed_text.strip()
        if sample:
            system_actions.speak_text(sample[-600:])
            api._flash_cmd("🗣 قراءة النص")
            return True

    # --- التاريخ والوقت ويوم الأسبوع الفوري ---
    time_map = {
        ("تاريخ اليوم", "التاريخ"): ("%Y-%m-%d", "📅"),
        ("الساعه كام", "الوقت"): ("%H:%M", "🕒"),
        ("التاريخ والوقت",): ("%Y-%m-%d %H:%M", "📅"),
    }
    for phrases, (fmt, icon) in time_map.items():
        if _hit(phrases):
            val = time.strftime(fmt)
            sendinput.type_text(val)
            api._last_written_len = len(val)
            api._flash_cmd(f"{icon} {val}")
            return True
    if _hit(("يوم ايه النهارده", "النهارده يوم ايه", "يوم الاسبوع")):
        val = system_actions.expand_placeholders("{weekday}")
        sendinput.type_text(val)
        api._last_written_len = len(val)
        api._flash_cmd(f"📅 {val}")
        return True

    # --- بحث مباشر في جوجل ومواقع شائعة ---
    for prefix in ("ابحث في جوجل عن ", "دور في جوجل علي ", "جوجل "):
        if norm.startswith(prefix):
            q = norm[len(prefix):].strip()
            if q:
                import urllib.parse
                import webbrowser

                webbrowser.open(
                    "https://www.google.com/search?q=" + urllib.parse.quote_plus(q)
                )
                api._flash_cmd(f"🌐 {q[:20]}")
                return True
    quick_sites = {
        "افتح يوتيوب": "https://www.youtube.com",
        "افتح واتساب": "https://web.whatsapp.com",
        "افتح جيميل": "https://mail.google.com",
        "افتح جيت هاب": "https://github.com",
    }
    if norm in quick_sites:
        import webbrowser

        webbrowser.open(quick_sites[norm])
        api._flash_cmd(f"🌐 {norm}")
        return True

    # --- حركات المؤشر والتحرير السريع ---
    nav_map = {
        "اول السطر": (["home"], "⇤ أول السطر"),
        "بدايه السطر": (["home"], "⇤ أول السطر"),
        "اخر السطر": (["end"], "⇥ آخر السطر"),
        "نهايه السطر": (["end"], "⇥ آخر السطر"),
        "اول الملف": (["ctrl", "home"], "⌂ أول الملف"),
        "اخر الملف": (["ctrl", "end"], "⌄ آخر الملف"),
        "صفحه فوق": (["pgup"], "⇞ صفحة فوق"),
        "صفحه تحت": (["pgdn"], "⇟ صفحة تحت"),
        "كلمه يمين": (["ctrl", "right"], "➡ كلمة يمين"),
        "كلمه يسار": (["ctrl", "left"], "⬅ كلمة يسار"),
        "احفظ الملف": (["ctrl", "s"], "💾 حفظ"),
        "اعد": (["ctrl", "y"], "↪ إعادة"),
        "سطر جديد فوق": (["ctrl", "shift", "enter"], "⬆ سطر فوق"),
    }
    if norm in nav_map:
        keys, lbl = nav_map[norm]
        sendinput.send_chord(keys)
        api._last_action = lambda k=keys: sendinput.send_chord(k)
        api._flash_cmd(lbl)
        return True
    if _hit(("امسح كل النص", "امسح الكل")):
        sendinput.send_chord(["ctrl", "a"])
        time.sleep(0.03)
        sendinput.send_chord(["delete"])
        api._last_written_len = 0
        api._flash_cmd("⌫ مسح الكل")
        return True
    if _hit(("تراجع مرتين",)):
        for _ in range(2):
            sendinput.send_chord(["ctrl", "z"])
        api._flash_cmd("↩ تراجع مرتين")
        return True
    if _hit(("سطرين",)):
        sendinput.send_chord(["enter"])
        sendinput.send_chord(["enter"])
        api._flash_cmd("⏎ سطرين")
        return True

    # --- محرّك القواعد الديناميكية (سلاسل · أرقام · تكرار · تبويب برقم · تهجئة) ---
    chain = grammar.resolve_chain(text)
    if chain is not None:
        for step_act in chain:
            _exec_grammar_action(api, step_act)
        summary = " ← ".join(a.label for a in chain[:3])
        api._flash_cmd(summary)
        print(f"[chain] تنفيذ {len(chain)} خطوات: {summary}", flush=True)
        return True

    gact = grammar.match_grammar(text)
    if gact is not None and _exec_grammar_action(api, gact):
        api._flash_cmd(gact.label)
        print(f"[grammar] {gact.label} ✓", flush=True)
        return True
    return False


def _flush_pending_as_text(api: Any, dest: Any, insert: Any) -> None:
    """كلام متابَع أثناء نافذة أمر معلّق → يُلغى الأمر ويُكتب النص المعلّق."""
    if api._cmd_timer is None:
        return
    api._cancel_pending_command_timer_only()
    pending, api._cmd_pending = api._cmd_pending, ""
    api._cmd_show, api._cmd_until = "", 0.0
    print("[cmd] كلام متابَع — أُلغي الأمر المعلّق وكتبه", flush=True)
    if pending:
        api._write_text(pending, dest, insert)


def dispatch_command(api: Any, text: str, dest: Any) -> None:
    """وضع الأوامر: الماوس/الشبكة ← النوم ← النظام ← الملفات ← الخاصة ← البرنامج ← العام."""
    from app import focus, user_commands

    api._cmd_buf = (api._cmd_buf + " " + text).strip()[-60:]
    src = api._cmd_buf if not api._grid.active else text
    if handle_mouse(api, src, allow_suffix=not api._grid.active):
        api._cmd_buf = ""
        return

    if handle_sleep_wake(api, text):
        api._cmd_buf = ""
        return

    if handle_system_and_smart(api, api._cmd_buf, allow_suffix=True):
        api._cmd_buf = ""
        return

    meta = commands.match_meta(api._cmd_buf, mode="command")
    if meta is not None:
        label, kind, value = meta
        api._cmd_buf = ""
        print(f"[cmd] أمر نظام مطابق: {label} ← {text!r}", flush=True)
        api._arm_pending(f"🔊 {label}", lambda: api._run_meta(kind, value))
        return

    title = focus.get_title(dest)
    ndir = _notes_dir(api)
    rhit = api._rules.match(
        api._cmd_buf,
        window_title=title,
        mode=api._mode,
        lang=api.current_lang,
        allow_suffix=True,
    )
    if rhit is not None:
        rlabel, ractions, rsrc = rhit
        api._cmd_buf = ""
        print(f"[rules] ({rsrc}) مطابق: {rlabel}", flush=True)
        api._arm_pending(
            f"📜 {rlabel}",
            lambda: user_commands.execute_user_actions(ractions, notes_dir=ndir),
        )
        return

    uhit = user_commands.match_user_command(
        api._cmd_buf, api._user_cmds, allow_suffix=True, window_title=title
    )
    if uhit is not None:
        ukey, uactions = uhit
        api._cmd_buf = ""
        print(f"[user-cmd] أمر خاص مطابق: {ukey} ← {text!r}", flush=True)
        api._arm_pending(
            f"⚡ {ukey}",
            lambda: user_commands.execute_user_actions(uactions, notes_dir=ndir),
        )
        return

    ahit = user_commands.match_app_command(api._cmd_buf, title, allow_suffix=True)
    if ahit is not None:
        pname, label, actions = ahit
        api._cmd_buf = ""
        print(f"[cmd] أمر ({pname}) مطابق: {label} ← {text!r}", flush=True)

        def _run_app_hit() -> None:
            with api._write_lock:
                ok = commands.execute(actions)
            print(f"[cmd] تنفيذ {label}: {'✓' if ok else '✗'}", flush=True)

        api._arm_pending(f"🎯 {label}", _run_app_hit)
        return

    hit = commands.match(api._cmd_buf)
    if hit is None:
        api._cmd_show = f"؟ {text.strip()[:24]}"
        api._cmd_until = time.time() + 1.2
        print(f"[cmd] غير مطابق: {api._cmd_buf!r}", flush=True)
        return

    label, actions = hit
    api._cmd_buf = ""
    print(f"[cmd] أمر مطابق: {label} ← {text!r} | هدف={dest!r}", flush=True)

    def _run_hit() -> None:
        with api._write_lock:
            ok = commands.execute(actions)
        if ok:
            api._last_action = lambda a=actions: commands.execute(a)
        print(f"[cmd] تنفيذ {label}: {'✓' if ok else '✗'}", flush=True)

    api._arm_pending(f"🎛 {label}", _run_hit)


def dispatch_code(api: Any, text: str, dest: Any, insert: Any) -> None:
    """وضع الكود: صيغ فورية وذات خطوتين + أوامر إنجليزية بنافذة إلغاء 400ms."""
    _flush_pending_as_text(api, dest, insert)

    meta = commands.match_meta(text, mode="code")
    if meta is not None:
        label, kind, value = meta
        api._cmd_pending = text
        print(f"[cmd] أمر نظام (كود) مطابق: {label} ← {text!r}", flush=True)
        api._arm_pending(f"🔊 {label}", lambda: api._run_meta(kind, value))
        return

    inline = formatters.match_inline_fmt(text)
    if inline is not None:
        fmt_name, out = inline
        api._fmt, api._fmt_until = "", 0.0
        api._flash_cmd(f"⌨ {fmt_name} → {out[:20]}")
        print(f"[fmt] صيغة فورية ({fmt_name}): {out!r}", flush=True)
        api._write_text(out, dest, insert)
        return

    name = formatters.match_fmt(text)
    if name:
        api._fmt = name
        api._fmt_until = time.time() + 3.0
        api._cmd_show = f"⌨ {name} →"
        api._cmd_until = time.time() + 3.0
        print(f"[fmt] الصيغة التالية: {name}", flush=True)
        return
    if api._fmt:
        if time.time() <= api._fmt_until:
            out = formatters.apply(api._fmt, text)
            api._fmt, api._fmt_until = "", 0.0
            api._cmd_show, api._cmd_until = "", 0.0
            print(f"[fmt] طُبّقت الصيغة: {out!r}", flush=True)
            api._write_text(out, dest, insert)
            return
        api._fmt, api._cmd_show, api._cmd_until = "", "", 0.0

    hit = commands.match(text, mode="code")
    if hit is None:
        api._write_text(text, dest, insert)
        return

    label, actions = hit
    api._cmd_pending = text
    print(f"[cmd] أمر كود مطابق: {label} ← {text!r}", flush=True)

    def _run_hit() -> None:
        with api._write_lock:
            ok = commands.execute(actions)
        print(f"[cmd] تنفيذ {label}: {'✓' if ok else '✗'}", flush=True)

    api._arm_pending(f"⌨ {label}", _run_hit)


def dispatch_dictate(api: Any, text: str, dest: Any, insert: Any) -> None:
    """وضع الإملاء: رموز وأوامر بنافذة إلغاء — وإلا كتابة حرفية."""
    from app import focus, user_commands

    _flush_pending_as_text(api, dest, insert)

    if handle_sleep_wake(api, text):
        return

    if api._snippets:
        snip = api._snippets.get(commands.normalize(text))
        if snip:
            expanded = system_actions.expand_placeholders(snip)
            print(f"[snip] اختصار مطابق ← {text!r}", flush=True)
            api._flash_cmd(f"⚡ {text.strip()[:20]}")
            api._write_text(expanded, dest, insert)
            return

    if handle_mouse(api, text, allow_suffix=False):
        return

    if handle_system_and_smart(api, text, allow_suffix=False):
        return

    title = focus.get_title(dest)
    ndir = _notes_dir(api)
    rhit = api._rules.match(
        text,
        window_title=title,
        mode=api._mode,
        lang=api.current_lang,
        allow_suffix=False,
    )
    if rhit is not None:
        rlabel, ractions, rsrc = rhit
        api._cmd_pending = text
        print(f"[rules] ({rsrc}) (إملاء) مطابق: {rlabel}", flush=True)
        api._arm_pending(
            f"📜 {rlabel}",
            lambda: user_commands.execute_user_actions(
                ractions,
                lambda s: api._write_text(s, dest, insert),
                notes_dir=ndir,
            ),
        )
        return

    uhit = user_commands.match_user_command(
        text, api._user_cmds, allow_suffix=False, window_title=title
    )
    if uhit is not None:
        ukey, uactions = uhit
        api._cmd_pending = text
        print(f"[user-cmd] أمر خاص (إملاء) مطابق: {ukey} ← {text!r}", flush=True)
        api._arm_pending(
            f"⚡ {ukey}",
            lambda: user_commands.execute_user_actions(
                uactions,
                lambda s: api._write_text(s, dest, insert),
                notes_dir=ndir,
            ),
        )
        return

    meta = commands.match_meta(text, mode="dictate")
    if meta is not None:
        label, kind, value = meta
        api._cmd_pending = text
        print(f"[cmd] أمر نظام (إملاء) مطابق: {label} ← {text!r}", flush=True)
        api._arm_pending(f"🔊 {label}", lambda: api._run_meta(kind, value))
        return

    hit = commands.match_symbol(text)
    if hit is not None:
        label, actions = hit
        api._cmd_pending = text
        print(f"[cmd] رمز مطابق: {label} ← {text!r} (نافذة إلغاء 400ms)", flush=True)
        api._arm_pending(
            f"🔣 {label}", lambda: api._run_symbol(actions, dest, insert)
        )
        return

    ahit = user_commands.match_app_command(text, title, allow_suffix=False)
    if ahit is not None:
        pname, label, actions = ahit
        api._cmd_pending = text
        print(f"[cmd] أمر ({pname}) مطابق: {label} ← {text!r}", flush=True)
        api._arm_pending(
            f"🎯 {label}", lambda: api._run_symbol(actions, dest, insert)
        )
        return

    api._write_text(text, dest, insert)
