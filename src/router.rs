//! موجّه الأوامر الصوتية (إملاء · أوامر · كود) — بدون أي أقفال متداخلة (لا deadlock أبدًا).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::catalog::CommandOverrides;
use crate::commands::{self, normalize};
use crate::config::Settings;
use crate::formatters;
use crate::grammar::{self, GrammarAction, GrammarKind};
use crate::spacing::SmartSpacer;
use crate::storage::{self, append_note, expand_placeholders};
use crate::talon_rules::RuleRegistry;
use crate::ui_hints::{self, HintClickMode, UiHintsState};
use crate::user_commands::{self, UserCmd};
use crate::win32;

#[derive(Debug, Clone)]
pub enum RouterSideEffect {
    SetMode(&'static str),
    SetLang(&'static str),
    StopDictation,
    ShowWindow,
    HideWindow,
    ReloadConfig,
    GridUpdate(crate::mouse_grid::MouseGridState),
    HintsUpdate(UiHintsState),
    Notify(String, String),
}

struct PendingCmd {
    due: Instant,
    text: String,
    run: Box<dyn FnOnce(&mut Router) -> Option<RouterSideEffect> + Send>,
}

pub struct Router {
    pub mode: String,
    pub lang: String,
    pub sleeping: bool,
    pub spacer: SmartSpacer,
    pub typed_chars: usize,
    pub typed_text: String,
    pub last_written_len: usize,
    pub last_written_text: String,
    pub cmd_buf: String,
    pub fmt_pending: Option<(&'static str, Instant)>,
    pub notes_dir: PathBuf,
    pub rules: RuleRegistry,
    pub overrides: CommandOverrides,
    pub user_cmds: Vec<UserCmd>,
    pub snippets: Vec<(String, String)>,
    pub autofix: Vec<(String, String)>,
    pub grid: crate::mouse_grid::MouseGridState,
    pub hints: UiHintsState,
    last_chord: Option<Vec<String>>,
    last_scroll: Option<i32>,
    pending: Option<PendingCmd>,
}

impl Router {
    pub fn new(settings: &Settings, notes_dir: PathBuf) -> Self {
        let mut rules = RuleRegistry::new(notes_dir.join("commands"));
        rules.reload(true);
        let overrides = CommandOverrides::load(&notes_dir);
        Self {
            mode: settings.mode.clone(),
            lang: settings.lang.clone(),
            sleeping: false,
            spacer: SmartSpacer::default(),
            typed_chars: 0,
            typed_text: String::new(),
            last_written_len: 0,
            last_written_text: String::new(),
            cmd_buf: String::new(),
            fmt_pending: None,
            notes_dir,
            rules,
            overrides,
            user_cmds: user_commands::parse_user_commands(&settings.user_commands),
            snippets: storage::parse_snippets(&settings.snippets),
            autofix: storage::parse_replacements(&settings.autofix),
            grid: crate::mouse_grid::MouseGridState::default(),
            hints: UiHintsState::default(),
            last_chord: None,
            last_scroll: None,
            pending: None,
        }
    }

    pub fn reload_config(&mut self, settings: &Settings) {
        self.rules.reload(true);
        self.overrides = CommandOverrides::load(&self.notes_dir);
        self.user_cmds = user_commands::parse_user_commands(&settings.user_commands);
        self.snippets = storage::parse_snippets(&settings.snippets);
        self.autofix = storage::parse_replacements(&settings.autofix);
    }

    pub fn reset_session(&mut self) {
        self.sleeping = false;
        self.spacer.reset();
        self.typed_chars = 0;
        self.typed_text.clear();
        self.last_written_len = 0;
        self.last_written_text.clear();
        self.cmd_buf.clear();
        self.grid.close();
        self.hints.close();
        self.fmt_pending = None;
        self.pending = None;
    }

    pub fn cancel_pending(&mut self) {
        self.pending = None;
        self.fmt_pending = None;
    }

    /// يُستدعى دوريًا (كل ~50ms) لتنفيذ أي أمر معلّق انتهت نافذة الـ 400ms له.
    pub fn tick(&mut self) -> Option<RouterSideEffect> {
        let due = self.pending.as_ref().map(|p| p.due)?;
        if Instant::now() < due {
            return None;
        }
        let pending = self.pending.take()?;
        (pending.run)(self)
    }

    fn arm_pending(
        &mut self,
        text: &str,
        run: impl FnOnce(&mut Router) -> Option<RouterSideEffect> + Send + 'static,
    ) {
        self.pending = Some(PendingCmd {
            due: Instant::now() + Duration::from_millis(400),
            text: text.to_string(),
            run: Box::new(run),
        });
    }

    fn flush_pending_as_text(&mut self) {
        if let Some(p) = self.pending.take()
            && !p.text.is_empty()
        {
            self.write_text(&p.text);
        }
    }

    pub fn write_text(&mut self, text: &str) {
        let fixed = if self.autofix.is_empty() {
            text.to_string()
        } else {
            storage::apply_replacements(text, &self.autofix)
        };
        let out = self.spacer.format_chunk(&fixed);
        if out.is_empty() {
            return;
        }
        if win32::type_text(&out) {
            self.typed_chars += out.chars().count();
            self.typed_text.push_str(&out);
            self.last_written_len = out.chars().count();
            self.last_written_text = out;
            storage::log_line(&format!(
                "[vk] SendInput OK: +{} حرف (الإجمالي={})",
                self.last_written_len, self.typed_chars
            ));
        } else {
            storage::log_line(&format!(
                "[vk] SendInput فشل (len={})",
                out.chars().count()
            ));
        }
    }

    fn run_actions(&mut self, actions: &[String]) {
        for act in actions {
            if let Some(spec) = act.strip_prefix('@') {
                let keys: Vec<String> = spec
                    .split('+')
                    .filter(|k| !k.is_empty())
                    .map(|k| k.to_string())
                    .collect();
                win32::send_chord(&keys);
                if keys.as_slice() == ["space"] {
                    self.spacer.note_space();
                    self.typed_chars += 1;
                    self.typed_text.push(' ');
                    self.last_written_len = 1;
                } else if keys.as_slice() == ["enter"] {
                    self.spacer.note_newline();
                }
                self.last_chord = Some(keys);
            } else {
                self.write_text(act);
            }
        }
    }

    fn exec_grammar(&mut self, act: &GrammarAction) -> bool {
        match act.kind {
            GrammarKind::Spell => {
                if win32::type_text(&act.text) {
                    self.last_written_len = act.text.chars().count();
                    self.typed_chars += self.last_written_len;
                    self.typed_text.push_str(&act.text);
                    self.spacer.last_char = act.text.chars().last();
                    return true;
                }
                false
            }
            GrammarKind::RepeatLast => {
                if let Some(keys) = self.last_chord.clone() {
                    for _ in 0..act.count {
                        win32::send_chord(&keys);
                    }
                    return true;
                }
                if let Some(step) = self.last_scroll {
                    for _ in 0..act.count {
                        win32::scroll(step);
                    }
                    return true;
                }
                false
            }
            GrammarKind::Scroll => {
                let step = if act.keys.first().map(String::as_str) == Some("down") {
                    -5
                } else {
                    5
                };
                for _ in 0..act.count {
                    win32::scroll(step);
                }
                self.last_scroll = Some(step);
                self.last_chord = None;
                true
            }
            GrammarKind::Chord => {
                for _ in 0..act.count {
                    win32::send_chord(&act.keys);
                }
                if act.keys.as_slice() == ["enter"] {
                    self.spacer.note_newline();
                } else if act.keys.as_slice() == ["space"] {
                    self.spacer.note_space();
                    self.typed_chars += 1;
                    self.typed_text.push(' ');
                }
                self.last_chord = Some(act.keys.clone());
                self.last_scroll = None;
                true
            }
        }
    }

    fn handle_sleep_wake(&mut self, text: &str) -> Option<RouterSideEffect> {
        let norm = normalize(text);
        if self.sleeping {
            if matches!(norm.as_str(), "اصحي" | "استيقظ" | "ارجع" | "كمل" | "استانف" | "صحيني") {
                self.sleeping = false;
                return Some(RouterSideEffect::Notify("استيقظ مُملي".into(), "عاد للكتابة".into()));
            }
            if matches!(norm.as_str(), "ايقاف" | "وقف الاملاء" | "ايقاف الاملاء") {
                self.sleeping = false;
                return Some(RouterSideEffect::StopDictation);
            }
            // نائم: ابتلع الكلام
            return Some(RouterSideEffect::Notify(String::new(), String::new()));
        }
        if matches!(norm.as_str(), "نام" | "وضع النوم" | "اسكت" | "توقف مؤقت" | "نوم") {
            self.sleeping = true;
            self.cancel_pending();
            return Some(RouterSideEffect::Notify("وضع النوم".into(), "قل «اصحى» للعودة".into()));
        }
        None
    }

    fn handle_mouse_and_system(&mut self, text: &str, allow_suffix: bool) -> Option<Option<RouterSideEffect>> {
        let norm = normalize(text);
        let hit = |phrases: &[&str]| -> bool {
            phrases.iter().any(|p| norm == *p || (allow_suffix && norm.ends_with(&format!(" {}", p))))
        };

        // --- الضغط على أي زر أو رابط في الشاشة بالأرقام أو بالاسم (UI Automation Hints) ---
        if self.hints.active {
            if matches!(
                norm.as_str(),
                "خروج" | "اخفاء" | "اقفل الارقام" | "اغلق الارقام" | "الغي" | "الغاء"
                    | "close hints" | "hide numbers" | "hide hints" | "escape" | "esc"
            ) {
                self.hints.close();
                return Some(Some(RouterSideEffect::HintsUpdate(self.hints.clone())));
            }
            if let Some((click_mode, num)) = ui_hints::parse_hint_command(&norm) {
                if let Some(hint) = self.hints.find_by_num(num).cloned() {
                    self.hints.close();
                    let (cx, cy) = hint.center();
                    win32::set_cursor(cx, cy);
                    match click_mode {
                        HintClickMode::Left => { win32::click(false, false); }
                        HintClickMode::Right => { win32::click(true, false); }
                        HintClickMode::Double => { win32::click(false, true); }
                        HintClickMode::Move => {}
                    }
                    return Some(Some(RouterSideEffect::HintsUpdate(self.hints.clone())));
                }
                return Some(Some(RouterSideEffect::Notify(
                    "الرقم غير موجود".into(),
                    format!("اختر رقمًا بين 1 و {}", self.hints.items.len()),
                )));
            }
        }
        if hit(&[
            "ارقام",
            "ازرار",
            "اظهر الازرار",
            "اعرض الارقام",
            "اظهر الارقام",
            "روابط",
            "اضغط بالرقم",
            "show numbers",
            "show hints",
            "click hints",
            "click links",
        ]) {
            if self.grid.active {
                self.grid.close();
            }
            let hwnd = win32::get_foreground();
            if hwnd != 0 && !win32::is_own(hwnd) {
                let items = ui_hints::collect_hints(hwnd);
                if items.is_empty() {
                    return Some(Some(RouterSideEffect::Notify(
                        "لم يُعثر على أزرار".into(),
                        "جرّب قول «شبكة» للضغط في أي موضع بالشاشة.".into(),
                    )));
                }
                self.hints.open(hwnd, items);
                return Some(Some(RouterSideEffect::HintsUpdate(self.hints.clone())));
            }
            return Some(Some(RouterSideEffect::Notify(
                "افتح برنامجًا أو متصفحًا أولًا".into(),
                "ثم قل «ارقام» لإظهار الأزرار والروابط.".into(),
            )));
        }
        if let Some((click_mode, query)) = ui_hints::parse_click_by_name(text) {
            let hwnd = if self.hints.active && self.hints.target_hwnd != 0 {
                self.hints.target_hwnd
            } else {
                win32::get_foreground()
            };
            let items = if self.hints.active && !self.hints.items.is_empty() {
                self.hints.items.clone()
            } else if hwnd != 0 && !win32::is_own(hwnd) {
                ui_hints::collect_hints(hwnd)
            } else {
                Vec::new()
            };
            if let Some(hint) = ui_hints::find_hint_by_name(&items, &query) {
                let (cx, cy) = hint.center();
                self.hints.close();
                win32::set_cursor(cx, cy);
                match click_mode {
                    HintClickMode::Left => { win32::click(false, false); }
                    HintClickMode::Right => { win32::click(true, false); }
                    HintClickMode::Double => { win32::click(false, true); }
                    HintClickMode::Move => {}
                }
                return Some(Some(RouterSideEffect::HintsUpdate(self.hints.clone())));
            } else {
                return Some(Some(RouterSideEffect::Notify(
                    "لم أجد زرًا بهذا الاسم".into(),
                    format!("«{}» — قل «ارقام» لإظهار كل الأزرار.", query),
                )));
            }
        }

        // --- شبكة الماوس التفاعلية 3×3 (Talon Mouse Grid) ---
        if self.grid.active {
            if matches!(norm.as_str(), "خروج" | "اقفل الشبكه" | "اغلق الشبكه" | "الغي" | "close grid" | "hide grid" | "escape" | "esc") {
                self.grid.close();
                return Some(Some(RouterSideEffect::GridUpdate(self.grid.clone())));
            }
            if matches!(norm.as_str(), "ارجع" | "رجوع" | "back" | "undo") {
                if let Some((cx, cy)) = self.grid.step_back() {
                    win32::set_cursor(cx, cy);
                }
                return Some(Some(RouterSideEffect::GridUpdate(self.grid.clone())));
            }
            if let Some(d) = crate::mouse_grid::MouseGridState::parse_digit(&norm) {
                if let Some((cx, cy)) = self.grid.narrow(d) {
                    win32::set_cursor(cx, cy);
                }
                return Some(Some(RouterSideEffect::GridUpdate(self.grid.clone())));
            }
            if hit(&["دبل كليك", "اضغط مرتين", "نقر مزدوج", "double click"]) {
                self.grid.close();
                win32::click(false, true);
                return Some(Some(RouterSideEffect::GridUpdate(self.grid.clone())));
            }
            if hit(&["كليك يمين", "اضغط يمين", "right click"]) {
                self.grid.close();
                win32::click(true, false);
                return Some(Some(RouterSideEffect::GridUpdate(self.grid.clone())));
            }
            if hit(&["اضغط", "كليك", "touch", "click"]) {
                self.grid.close();
                win32::click(false, false);
                return Some(Some(RouterSideEffect::GridUpdate(self.grid.clone())));
            }
        }
        if hit(&["شبكه", "شبكه الماوس", "افتح الشبكه", "mouse grid", "grid"]) {
            if self.hints.active {
                self.hints.close();
            }
            let (sw, sh) = win32::screen_size();
            self.grid.open(sw, sh);
            return Some(Some(RouterSideEffect::GridUpdate(self.grid.clone())));
        }

        // --- إظهار/إخفاء نافذة مُملي وإعادة تحميل الأوامر ---
        if hit(&["حدث الاوامر", "اعد تحميل الاوامر", "reload commands", "reload rules"]) {
            return Some(Some(RouterSideEffect::ReloadConfig));
        }
        if hit(&["افتح مملي", "اظهر مملي", "وريني مملي", "show mumli", "open mumli"]) {
            return Some(Some(RouterSideEffect::ShowWindow));
        }
        if hit(&["اخفي مملي", "صغر مملي", "hide mumli"]) {
            return Some(Some(RouterSideEffect::HideWindow));
        }

        // --- الماوس (نقر / تثبيت / سحب / فك / أوسط / تمرير / تحريك) ---
        if hit(&["دبل كليك", "اضغط مرتين", "نقر مزدوج", "double click", "dub click"]) {
            win32::click(false, true);
            return Some(None);
        }
        if hit(&["كليك يمين", "اضغط يمين", "نقر يمين", "right click", "righty"]) {
            win32::click(true, false);
            return Some(None);
        }
        if hit(&["كليك اوسط", "ضغطه وسط", "middle click"]) {
            win32::middle_click();
            return Some(None);
        }
        if hit(&["امسك كليك", "ثبت كليك", "اسحب", "drag", "mouse down", "hold click"]) {
            win32::mouse_hold(false);
            return Some(None);
        }
        if hit(&["سيب كليك", "فك كليك", "سيب الماوس", "mouse up", "release", "drop"]) {
            win32::mouse_release(false);
            win32::mouse_release(true);
            return Some(None);
        }
        if hit(&["اضغط", "كليك", "touch"]) {
            win32::click(false, false);
            return Some(None);
        }
        if hit(&["انزل", "اسكرول تحت", "نزل الصفحه", "scroll down"]) {
            win32::scroll(-5);
            return Some(None);
        }
        if hit(&["اطلع", "اسكرول فوق", "طلع الصفحه", "scroll up"]) {
            win32::scroll(5);
            return Some(None);
        }
        if hit(&["حرك يمين", "يمين شويه", "mouse right"]) {
            win32::nudge(60, 0);
            return Some(None);
        }
        if hit(&["حرك يسار", "يسار شويه", "mouse left"]) {
            win32::nudge(-60, 0);
            return Some(None);
        }
        if hit(&["حرك فوق", "فوق شويه", "mouse up"]) {
            win32::nudge(0, -60);
            return Some(None);
        }
        if hit(&["حرك تحت", "تحت شويه", "mouse down"]) {
            win32::nudge(0, 60);
            return Some(None);
        }

        // --- تعديل آخر جملة اتقالت (Talon phrase editing) ---
        if hit(&["امسح اخر جمله", "احذف اخر جمله", "امسح الجمله", "scratch that", "scratch"])
            && self.last_written_len > 0
        {
            win32::backspace_n(self.last_written_len);
            self.last_written_len = 0;
            self.last_written_text.clear();
            return Some(None);
        }
        if hit(&["كرر اخر جمله", "عيد اخر جمله", "say again", "repeat phrase"])
            && !self.last_written_text.is_empty()
        {
            let again = self.last_written_text.trim().to_string();
            self.write_text(&again);
            return Some(None);
        }
        if hit(&["حطها بين قوسين", "wrap parens"]) && !self.last_written_text.is_empty() {
            let body = self.last_written_text.trim().to_string();
            win32::backspace_n(self.last_written_len);
            self.write_text(&format!("({})", body));
            return Some(None);
        }
        if hit(&["حطها بين تنصيص", "wrap quotes"]) && !self.last_written_text.is_empty() {
            let body = self.last_written_text.trim().to_string();
            win32::backspace_n(self.last_written_len);
            self.write_text(&format!("\"{}\"", body));
            return Some(None);
        }
        if hit(&["حولها سنيك", "snake that"]) && !self.last_written_text.is_empty() {
            let body = formatters::apply("snake_case", self.last_written_text.trim());
            win32::backspace_n(self.last_written_len);
            self.write_text(&body);
            return Some(None);
        }
        if hit(&["حولها كامل", "camel that"]) && !self.last_written_text.is_empty() {
            let body = formatters::apply("camelCase", self.last_written_text.trim());
            win32::backspace_n(self.last_written_len);
            self.write_text(&body);
            return Some(None);
        }

        // --- إعادة تنسيق النص المحدد أو آخر جملة ---
        if hit(&["نسق النص", "رتب النص", "reformat text"]) && !self.last_written_text.is_empty() {
            let body = crate::spacing::reformat_text(self.last_written_text.trim(), "clean");
            win32::backspace_n(self.last_written_len);
            self.write_text(&body);
            return Some(None);
        }
        if hit(&["سطر واحد", "one line"]) && !self.last_written_text.is_empty() {
            let body = crate::spacing::reformat_text(self.last_written_text.trim(), "single");
            win32::backspace_n(self.last_written_len);
            self.write_text(&body);
            return Some(None);
        }
        if hit(&["قسم فقرات", "split paragraphs"]) && !self.last_written_text.is_empty() {
            let body = crate::spacing::reformat_text(self.last_written_text.trim(), "paragraphs");
            win32::backspace_n(self.last_written_len);
            self.write_text(&body);
            return Some(None);
        }

        // --- الصوت والميديا ولقطات الشاشة ---
        if hit(&["علي الصوت", "ارفع الصوت", "زود الصوت", "volume up"]) {
            for _ in 0..3 {
                win32::send_chord(&["volup".into()]);
            }
            return Some(None);
        }
        if hit(&["وطي الصوت", "خفض الصوت", "نزل الصوت", "volume down"]) {
            for _ in 0..3 {
                win32::send_chord(&["voldown".into()]);
            }
            return Some(None);
        }
        if hit(&["اكتم الصوت", "كتم الصوت", "ميوت", "mute"]) {
            win32::send_chord(&["volmute".into()]);
            return Some(None);
        }
        if hit(&["شغل الموسيقي", "وقف الموسيقي", "بلاي", "play pause", "media play"]) {
            win32::send_chord(&["playpause".into()]);
            return Some(None);
        }
        if hit(&["التراك الجاي", "الاغنيه اللي بعدها", "اللي بعده ميديا", "next track", "media next"]) {
            win32::send_chord(&["medianext".into()]);
            return Some(None);
        }
        if hit(&["التراك اللي قبله", "الاغنيه اللي قبلها", "previous track", "prev track", "media prev"]) {
            win32::send_chord(&["mediaprev".into()]);
            return Some(None);
        }
        if hit(&["وقف الميديا", "stop media"]) {
            win32::send_chord(&["mediastop".into()]);
            return Some(None);
        }
        if hit(&["لقطه شاشه كامله", "صور الشاشه كامله", "full screenshot"]) {
            win32::send_chord(&["win".into(), "printscr".into()]);
            return Some(None);
        }
        if hit(&["لقطه شاشه", "صور الشاشه", "سكرين شوت", "screenshot", "snip screen"]) {
            win32::send_chord(&["win".into(), "shift".into(), "s".into()]);
            return Some(None);
        }
        if hit(&["سطح المكتب", "صغر الكل", "اخفي النوافذ", "show desktop"]) {
            win32::send_chord(&["win".into(), "d".into()]);
            return Some(None);
        }

        // --- أوامر خطيرة بنافذة أمان 400ms ---
        if hit(&["اقفل الشاشه", "قفل الشاشه", "قفل الجهاز", "lock screen"]) {
            self.arm_pending(text, |_r| {
                win32::lock_screen();
                None
            });
            return Some(None);
        }
        if hit(&["اقفل النافذه", "اغلق النافذه", "اقفل البرنامج", "close window"]) {
            self.arm_pending(text, |_r| {
                win32::send_chord(&["alt".into(), "f4".into()]);
                None
            });
            return Some(None);
        }
        if hit(&["اقفل سطح المكتب", "close desktop"]) {
            self.arm_pending(text, |_r| {
                win32::send_chord(&["win".into(), "ctrl".into(), "f4".into()]);
                None
            });
            return Some(None);
        }

        // --- فتح برامج ومواقع سريعة آمنة ---
        if let Some(app_key) = match norm.as_str() {
            "افتح المفكره" | "open notepad" => Some("notepad"),
            "افتح الحاسبه" | "open calculator" => Some("calc"),
            "افتح الرسام" | "open paint" => Some("paint"),
            "افتح المتصفح" | "open browser" => Some("chrome"),
            "افتح كود" | "open code" => Some("code"),
            "افتح الطرفيه" | "open terminal" => Some("terminal"),
            _ => None,
        } {
            user_commands::open_app(app_key);
            return Some(None);
        }
        if let Some(url) = match norm.as_str() {
            "افتح واتساب" | "open whatsapp" => Some("https://web.whatsapp.com"),
            "افتح جيميل" | "open gmail" => Some("https://mail.google.com"),
            "افتح جيتهب" | "open github" => Some("https://github.com"),
            "افتح يوتيوب" | "open youtube" => Some("https://www.youtube.com"),
            _ => None,
        } {
            user_commands::open_url(url);
            return Some(None);
        }

        // --- ملاحظات وبحث ويب ---
        if let Some(note_body) = tail_after_prefix(text, &norm, &["سجل ملاحظه ", "اكتب ملاحظه ", "ملاحظه جديده ", "add note "]) {
            append_note(&self.notes_dir, &note_body);
            return Some(None);
        }
        if let Some(q) = tail_after_prefix(text, &norm, &["ابحث في جوجل عن ", "دور في جوجل علي ", "جوجل ", "google "]) {
            let url = format!("https://www.google.com/search?q={}", crate::talon_rules::url_encode(&q));
            user_commands::open_url(&url);
            return Some(None);
        }
        if let Some(q) = tail_after_prefix(text, &norm, &["ابحث في يوتيوب عن ", "شغل علي يوتيوب ", "يوتيوب ", "youtube "]) {
            let url = format!("https://www.youtube.com/results?search_query={}", crate::talon_rules::url_encode(&q));
            user_commands::open_url(&url);
            return Some(None);
        }
        if let Some(q) = tail_after_prefix(text, &norm, &["ابحث في ويكيبيديا عن ", "ويكيبيديا ", "wikipedia "]) {
            let url = format!("https://ar.wikipedia.org/wiki/Special:Search?search={}", crate::talon_rules::url_encode(&q));
            user_commands::open_url(&url);
            return Some(None);
        }
        if let Some(q) = tail_after_prefix(text, &norm, &["خرايط ", "خرائط ", "google maps "]) {
            let url = format!("https://www.google.com/maps/search/{}", crate::talon_rules::url_encode(&q));
            user_commands::open_url(&url);
            return Some(None);
        }
        if let Some(q) = tail_after_prefix(text, &norm, &["ترجم ", "ترجملي ", "translate "]) {
            let url = format!(
                "https://translate.google.com/?sl=auto&tl=ar&text={}",
                crate::talon_rules::url_encode(&q)
            );
            user_commands::open_url(&url);
            return Some(None);
        }

        // --- التاريخ والوقت ---
        if hit(&["تاريخ ووقت", "التاريخ والوقت", "date time", "timestamp"]) {
            let (_, _, dt, _, _, _, _) = storage::local_stamp();
            self.write_text(&dt);
            return Some(None);
        }
        if hit(&["تاريخ اليوم", "التاريخ", "today date", "insert date"]) {
            let (d, _, _, _, _, _, _) = storage::local_stamp();
            self.write_text(&d);
            return Some(None);
        }
        if hit(&["الساعه كام", "الوقت", "insert time"]) {
            let (_, t, _, _, _, _, _) = storage::local_stamp();
            self.write_text(&t);
            return Some(None);
        }
        if hit(&["يوم ايه النهارده", "النهارده يوم ايه", "يوم الاسبوع", "day of week"]) {
            let (_, _, _, _, _, _, w) = storage::local_stamp();
            self.write_text(w);
            return Some(None);
        }

        // --- سلاسل الأوامر، القواعد الرقمية، والاختصارات الحرة (عربي + إنجليزي Talon) ---
        if let Some(chain) = grammar::resolve_chain(text) {
            for a in &chain {
                self.exec_grammar(a);
            }
            return Some(None);
        }
        if let Some(chord) = grammar::parse_free_chord(text) {
            self.exec_grammar(&chord);
            return Some(None);
        }
        if let Some(act) = grammar::match_grammar(text) {
            if self.exec_grammar(&act) {
                return Some(None);
            }
        }
        None
    }

    pub fn handle_text(&mut self, text: &str, window_title: &str) -> Option<RouterSideEffect> {
        let clean = text.trim();
        if clean.is_empty() {
            return None;
        }
        if let Some(eff) = self.handle_sleep_wake(clean) {
            if eff_is_noop(&eff) {
                return None;
            }
            return Some(eff);
        }

        match self.mode.as_str() {
            "command" => self.dispatch_command(clean, window_title),
            "code" => self.dispatch_code(clean, window_title),
            _ => self.dispatch_dictate(clean, window_title),
        }
    }

    fn dispatch_command(&mut self, text: &str, title: &str) -> Option<RouterSideEffect> {
        let combined = trim_words(&format!("{} {}", self.cmd_buf, text), 8);
        self.cmd_buf = combined.clone();

        if let Some((_lbl, acts)) = self.overrides.match_override(&combined, &self.mode, title, true) {
            self.cmd_buf.clear();
            let nd = self.notes_dir.clone();
            self.arm_pending("", move |_r| {
                user_commands::execute_user_actions(&acts, None, &nd);
                None
            });
            return None;
        }
        if let Some(eff) = self.handle_mouse_and_system(&combined, true) {
            self.cmd_buf.clear();
            return eff;
        }
        if let Some(meta) = commands::match_meta(&combined, "command") {
            self.cmd_buf.clear();
            let (k, v) = (meta.kind, meta.value);
            self.arm_pending("", move |_r| meta_effect(k, v));
            return None;
        }
        let clip = win32::clipboard_get_text();
        if let Some((_lbl, acts, _src)) =
            self.rules
                .match_rule(&combined, title, &self.mode, &self.lang, true, clip.as_deref())
        {
            self.cmd_buf.clear();
            let nd = self.notes_dir.clone();
            self.arm_pending("", move |_r| {
                user_commands::execute_user_actions(&acts, None, &nd);
                None
            });
            return None;
        }
        if let Some((_k, acts)) =
            user_commands::match_user_command(&combined, &self.user_cmds, true, title)
        {
            let acts = acts.to_vec();
            let nd = self.notes_dir.clone();
            self.cmd_buf.clear();
            self.arm_pending("", move |_r| {
                user_commands::execute_user_actions(&acts, None, &nd);
                None
            });
            return None;
        }
        let norm_comb = normalize(&combined);
        let suppressed_comb = self.overrides.is_builtin_suppressed(&norm_comb, title);
        if !suppressed_comb
            && let Some((_p, _lbl, acts)) = user_commands::match_app_command(&combined, title, true)
        {
            let acts: Vec<String> = acts.iter().map(|s| s.to_string()).collect();
            self.cmd_buf.clear();
            self.arm_pending("", move |r| {
                r.run_actions(&acts);
                None
            });
            return None;
        }
        if !suppressed_comb
            && let Some((_lbl, acts)) = commands::match_cmd(&combined, "command")
        {
            let acts: Vec<String> = acts.iter().map(|s| s.to_string()).collect();
            self.cmd_buf.clear();
            self.arm_pending("", move |r| {
                r.run_actions(&acts);
                None
            });
        }
        None
    }

    fn dispatch_code(&mut self, text: &str, title: &str) -> Option<RouterSideEffect> {
        self.flush_pending_as_text();

        if let Some((_lbl, acts)) = self.overrides.match_override(text, &self.mode, title, false) {
            let nd = self.notes_dir.clone();
            self.arm_pending(text, move |r| {
                let mut wf = |s: &str| r.write_text(s);
                user_commands::execute_user_actions(&acts, Some(&mut wf), &nd);
                None
            });
            return None;
        }
        if let Some(meta) = commands::match_meta(text, "code") {
            let (k, v) = (meta.kind, meta.value);
            self.arm_pending(text, move |_r| meta_effect(k, v));
            return None;
        }
        let clip = win32::clipboard_get_text();
        if let Some((_lbl, acts, _src)) =
            self.rules
                .match_rule(text, title, &self.mode, &self.lang, false, clip.as_deref())
        {
            let nd = self.notes_dir.clone();
            self.arm_pending(text, move |r| {
                let mut wf = |s: &str| r.write_text(s);
                user_commands::execute_user_actions(&acts, Some(&mut wf), &nd);
                None
            });
            return None;
        }
        if let Some((_k, acts)) =
            user_commands::match_user_command(text, &self.user_cmds, false, title)
        {
            let acts = acts.to_vec();
            let nd = self.notes_dir.clone();
            self.arm_pending(text, move |r| {
                let mut wf = |s: &str| r.write_text(s);
                user_commands::execute_user_actions(&acts, Some(&mut wf), &nd);
                None
            });
            return None;
        }
        if let Some((_fmt, out)) = formatters::match_inline_fmt(text) {
            self.fmt_pending = None;
            self.write_text(&out);
            return None;
        }
        if let Some(name) = formatters::match_fmt(text) {
            self.fmt_pending = Some((name, Instant::now() + Duration::from_secs(3)));
            return None;
        }
        if let Some((name, until)) = self.fmt_pending.take()
            && Instant::now() <= until
        {
            let out = formatters::apply(name, text);
            self.write_text(&out);
            return None;
        }
        if !self.overrides.is_builtin_suppressed(&normalize(text), title)
            && let Some((_lbl, acts)) = commands::match_cmd(text, "code")
        {
            let acts: Vec<String> = acts.iter().map(|s| s.to_string()).collect();
            self.arm_pending(text, move |r| {
                r.run_actions(&acts);
                None
            });
            return None;
        }
        self.write_text(text);
        None
    }

    fn dispatch_dictate(&mut self, text: &str, title: &str) -> Option<RouterSideEffect> {
        self.flush_pending_as_text();

        let norm = normalize(text);
        if let Some((_lbl, acts)) = self.overrides.match_override(text, &self.mode, title, false) {
            let nd = self.notes_dir.clone();
            self.arm_pending(text, move |r| {
                let mut wf = |s: &str| r.write_text(s);
                user_commands::execute_user_actions(&acts, Some(&mut wf), &nd);
                None
            });
            return None;
        }
        if let Some((_, snip)) = self.snippets.iter().find(|(k, _)| *k == norm) {
            let clip = if snip.contains("{clipboard}") {
                win32::clipboard_get_text()
            } else {
                None
            };
            let expanded = expand_placeholders(snip, clip.as_deref());
            self.write_text(&expanded);
            return None;
        }
        let clip = win32::clipboard_get_text();
        if let Some((_lbl, acts, _src)) =
            self.rules
                .match_rule(text, title, &self.mode, &self.lang, false, clip.as_deref())
        {
            let nd = self.notes_dir.clone();
            self.arm_pending(text, move |r| {
                let mut wf = |s: &str| r.write_text(s);
                user_commands::execute_user_actions(&acts, Some(&mut wf), &nd);
                None
            });
            return None;
        }
        if let Some((_k, acts)) =
            user_commands::match_user_command(text, &self.user_cmds, false, title)
        {
            let acts = acts.to_vec();
            let nd = self.notes_dir.clone();
            self.arm_pending(text, move |r| {
                let mut wf = |s: &str| r.write_text(s);
                user_commands::execute_user_actions(&acts, Some(&mut wf), &nd);
                None
            });
            return None;
        }
        if let Some(eff) = self.handle_mouse_and_system(text, false) {
            return eff;
        }
        if matches!(normalize(text).as_str(), "مساعده" | "الاوامر" | "help" | "show commands") {
            let hint = user_commands::detect_profile(title)
                .map(|p| {
                    let top: Vec<&str> = p.cmds.iter().take(4).map(|c| c.aliases[0]).collect();
                    format!("أوامر {}: {}", p.name, top.join(" · "))
                })
                .unwrap_or_else(|| "جرب: شبكة · سطر جديد · انسخ · نافذة يمين".into());
            return Some(RouterSideEffect::Notify("مساعدة سريعة".into(), hint));
        }
        if let Some(meta) = commands::match_meta(text, "dictate") {
            let (k, v) = (meta.kind, meta.value);
            self.arm_pending(text, move |_r| meta_effect(k, v));
            return None;
        }
        let suppressed = self.overrides.is_builtin_suppressed(&norm, title);
        if !suppressed
            && let Some((_lbl, acts)) = commands::match_symbol(text)
        {
            let acts: Vec<String> = acts.iter().map(|s| s.to_string()).collect();
            self.arm_pending(text, move |r| {
                r.run_actions(&acts);
                None
            });
            return None;
        }
        if !suppressed
            && let Some((_p, _lbl, acts)) = user_commands::match_app_command(text, title, false)
        {
            let acts: Vec<String> = acts.iter().map(|s| s.to_string()).collect();
            self.arm_pending(text, move |r| {
                r.run_actions(&acts);
                None
            });
            return None;
        }
        self.write_text(text);
        None
    }
}

fn eff_is_noop(eff: &RouterSideEffect) -> bool {
    matches!(eff, RouterSideEffect::Notify(t, m) if t.is_empty() && m.is_empty())
}

fn meta_effect(kind: &str, value: &'static str) -> Option<RouterSideEffect> {
    match kind {
        "mode" => Some(RouterSideEffect::SetMode(value)),
        "lang" => Some(RouterSideEffect::SetLang(value)),
        "stop" => Some(RouterSideEffect::StopDictation),
        _ => None,
    }
}

fn trim_words(text: &str, max_words: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() > max_words {
        words[words.len() - max_words..].join(" ")
    } else {
        words.join(" ")
    }
}

fn tail_after_prefix(raw: &str, norm: &str, prefixes: &[&str]) -> Option<String> {
    let raw_words: Vec<&str> = raw.split_whitespace().collect();
    for p in prefixes {
        if norm.starts_with(p) {
            let pwc = p.split_whitespace().count();
            if raw_words.len() > pwc {
                let tail = raw_words[pwc..]
                    .join(" ")
                    .trim_matches(|c: char| ".,،؛;:!?؟".contains(c))
                    .to_string();
                if !tail.is_empty() {
                    return Some(tail);
                }
            }
        }
    }
    None
}
