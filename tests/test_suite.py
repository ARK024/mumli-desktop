"""اختبارات شاملة للوحدات الأساسية (مستقلة — تُشغَّل بـ `python tests/test_suite.py`)."""

from __future__ import annotations

import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from app import (  # noqa: E402
    asr,
    commands,
    formatters,
    grammar,
    hotkey,
    mouse,
    router,
    spacing,
    storage,
    system_actions,
    talon_rules,
    user_commands,
)


def test_grammar() -> None:
    # أرقام عربية/مصرية/إنجليزية/هندية
    assert grammar.parse_number("٣") == 3
    assert grammar.parse_number("تلات") == 3
    assert grammar.parse_number("five") == 5
    assert grammar.parse_number("99") == grammar.MAX_REPEAT

    g = grammar.match_grammar("امسح ٣ كلمات")
    assert g and g.keys == ("ctrl", "backspace") and g.count == 3, g
    g = grammar.match_grammar("امسح تلات كلمات")
    assert g and g.keys == ("ctrl", "backspace") and g.count == 3, g
    g = grammar.match_grammar("delete 4 words")
    assert g and g.keys == ("ctrl", "backspace") and g.count == 4, g
    g = grammar.match_grammar("تراجع ٣ مرات")
    assert g and g.keys == ("ctrl", "z") and g.count == 3, g
    g = grammar.match_grammar("undo twice")
    assert g and g.keys == ("ctrl", "z") and g.count == 2, g
    g = grammar.match_grammar("انزل ٥ سطور")
    assert g and g.keys == ("enter",) and g.count == 5, g
    g = grammar.match_grammar("امسح كلمتين")
    assert g and g.keys == ("ctrl", "backspace") and g.count == 2, g
    g = grammar.match_grammar("تبويب رقم 4")
    assert g and g.keys == ("ctrl", "4") and g.count == 1, g
    g = grammar.match_grammar("كرر 3 مرات")
    assert g and g.kind == "repeat_last" and g.count == 3, g
    g = grammar.match_grammar("حرف ميم")
    assert g and g.kind == "spell" and g.text == "م", g
    g = grammar.match_grammar("letter alpha")
    assert g and g.kind == "spell" and g.text == "a", g
    # أمان: الكلام العادي الذي يحتوي رقمًا لا يُخطف كأمر
    assert grammar.match_grammar("اشتريت 3 كتب جديدة") is None
    assert grammar.match_grammar("الساعة 5 مساء") is None

    # سلاسل الأوامر المتتابعة (آمنة ضد الجمل العادية)
    ch = grammar.resolve_chain("امسح كلمتين ثم انزل 3 سطور")
    assert ch and len(ch) == 2, ch
    assert ch[0].keys == ("ctrl", "backspace") and ch[0].count == 2
    assert ch[1].keys == ("enter",) and ch[1].count == 3
    ch2 = grammar.resolve_chain("انسخ ثم الصق")
    assert ch2 and [a.keys for a in ch2] == [("ctrl", "c"), ("ctrl", "v")], ch2
    ch3 = grammar.resolve_chain("delete 2 words then undo twice")
    assert ch3 and len(ch3) == 2, ch3
    assert grammar.resolve_chain("ذهبت إلى البيت ثم رجعت") is None
    assert grammar.resolve_chain("امسح كلمتين ثم أكلت تفاحة") is None


def test_spacing() -> None:
    sp = spacing.SmartSpacer()
    assert sp.format_chunk("مرحبا") == "مرحبا"
    assert sp.format_chunk("بكم") == " بكم"
    assert sp.format_chunk(".") == "."
    assert sp.format_chunk("كيف") == " كيف"
    assert sp.format_chunk("حالك  يا  صديقي ؟") == " حالك يا صديقي؟"
    sp.note_newline()
    assert sp.format_chunk("سطر") == "سطر"
    sp.reset()
    assert sp.format_chunk("(") == "("
    assert sp.format_chunk("تجربة") == "تجربة"
    assert sp.format_chunk(")") == ")"
    # انحدار من سجل ويندوز الحقيقي: مقاطع متتالية بلا مسافة كانت تلتصق
    sp.reset()
    assert sp.format_chunk("نفسيا") + sp.format_chunk("أحد يطلب.") == "نفسيا أحد يطلب."
    sp.reset()
    assert sp.format_chunk("التعليقات") + sp.format_chunk("أسفل الفيديو.") == (
        "التعليقات أسفل الفيديو."
    )


def test_storage() -> None:
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        assert storage.load_history(base) == []
        items = [{"time": "10:00", "text": f"نص {i}"} for i in range(25)]
        storage.save_history(base, items)
        loaded = storage.load_history(base)
        assert len(loaded) == storage.HISTORY_LIMIT
        assert loaded[0]["text"] == "نص 0"

    sn = storage.parse_snippets("إيميلي = test@example.com\nتوقيعي: أحمد")
    assert sn[commands.normalize("إيميلي")] == "test@example.com"
    assert sn[commands.normalize("توقيعي")] == "أحمد"

    rules = storage.parse_replacements("مملى = مُملي\nمُملي للكمبيوتر = مُملي للحاسوب")
    assert storage.apply_replacements("مملى", rules) == "مُملي"
    assert storage.apply_replacements("مُملي للكمبيوتر", rules) == "مُملي للحاسوب"


def test_commands_and_meta() -> None:
    assert commands.match("تمام انسخ", "command") is not None
    assert commands.match("حدد", "command") is None
    assert commands.match_symbol("انسح آخر كلمة")[1] == ["@ctrl+backspace"]
    assert commands.match_symbol("امسح السطر")[1] == ["@home", "@shift+end", "@backspace"]
    assert commands.match_symbol("امسح الكل")[1] == ["@ctrl+a", "@backspace"]
    assert commands.match_symbol("تحددي الكل")[1] == ["@ctrl+a"]
    assert commands.match_symbol("تحدد الكل")[1] == ["@ctrl+a"]
    assert commands.match_symbol("المبلغ يساوي مئة") is None
    assert commands.match_meta("arabic", "code")[1:3] == ("lang", "ar")
    assert commands.match_meta("إنجليزي", "dictate")[1:3] == ("lang", "en")
    assert commands.match_meta("إيكاف", "dictate")[1:3] == ("stop", "")
    assert commands.match_meta("I speak arabic", "dictate") is None


def test_mouse_user_subtitles_hotkey() -> None:
    assert mouse.parse_grid_digit("تسعة") == 9
    assert mouse.parse_grid_digit("ست") == 6
    assert mouse.parse_grid_digit("تلات") == 3
    assert mouse.parse_grid_digit("خمس") == 5
    r = mouse.subdivide_rect((0, 0, 900, 900), 5)
    assert mouse.rect_center(r) == (450, 450)

    uc = user_commands.parse_user_commands("افتح جوجل = url:https://google.com")
    assert user_commands.match_user_command("افتح حوجل", uc)[1] == ["url:https://google.com"]
    assert user_commands._open_url("file:///etc/passwd") is False
    assert user_commands.match_app_command("تبويب جديد", "Google Chrome")[0] == "متصفح"
    assert user_commands.match_app_command("علق السطر", "Google Chrome") is None

    segs = [{"start": 0.16, "end": 2.5, "text": "مرحبا"}]
    assert "00:00:00,160 --> 00:00:02,500" in asr.segments_to_srt(segs)
    assert asr.segments_to_vtt(segs).startswith("WEBVTT\n\n")
    assert hotkey.normalize_hotkey("F9") == "f9"


def test_system_actions_and_scoped_commands() -> None:
    out = system_actions.expand_placeholders(
        "تقرير {weekday} {date} ({year}-{month}-{day}) الساعة {time} — {clipboard}",
        clipboard_text="ملاحظة",
    )
    for token in ("{weekday}", "{date}", "{year}", "{month}", "{day}", "{time}", "{clipboard}"):
        assert token not in out, out
    assert out.endswith("— ملاحظة"), out
    assert system_actions.expand_placeholders("بلا متغيرات") == "بلا متغيرات"

    # اختبار إجراءات sleep و note داخل أوامر المستخدم
    with tempfile.TemporaryDirectory() as tmp:
        nd = Path(tmp)
        written: list[str] = []
        ok = user_commands.execute_user_actions(
            ["sleep:0.01", "note:اشتري لبن {year}", "مرحبا"],
            write_text_fn=written.append,
            notes_dir=nd,
        )
        assert ok is True
        assert written == ["مرحبا"]
        note_text = storage.notes_path(nd).read_text(encoding="utf-8")
        assert "اشتري لبن" in note_text and "{" not in note_text, note_text

    # أمان المنصات غير ويندوز (وعمل الدوال بلا أخطاء على ويندوز)
    if not sys.platform.startswith("win"):
        assert system_actions.is_power_saver() is False
        assert system_actions.set_power_throttling(True) is False
        assert system_actions.set_thread_priority(system_actions.THREAD_ABOVE_NORMAL) is False
        assert system_actions.get_process_priority() is None
    else:
        assert isinstance(system_actions.is_power_saver(), bool)
        assert isinstance(system_actions.set_power_throttling(True), bool)
        assert system_actions.set_power_throttling(False) in (True, False)
    assert system_actions.set_process_priority(None) is False

    # أوامر مخصّصة لكل برنامج بنطاقات [chrome] / [code]
    raw = """
    افتح جوجل = url:https://google.com
    [chrome]
    احفظ = @ctrl+s
    [code]
    احفظ = @ctrl+k
    """
    g, sc = user_commands.parse_user_commands_scoped(raw)
    assert "افتح جوجل" in g and "chrome" in sc and "code" in sc
    packed = user_commands.parse_user_commands(raw)
    assert user_commands.match_user_command("احفظ", packed, window_title="Google Chrome")[1] == [
        "@ctrl+s"
    ]
    assert user_commands.match_user_command(
        "احفظ", packed, window_title="main.py - Visual Studio Code"
    )[1] == ["@ctrl+k"]
    assert user_commands.match_user_command("احفظ", packed, window_title="Notepad") is None


def test_talon_rules_and_hot_reload() -> None:
    import os
    import time

    with tempfile.TemporaryDirectory() as tmp:
        d = Path(tmp) / "commands"
        reg = talon_rules.RuleRegistry(d)
        reg.ensure_dir_and_example()
        assert (d / "example.mumli").is_file()
        assert reg.reload() == 0  # المثال كلّه معلّق بـ #

        f = d / "browser.mumli"
        f.write_text(
            "app: chrome, edge\n"
            "mode: command, dictate\n"
            "---\n"
            "احفظ الصفحة: @ctrl+s\n"
            "دور في يوتيوب عن {text}: url:https://www.youtube.com/results?search_query={text_url}\n",
            encoding="utf-8",
        )
        assert reg.reload() == 2

        # يطابق داخل chrome فقط
        hit = reg.match("احفظ الصفحة", window_title="Google Chrome", mode="dictate")
        assert hit and hit[1] == ["@ctrl+s"] and hit[2] == "browser.mumli", hit
        assert reg.match("احفظ الصفحة", window_title="Notepad", mode="dictate") is None
        assert reg.match("احفظ الصفحة", window_title="Google Chrome", mode="code") is None

        # التقاط {text} مع ترميز الرابط {text_url}
        hit2 = reg.match(
            "دور في يوتيوب عن تعليم بايثون",
            window_title="Google Chrome",
            mode="command",
            clipboard_text="CLIP",
        )
        assert hit2 is not None, hit2
        assert hit2[1][0].startswith("url:https://www.youtube.com/results?search_query="), hit2
        assert "%D8%AA%D8%B9%D9%84%D9%8A%D9%85" in hit2[1][0], hit2

        # إعادة التحميل التلقائي فور تعديل الملف (Hot Reload)
        old_mtime = f.stat().st_mtime
        f.write_text(
            "---\n"
            "ملاحظة {text}: - {date}: {text} ({clipboard})\n",
            encoding="utf-8",
        )
        os.utime(f, (old_mtime + 2, old_mtime + 2))
        _ = time.time()
        hit3 = reg.match("ملاحظة تجربة جديدة", clipboard_text="مرجع")
        assert hit3 and "تجربة جديدة (مرجع)" in hit3[1][0], hit3
        assert "{date}" not in hit3[1][0]

        # منع قاعدة {text} عارية تبتلع كل الكلام
        assert talon_rules.parse_rule_text("{text}: @enter") == []

        # قوائم ديناميكية .list + بدائل (افتح|شغل) + فحص الأخطاء
        (d / "sites.list").write_text(
            "يوتيوب: https://www.youtube.com\n"
            "جيميل: https://mail.google.com\n",
            encoding="utf-8",
        )
        (d / "alt.mumli").write_text(
            "(افتح|شغل) {sites}: url:{sites}\n"
            "اليوم: اليوم هو {weekday} {year}\n"
            "سطر ناقص\n"
            "افتح {missing}: @enter\n"
            "رابط سيء: url:file:///etc/passwd\n",
            encoding="utf-8",
        )
        reg.reload(force=True)
        st = reg.stats
        assert st["lists"] == 1 and st["errors"] == 3, st

        h_alt1 = reg.match("افتح يوتيوب")
        h_alt2 = reg.match("شغل جيميل")
        assert h_alt1 and h_alt1[1] == ["url:https://www.youtube.com"], h_alt1
        assert h_alt2 and h_alt2[1] == ["url:https://mail.google.com"], h_alt2
        assert reg.match("افتح موقع غير موجود") is None


def test_formatters() -> None:
    assert formatters.camel("get user id") == "getUserId"
    assert formatters.pascal("get user id") == "GetUserId"
    assert formatters.snake("get user id") == "get_user_id"
    assert formatters.constant("api base url") == "API_BASE_URL"
    assert formatters.kebab("main header") == "main-header"
    assert formatters.dot_case("app config json") == "app.config.json"
    assert formatters.slash_path("src app main") == "src/app/main"
    assert formatters.smash("no spaces here") == "nospaceshere"
    assert formatters.quoted(" hello ") == '"hello"'
    assert formatters.paren(" x ") == "(x)"

    # مطابقة الكلمة المفردة (وضع الخطوتين) — عربي وإنجليزي
    assert formatters.match_fmt("camel") == "camelCase"
    assert formatters.match_fmt("سنيك") == "snake_case"
    assert formatters.match_fmt("ثابت") == "CONSTANT_CASE"
    assert formatters.match_fmt("دوت كيس") == "dot.case"
    assert formatters.match_fmt("كلمة عادية") is None

    # مطابقة الصيغة الفورية في جملة واحدة
    assert formatters.match_inline_fmt("snake get user id") == ("snake_case", "get_user_id")
    assert formatters.match_inline_fmt("constant api base url") == (
        "CONSTANT_CASE",
        "API_BASE_URL",
    )
    assert formatters.match_inline_fmt("dot case app config") == ("dot.case", "app.config")
    assert formatters.match_inline_fmt("path src app") == ("slash/path", "src/app")
    assert formatters.match_inline_fmt("كامل كيس my var") == ("camelCase", "myVar")
    assert formatters.match_inline_fmt("camel get user id.") == ("camelCase", "getUserId")
    # أمان: الجمل العادية والكلمة المفردة لا تُمسّ
    assert formatters.match_inline_fmt("snake") is None
    assert formatters.match_inline_fmt("hello world") is None
    assert formatters.match_inline_fmt("مرحبا يا صديقي") is None


def test_router() -> None:
    class FakeGrid:
        def __init__(self) -> None:
            self.active = False
            self.events: list[tuple[str, object]] = []

        def show(self) -> None:
            self.active = True
            self.events.append(("show", None))

        def hide(self) -> None:
            self.active = False
            self.events.append(("hide", None))

        def zoom(self, digit: int) -> None:
            self.events.append(("zoom", digit))

        def reset(self) -> None:
            self.events.append(("reset", None))

        def click_center(self, button: str = "left", double: bool = False) -> None:
            self.events.append(("click_center", (button, double)))
            self.active = False

    class FakeApi:
        def __init__(self) -> None:
            self._sleeping = False
            self._grid = FakeGrid()
            self._cmd_show = ""
            self._cmd_until = 0.0
            self.events: list[tuple[str, object]] = []

        def _flash_cmd(self, label: str, secs: float = 1.6) -> None:
            self._cmd_show = label
            self.events.append(("flash", label))

        def _tray_notify(self, title: str, body: str) -> None:
            self.events.append(("notify", title))

        def _cancel_pending_command(self) -> None:
            self.events.append(("cancel", None))

        def _run_meta(self, kind: str, value: str) -> None:
            self.events.append(("meta", (kind, value)))

    # دورة النوم / الاستيقاظ / الإيقاف أثناء النوم
    api = FakeApi()
    assert router.handle_sleep_wake(api, "كلام عادي") is False
    assert router.handle_sleep_wake(api, "نام") is True and api._sleeping is True
    assert router.handle_sleep_wake(api, "أي كلام يُتجاهل") is True and api._sleeping is True
    assert router.handle_sleep_wake(api, "اصحى") is True and api._sleeping is False
    assert router.handle_sleep_wake(api, "نوم") is True and api._sleeping is True
    assert router.handle_sleep_wake(api, "إيقاف") is True and api._sleeping is False
    assert ("meta", ("stop", "")) in api.events

    # دورة شبكة الماوس: فتح ← تقريب ← إعادة ← نقر ← إغلاق
    api2 = FakeApi()
    assert router.handle_mouse(api2, "الشبكة") is True and api2._grid.active is True
    assert router.handle_mouse(api2, "خمسة") is True
    assert router.handle_mouse(api2, "رجع") is True
    assert router.handle_mouse(api2, "اضغط") is True and api2._grid.active is False
    assert router.handle_mouse(api2, "الشبكة") is True and api2._grid.active is True
    assert router.handle_mouse(api2, "اقفل الشبكة") is True and api2._grid.active is False
    assert api2._grid.events == [
        ("show", None),
        ("zoom", 5),
        ("reset", None),
        ("click_center", ("left", False)),
        ("show", None),
        ("hide", None),
    ], api2._grid.events


def test_dispatchers_and_notes() -> None:
    import threading

    with tempfile.TemporaryDirectory() as tmp:
        nd = Path(tmp)
        empty_rules = talon_rules.RuleRegistry(nd / "commands")

        class FakeRouterApi:
            def __init__(self) -> None:
                self._sleeping = False
                self._grid = type("G", (), {"active": False})()
                self._cmd_show = ""
                self._cmd_until = 0.0
                self._cmd_buf = ""
                self._cmd_timer = None
                self._cmd_pending = ""
                self._fmt = ""
                self._fmt_until = 0.0
                self._mode = "code"
                self.current_lang = "en"
                self._snippets = {commands.normalize("توقيعي"): "تحياتي — {weekday}"}
                self._rules = empty_rules
                self._user_cmds: dict[str, list[str]] = {}
                self._notes_dir = nd
                self._last_written_len = 0
                self._last_action = None
                self._write_lock = threading.Lock()
                self.written: list[str] = []
                self.armed: list[str] = []
                self.flashed: list[str] = []

            def _flash_cmd(self, label: str, secs: float = 1.6) -> None:
                self._cmd_show = label
                self.flashed.append(label)

            def _tray_notify(self, title: str, body: str) -> None:
                pass

            def _cancel_pending_command(self) -> None:
                pass

            def _cancel_pending_command_timer_only(self) -> None:
                self._cmd_timer = None

            def _arm_pending(self, show: str, run: object) -> None:
                self.armed.append(show)
                self._cmd_timer = object()

            def _write_text(self, text: str, dest: object, insert: object) -> None:
                self.written.append(text)

            def _run_meta(self, kind: str, value: str) -> None:
                pass

            def _run_symbol(self, actions: list[str], dest: object, insert: object) -> None:
                pass

        api = FakeRouterApi()
        # وضع الكود: صيغة فورية + صيغة من خطوتين + إلغاء أمر معلّق بالكلام المتابع
        router.dispatch_code(api, "snake get user id", None, None)
        assert api.written[-1] == "get_user_id", api.written
        router.dispatch_code(api, "constant", None, None)
        assert api._fmt == "CONSTANT_CASE"
        router.dispatch_code(api, "api base url", None, None)
        assert api.written[-1] == "API_BASE_URL", api.written
        # محاكاة كلام متابَع يلغي أمرًا معلّقًا ويكتب النص المعلّق
        api._cmd_timer = object()
        api._cmd_pending = "run"
        router.dispatch_code(api, "fast", None, None)
        assert api.written[-2:] == ["run", "fast"], api.written

        # وضع الإملاء: اختصار نصي مع {weekday} + حفظ ملاحظة صوتية فورية بالتاء المربوطة
        api._mode = "dictate"
        api.current_lang = "ar"
        api.written.clear()
        router.dispatch_dictate(api, "توقيعي", None, None)
        assert len(api.written) == 1 and api.written[0].startswith("تحياتي — "), api.written
        assert "{weekday}" not in api.written[0]
        router.dispatch_dictate(api, "سجل ملاحظة مراجعة الخطة غدًا", None, None)
        saved = storage.notes_path(nd).read_text(encoding="utf-8")
        assert "مراجعة الخطة غدًا" in saved, saved

        # وضع الأوامر: لا يكتب الكلام غير المطابق ويعرضه فقط
        api._mode = "command"
        api.written.clear()
        router.dispatch_command(api, "كلمة غير مفهومة", None)
        assert api.written == [] and api._cmd_show.startswith("؟"), api._cmd_show


def test_quick_command_builder_and_backup() -> None:
    act, err = user_commands.build_command_action("url", "youtube.com")
    assert act == "url:https://youtube.com" and err == ""
    assert user_commands.build_command_action("url", "not a url")[0] is None
    assert user_commands.build_command_action("keys", "Ctrl+Shift+T")[0] == "@ctrl+shift+t"
    assert user_commands.build_command_action("app", "notepad")[0] == "app:notepad"
    assert user_commands.build_command_action("note", "شراء لبن")[0] == "note:شراء لبن"
    assert user_commands.build_command_action("text", "تحياتي")[0] == "تحياتي"

    raw = ""
    raw = user_commands.append_command_line(raw, "افتح كروم", "app:chrome")
    raw = user_commands.append_command_line(raw, "احفظ", "@ctrl+s", scope="chrome")
    raw = user_commands.append_command_line(raw, "توقيعي", "تحياتي")  # يُوضع قبل [chrome]
    entries = user_commands.list_command_entries(raw)
    assert [e["phrase"] for e in entries] == ["افتح كروم", "توقيعي", "احفظ"], entries
    assert entries[1]["scope"] == "" and entries[2]["scope"] == "chrome"

    # حذف آخر أمر داخل [chrome] يُنظّف العنوان الفارغ تلقائيًا
    trimmed = user_commands.remove_command_line(raw, int(entries[2]["line"]))
    assert "[chrome]" not in trimmed, trimmed
    assert "توقيعي = تحياتي" in trimmed

    with tempfile.TemporaryDirectory() as tmp:
        p = Path(tmp) / "backup"
        saved = storage.write_backup_json(p, {"lang": "ar", "speed": "fast"})
        assert saved.endswith(".json")
        data, berr = storage.read_backup_json(Path(saved))
        assert berr == "" and data == {"lang": "ar", "speed": "fast"}


def test_asr_accuracy_helpers() -> None:
    import os

    old_beam = os.environ.pop("MUMLI_BEAM", None)
    old_langs = os.environ.pop("MUMLI_LANGS", None)
    try:
        assert asr.effective_beam() == 1
        assert asr.effective_beam(hotwords="مُملي") == 4
        assert asr.effective_beam(prefer_quality=True) == 4
        assert asr.effective_beam(beam=2, hotwords="مُملي") == 2
        os.environ["MUMLI_BEAM"] = "1"
        assert asr.effective_beam(hotwords="مُملي", prefer_quality=True) == 1
        os.environ.pop("MUMLI_BEAM", None)

        assert asr.resolve_langs("ar") == "ar"
        assert asr.resolve_langs("ar", dialect="ar-EG") == "ar-EG"
        assert asr.resolve_langs("ar", dialect="ar,ar-EG") == "ar,ar-EG"
        assert asr.resolve_langs("en", dialect="ar-EG") == "en"
        os.environ["MUMLI_LANGS"] = "auto"
        assert asr.resolve_langs("ar", dialect="ar-EG") is None
    finally:
        if old_beam is not None:
            os.environ["MUMLI_BEAM"] = old_beam
        else:
            os.environ.pop("MUMLI_BEAM", None)
        if old_langs is not None:
            os.environ["MUMLI_LANGS"] = old_langs
        else:
            os.environ.pop("MUMLI_LANGS", None)


def test_office_and_libreoffice_profiles() -> None:
    from app import sendinput

    # ترتيب الكشف: Calc و Impress قبل LibreOffice العام، ولا يخطئ في Windows Calculator
    assert user_commands.detect_profile("Untitled 1 - LibreOffice Calc")[0] == "جداول"
    assert user_commands.detect_profile("Book1.xlsx - Excel")[0] == "جداول"
    assert user_commands.detect_profile("Untitled 1 - LibreOffice Impress")[0] == "عروض"
    assert user_commands.detect_profile("Deck.pptx - PowerPoint")[0] == "عروض"
    assert user_commands.detect_profile("Untitled 1 - LibreOffice Writer")[0] == "مستندات"
    assert user_commands.detect_profile("Document1 - Word")[0] == "مستندات"
    assert user_commands.detect_profile("Calculator") is None

    # مطابقة أوامر حقيقية في كل حزمة
    assert user_commands.match_app_command("عنوان رئيسي", "Document1 - Word")[2] == [
        "@ctrl+alt+1"
    ]
    assert user_commands.match_app_command("قائمة نقطية", "Report - LibreOffice Writer")[2] == [
        "@ctrl+shift+l"
    ]
    assert user_commands.match_app_command("عدل الخلية", "Sheet1 - Excel")[2] == ["@f2"]
    assert user_commands.match_app_command("جمع تلقائي", "Data - LibreOffice Calc")[2] == ["@alt+="]
    assert user_commands.match_app_command("شريحة جديدة", "Talk - PowerPoint")[2] == ["@ctrl+m"]
    assert user_commands.match_app_command("ابدأ العرض", "Slides - LibreOffice Impress")[2] == [
        "@f5"
    ]
    assert user_commands.match_app_command("نسق الكود", "main.py - Visual Studio Code")[2] == [
        "@shift+alt+f"
    ]
    assert user_commands.match_app_command("نقطة توقف", "app.py - Cursor")[2] == ["@f9"]
    assert user_commands.match_app_command("اذهب للتعريف", "main.py - Visual Studio Code")[2] == [
        "@f12"
    ]
    assert user_commands.match_app_command("احفظ الكل", "main.py - Visual Studio Code")[2] == [
        "@ctrl+k",
        "@s",
    ]
    assert user_commands.match_app_command("محاذاة للمنتصف", "Document1 - Word")[2] == ["@ctrl+e"]
    assert user_commands.match_app_command("محاذا للمنتصف", "Report - LibreOffice Writer")[2] == [
        "@ctrl+e"
    ]

    # التأكد أن كل مفتاح في كل حزمة برامج موجود فعليًا داخل sendinput.VK
    for pname, _kws, cmds in user_commands.APP_PROFILES:
        for label, _aliases, actions in cmds:
            for act in actions:
                if act.startswith("@"):
                    for k in act[1:].split("+"):
                        assert k.lower() in sendinput.VK, (
                            f"مفتاح غير معروف {k!r} في {pname}/{label}"
                        )
    # التأكد أيضًا من أرقام التبويبات (ctrl+1..9)
    for d in "123456789":
        assert d in sendinput.VK


def test_reformat_space_and_context_hints() -> None:
    from app import asr, router, spacing

    # 1) إعادة تنسيق النص
    assert spacing.reformat_text("مرحبا   بكم ،  كيف   حالك ؟") == "مرحبا بكم، كيف حالك؟"
    assert spacing.reformat_text("افتح ملفmain واكتب 3.14!") == "افتح ملف main واكتب 3.14!"
    assert spacing.reformat_text("س1.س2.س3.س4.", "paragraph") == "س1. س2. س3.\n\nس4."
    assert spacing.reformat_text("سطر أول\n\nسطر ثاني", "single_line") == "سطر أول سطر ثاني"
    assert spacing.reformat_text(" ( تجربة ) ") == "(تجربة)"

    # 2) أمر المسافة لا يُحذف من SmartSpacer
    assert commands.match_symbol("مسافة")[1] == ["@space"]
    assert commands.match_symbol("سبيس")[1] == ["@space"]
    assert commands.match("سبيس", mode="command")[1] == ["@space"]
    assert commands.match("space", mode="code")[1] == ["@space"]

    # 3) دمج الكلمات الخاصة وتلميحات السياق حسب الوضع
    merged = asr.merge_hotwords("مُملي، GitHub", commands.context_hints("command"))
    assert merged is not None
    items = merged.splitlines()
    assert items[0] == "مُملي" and items[1] == "GitHub"
    assert len(items) == len({x.lower() for x in items})
    assert "camel" in commands.context_hints("code")
    assert "مسافة" in commands.context_hints("dictate")

    # 4) أمر إعادة التنسيق الصوتي في الموجّه (مع محاكاة transform_selection)
    seen: list[str] = []
    orig_tf = router.system_actions.transform_selection
    try:
        router.system_actions.transform_selection = lambda fn: seen.append(
            fn("مرحبا   بكم ،كيف   حالك ؟")
        ) or True

        class _Dummy:
            _last_action = None

            def _flash_cmd(self, _label: str) -> None:
                pass

        assert router.handle_system_and_smart(_Dummy(), "نسق النص")
        assert seen == ["مرحبا بكم، كيف حالك؟"]
    finally:
        router.system_actions.transform_selection = orig_tf


def test_improvements_regression() -> None:
    import os

    from app import (
        __version__,
        audio,
        config,
        live,
        sendinput,
        tray,
    )

    # 1) مصدر واحد للإصدار + استيراد tray/hotkey بأمان خارج ويندوز
    assert __version__ == config.VERSION == "1.0.0"
    assert hasattr(tray, "Tray")
    assert hotkey.parse_hotkey("ctrl+shift+space") is not None
    assert hotkey.parse_hotkey("a") is None  # رفض حرف عادي بدون modifier
    assert hotkey.normalize_hotkey("Ctrl+Shift+Space") == "ctrl+shift+space"

    # 2) كتابة ذرّية للإعدادات وفحص مخاطر النسخة الاحتياطية
    with tempfile.TemporaryDirectory() as tmp:
        p = Path(tmp) / "settings.json"
        assert storage.save_settings_patch(p, {"lang": "en", "speed": "balanced"})
        assert storage.load_settings(p) == {"lang": "en", "speed": "balanced"}
        p_bak = Path(tmp) / "bak.json"
        p_bak.write_text(
            '{"lang":"ar","unknown":"x","user_commands":"evil = app:C:\\\\bad.bat"}',
            encoding="utf-8",
        )
        cleaned, err = storage.read_backup_json(p_bak)
        assert err == "" and cleaned is not None and "unknown" not in cleaned
        assert storage.inspect_backup_risks(cleaned) == ["C:\\bad.bat"]

    # 3) SendInput: أزواج UTF-16LE للإيموجي والمفاتيح الممتدّة
    codes = sendinput._unicode_codes("مرحبا😀")
    assert len(codes) == 5 + 2  # الإيموجي = زوج surrogate
    assert "pgup" in sendinput._EXTENDED_KEYS and "delete" in sendinput._EXTENDED_KEYS

    # 4) talon_rules & user_commands: أوقات 10:30 وفواصل مهرَّبة وحماية _open_app
    rules = talon_rules.parse_rule_text("موقعي = الساعه 10:30\nتحية = Hello\\, world!, @enter")
    assert len(rules) == 2
    assert rules[0].actions == ("الساعه 10:30",)
    assert rules[1].actions == ("Hello, world!", "@enter")
    uc_escaped = user_commands.parse_user_commands("greeting = Hello\\, world!, @enter")
    assert uc_escaped[commands.normalize("greeting")] == ["Hello, world!", "@enter"]
    assert user_commands._open_app("C:\\evil\\run.bat") is False
    assert user_commands._open_app("cmd") is False
    os.environ["MUMLI_ALLOW_CUSTOM_APPS"] = "1"
    try:
        assert user_commands._open_app("C:\\evil\\run.bat") is False  # امتداد محظور دومًا
    finally:
        os.environ.pop("MUMLI_ALLOW_CUSTOM_APPS", None)

    # 5) detect_profile بحدود الكلمات (لا تطابق Barcode/Password/Stylesheets)
    assert user_commands.detect_profile("Barcode Scanner") is None
    assert user_commands.detect_profile("Password Manager") is None
    assert user_commands.detect_profile("Stylesheets Editor") is None
    assert user_commands.detect_profile("main.py - Visual Studio Code")[0] == "برمجة"

    # 6) commands: إزالة تعارض pound وصيغة @ الصحيحة
    assert commands.match("pound", mode="code")[1] == ["£"]
    assert commands.match("hash", mode="code")[1] == ["#"]
    assert commands.match_symbol("آت")[1] == ["@"]

    # 7) formatters: فاصلة بعد اسم الصيغة
    assert formatters.match_inline_fmt("snake, get user id") == ("snake_case", "get_user_id")

    # 8) spacing: حماية الروابط والإيميلات وأسماء الملفات والإصدارات
    assert spacing.reformat_text("راجع https://example.com/a.b وmain.py وtest@x.com وv1.2.3") == (
        "راجع https://example.com/a.b وmain.py وtest@x.com وv1.2.3"
    )
    spaced_line = "راجع https://example.com/a.b و main.py و test@x.com و v1.2.3"
    assert spacing.reformat_text(spaced_line) == spaced_line

    # 9) grammar.resolve_chain: دعم أوامر وضع الأوامر
    ch = grammar.resolve_chain("تبويب جديد ثم اغلق تبويب")
    assert ch and [a.keys for a in ch] == [("ctrl", "t"), ("ctrl", "w")], ch

    # 10) router: _trim_words + وضع الكود يدعم .mumli + أولوية المستخدم + نافذة الأوامر الخطرة
    assert router._trim_words("واحد اثنين ثلاثة أربعة خمسة ستة سبعة ثمانية تسعة", 4) == (
        "ستة سبعة ثمانية تسعة"
    )
    with tempfile.TemporaryDirectory() as tmp:
        nd = Path(tmp)
        cdir = nd / "commands"
        cdir.mkdir()
        (cdir / "custom.mumli").write_text(
            "mode: code, dictate\n---\nتوقيعي: Ahmed\n", encoding="utf-8"
        )
        reg = talon_rules.RuleRegistry(cdir)
        reg.reload(force=True)
        armed: list[str] = []

        class _Api:
            _mode = "code"
            current_lang = "en"
            _rules = reg
            _user_cmds: dict[str, list[str]] = {}
            _notes_dir = nd
            _snippets: dict[str, str] = {}
            _sleeping = False
            _grid = type("G", (), {"active": False})()
            _cmd_timer = None
            _cmd_pending = ""
            _fmt = ""
            _fmt_until = 0.0
            _cmd_show = ""
            _cmd_until = 0.0
            _last_written_len = 0
            _last_action = None

            def _cancel_pending_command_timer_only(self) -> None:
                self._cmd_timer = None

            def _flash_cmd(self, label: str, secs: float = 1.6) -> None:
                self._cmd_show = label

            def _arm_pending(self, show: str, run: object) -> None:
                armed.append(show)
                self._cmd_timer = object()

            def _write_text(self, t: str, d: object, i: object) -> None:
                pass

        ap = _Api()
        router.dispatch_code(ap, "توقيعي", None, None)
        assert any("توقيعي" in s for s in armed), armed

        ap._mode = "dictate"
        armed.clear()
        router.dispatch_dictate(ap, "اقفل الشاشة", None, None)
        assert any("قفل الشاشة" in s for s in armed), armed

        # فحص تحذير عدم وجود نص محدد في transform_selection
        orig_tf = router.system_actions.transform_selection
        try:
            router.system_actions.transform_selection = lambda _fn: False
            assert router.handle_system_and_smart(ap, "كله كابيتال")
            assert "لم يُحدَّد" in ap._cmd_show
        finally:
            router.system_actions.transform_selection = orig_tf

    # 11) LiveDictation.clear() يمسح _new أيضًا
    ld = live.LiveDictation(None)  # type: ignore[arg-type]
    ld.committed = [{"text": "مرحبا"}]
    ld._new = ["مرحبا"]
    ld.clear()
    assert ld.committed == [] and ld.drain_new_chunks() == []

    # 12) audio: فك ترميز متدفّق + خطأ واضح لملف مفقود
    sample = ROOT / "tests" / "sample_ar.mp3"
    if sample.is_file():
        chunks = list(audio.iter_audio_chunks(sample, chunk_seconds=3.0))
        assert len(chunks) >= 2 and sum(c.size for c in chunks) > 16000
    try:
        audio.load_audio(ROOT / "does_not_exist_123.mp3")
        raise AssertionError("يجب رفع FileNotFoundError")
    except FileNotFoundError:
        pass


def main() -> None:
    tests = [
        test_grammar,
        test_spacing,
        test_storage,
        test_commands_and_meta,
        test_mouse_user_subtitles_hotkey,
        test_system_actions_and_scoped_commands,
        test_talon_rules_and_hot_reload,
        test_formatters,
        test_router,
        test_dispatchers_and_notes,
        test_quick_command_builder_and_backup,
        test_asr_accuracy_helpers,
        test_office_and_libreoffice_profiles,
        test_reformat_space_and_context_hints,
        test_improvements_regression,
    ]
    for fn in tests:
        fn()
        print(f"✓ {fn.__name__}")
    print(f"✅ نجحت كل الاختبارات ({len(tests)}/{len(tests)})")


if __name__ == "__main__":
    main()
