//! محرّك الواجهة الرسومية الموحّد لـ `mumli-rs` (بلا أي تبعيات خارجية).
//!
//! يصف الشاشات الأربع (إملاء مباشر · تفريغ ملف · إعدادات · دليل الاستخدام) بألوان
//! حديثة وتصميم عربي RTL مع شريط جانبي أنيق ووضعَين داكن وفاتح، ويرسم عبر واجهة
//! `Canvas` مجرّدة:
//! - على لينكس: `PangoCairo` + `HarfBuzz` (تشكيل عربي أصلي + تصدير PNG للقطات الشاشة)
//! - على ويندوز: `GDI+` (رسم مضاد للتعرّج + تشكيل عربي RTL أصلي + ذاكرة ~12MB فقط!)

pub mod cairo_backend;
pub mod win_gdiplus;

use crate::config::{Settings, VERSION};

pub const WIN_W: f64 = 1040.0;
pub const WIN_H: f64 = 680.0;
pub const SIDEBAR_W: f64 = 228.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Live,
    File,
    Settings,
    Guide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiAction {
    SwitchTab(Tab),
    ToggleTheme,
    ToggleRecording,
    StartRecording,
    StopRecording,
    CancelRecording,
    CopyLive,
    ReformatLive,
    ClearLive,
    SaveLiveTxt,
    SetMode(&'static str),
    SetLang(&'static str),
    SetDialect(&'static str),
    SetSpeed(&'static str),
    SetHotkey(&'static str),
    CycleMic,
    ToggleBeep,
    TogglePtt,
    ToggleNoiseSuppress,
    ToggleAutoCopyFile,
    ToggleStartMinimized,
    ToggleAutostart,
    PickFile,
    CancelFile,
    CopyFile,
    CopyHistory(usize),
    ClearHistory,
    SaveFileTxt,
    SaveFileSrt,
    SaveFileVtt,
    ScrollLive(i32),
    ScrollFile(i32),
    ScrollGuide(i32),
    ScrollHistory(i32),
    OverlayMoved(i32, i32),
    SetGuideCategory(&'static str),
    PromptGuideSearch,
    ClearGuideSearch,
    AddCustomCommand,
    EditCommandIndex(usize),
    ReformatFile,
    OpenSettingsFile,
    OpenCommandsFile,
    OpenNotesFile,
    OpenAppFolder,
    RunSelftest,
}

#[derive(Debug, Clone, Copy)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f64,
}

impl Color {
    pub const fn rgba(r: u8, g: u8, b: u8, a: f64) -> Self {
        Self { r, g, b, a }
    }
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 1.0 }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub bg: Color,
    pub sidebar: Color,
    pub surface: Color,
    pub surface_2: Color,
    pub surface_hover: Color,
    pub border: Color,
    pub border_soft: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_2: Color,
    pub accent_soft: Color,
    pub accent_text: Color,
    pub danger: Color,
    pub danger_soft: Color,
    pub ok: Color,
    pub ok_soft: Color,
    pub warn: Color,
}

impl Theme {
    pub const DARK: Theme = Theme {
        bg: Color::rgb(11, 14, 20),           // #0b0e14 — عمق هادئ ومريح للعين
        sidebar: Color::rgb(15, 19, 27),      // #0f131b
        surface: Color::rgb(20, 25, 35),      // #141923
        surface_2: Color::rgb(27, 33, 46),    // #1b212e
        surface_hover: Color::rgb(34, 42, 58),
        border: Color::rgb(42, 51, 69),       // #2a3345
        border_soft: Color::rgba(255, 255, 255, 0.06),
        text: Color::rgb(236, 240, 247),      // #ecf0f7
        muted: Color::rgb(142, 154, 174),     // #8e9aae
        accent: Color::rgb(59, 130, 246),     // #3b82f6 — أزرق كهربائي حديث
        accent_2: Color::rgb(56, 189, 248),   // #38bdf8 — سماوي للتدرّج
        accent_soft: Color::rgba(59, 130, 246, 0.14),
        accent_text: Color::rgb(255, 255, 255),
        danger: Color::rgb(239, 68, 68),
        danger_soft: Color::rgba(239, 68, 68, 0.14),
        ok: Color::rgb(16, 185, 129),
        ok_soft: Color::rgba(16, 185, 129, 0.14),
        warn: Color::rgb(245, 158, 11),
    };

    pub const LIGHT: Theme = Theme {
        bg: Color::rgb(243, 246, 251),
        sidebar: Color::rgb(255, 255, 255),
        surface: Color::rgb(255, 255, 255),
        surface_2: Color::rgb(238, 242, 249),
        surface_hover: Color::rgb(228, 234, 245),
        border: Color::rgb(214, 222, 235),
        border_soft: Color::rgba(15, 23, 42, 0.06),
        text: Color::rgb(19, 26, 38),
        muted: Color::rgb(91, 104, 124),
        accent: Color::rgb(37, 99, 235),
        accent_2: Color::rgb(14, 165, 233),
        accent_soft: Color::rgba(37, 99, 235, 0.11),
        accent_text: Color::rgb(255, 255, 255),
        danger: Color::rgb(220, 38, 38),
        danger_soft: Color::rgba(220, 38, 38, 0.10),
        ok: Color::rgb(5, 150, 105),
        ok_soft: Color::rgba(5, 150, 105, 0.12),
        warn: Color::rgb(217, 119, 6),
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Right,
    Center,
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Mic,
    Stop,
    File,
    Settings,
    Book,
    Sun,
    Moon,
    Copy,
    Sparkle,
    Trash,
    Save,
    Lock,
    Wave,
    Target,
    Folder,
    Check,
    Keyboard,
}

pub trait Canvas {
    fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: Color);
    fn fill_round_rect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, color: Color);
    fn fill_gradient_round_rect(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        r: f64,
        c1: Color,
        c2: Color,
    );
    fn stroke_round_rect(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        r: f64,
        color: Color,
        width: f64,
    );
    fn fill_circle(&mut self, cx: f64, cy: f64, r: f64, color: Color);
    fn draw_line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, color: Color, width: f64);
    fn draw_text(
        &mut self,
        text: &str,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        size: f64,
        bold: bool,
        color: Color,
        align: TextAlign,
        rtl: bool,
    );
    fn draw_text_wrapped(
        &mut self,
        text: &str,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        size: f64,
        bold: bool,
        color: Color,
        rtl: bool,
        line_spacing: f64,
    );
}

#[derive(Debug, Clone)]
pub struct HitBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub action: UiAction,
}

impl HitBox {
    pub fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

pub struct UiState {
    pub tab: Tab,
    pub dark: bool,
    pub settings: Settings,
    pub recording: bool,
    pub sleeping: bool,
    pub mic_silent_warn: bool,
    pub elapsed_secs: u64,
    pub level: f32,
    pub target_title: String,
    pub app_profile: String,
    pub committed_text: String,
    pub partial_text: String,
    pub live_scroll: i32,
    pub engine_ready: bool,
    pub engine_error: String,
    pub ram_mb: u32,
    pub file_phase: String, // "idle" | "working" | "done" | "error"
    pub file_name: String,
    pub file_progress: f32,
    pub file_meta: String,
    pub file_text: String,
    pub file_srt: String,
    pub file_vtt: String,
    pub file_queue_count: usize,
    pub file_scroll: i32,
    pub file_error: String,
    pub mics: Vec<String>,
    pub autostart: bool,
    pub overlay_flash: String,
    pub grid: crate::mouse_grid::MouseGridState,
    pub hints: crate::ui_hints::UiHintsState,
    pub guide_category: &'static str,
    pub guide_query: String,
    pub guide_scroll: i32,
    pub guide_items: Vec<crate::catalog::CatalogItem>,
    pub history: Vec<(String, String)>,
    pub history_scroll: usize,
    pub hover: Option<(f64, f64)>,
    pub toast: Option<String>,
    pub hits: Vec<HitBox>,
}

impl UiState {
    pub fn new(settings: Settings) -> Self {
        let dark = settings.dark;
        Self {
            tab: Tab::Live,
            dark,
            settings,
            recording: false,
            sleeping: false,
            mic_silent_warn: false,
            elapsed_secs: 0,
            level: 0.0,
            target_title: String::new(),
            app_profile: "عام".into(),
            committed_text: String::new(),
            partial_text: String::new(),
            live_scroll: 0,
            engine_ready: true,
            engine_error: String::new(),
            ram_mb: 14,
            file_phase: "idle".into(),
            file_name: String::new(),
            file_progress: 0.0,
            file_meta: String::new(),
            file_text: String::new(),
            file_srt: String::new(),
            file_vtt: String::new(),
            file_queue_count: 0,
            file_scroll: 0,
            file_error: String::new(),
            mics: Vec::new(),
            autostart: false,
            overlay_flash: String::new(),
            grid: crate::mouse_grid::MouseGridState::default(),
            hints: crate::ui_hints::UiHintsState::default(),
            guide_category: "الكل",
            guide_query: String::new(),
            guide_scroll: 0,
            guide_items: crate::catalog::build_catalog(&crate::catalog::CommandOverrides::default(), &[]),
            history: Vec::new(),
            history_scroll: 0,
            hover: None,
            toast: None,
            hits: Vec::new(),
        }
    }

    pub fn theme(&self) -> Theme {
        if self.dark {
            Theme::DARK
        } else {
            Theme::LIGHT
        }
    }

    pub fn hit_test(&self, px: f64, py: f64) -> Option<UiAction> {
        self.hits
            .iter()
            .rev()
            .find(|h| h.contains(px, py))
            .map(|h| h.action)
    }

    fn is_hover(&self, x: f64, y: f64, w: f64, h: f64) -> bool {
        if let Some((px, py)) = self.hover {
            px >= x && px <= x + w && py >= y && py <= y + h
        } else {
            false
        }
    }

    fn push_hit(&mut self, x: f64, y: f64, w: f64, h: f64, action: UiAction) {
        self.hits.push(HitBox { x, y, w, h, action });
    }

    /// رسم شبكة الماوس التفاعلية 3×3 (Talon-style Mouse Grid) — شفافة ولا تسرق التركيز
    /// طبقة شارات الأرقام فوق أزرار وروابط الشاشة (تُضغط بالصوت — مثل Voice Access و Talon).
    pub fn render_ui_hints(&self, c: &mut dyn Canvas, width: f64, height: f64) {
        if !self.hints.active {
            return;
        }
        // شريط تعليمات سفلي أنيق لا يحجب شريط أدوات المتصفح أو التبويبات العلوية!
        let bw = 600.0_f64.min(width - 40.0);
        let bx = (width - bw) / 2.0;
        let by = (height - 52.0).max(8.0);
        c.fill_round_rect(bx, by, bw, 36.0, 18.0, Color::rgba(11, 14, 20, 0.92));
        c.stroke_round_rect(bx, by, bw, 36.0, 18.0, Color::rgb(245, 158, 11), 1.6);
        let msg = format!(
            "{} زر ظاهر · قل الرقم (مثل «5» أو «يمين 5») أو «اضغط على <اسم>» · «خروج» للإخفاء",
            self.hints.items.len()
        );
        c.draw_text(
            &msg,
            bx + 14.0,
            by,
            bw - 28.0,
            36.0,
            12.0,
            true,
            Color::rgb(255, 255, 255),
            TextAlign::Center,
            true,
        );

        for it in &self.hints.items {
            let x = it.x as f64;
            let y = it.y as f64;
            let w = it.w as f64;
            let h = it.h as f64;
            let badge_col = match it.kind {
                "link" => Color::rgb(14, 165, 233),
                "edit" => Color::rgb(16, 185, 129),
                _ => Color::rgb(245, 158, 11),
            };
            c.stroke_round_rect(x, y, w.max(16.0), h.max(16.0), 4.0, badge_col, 1.5);
            let num_s = it.num.to_string();
            let pill_w = if it.num >= 10 { 26.0 } else { 20.0 };
            let pill_h = 18.0;
            // وضع الشارة فوق الحافة العلوية اليسرى حتى لا تحجب نص الزر الصغير
            let px = (x - 6.0).max(2.0);
            let py = (y - 10.0).max(2.0);
            c.fill_round_rect(px, py, pill_w, pill_h, 6.0, Color::rgba(11, 14, 20, 0.96));
            c.stroke_round_rect(px, py, pill_w, pill_h, 6.0, badge_col, 1.5);
            c.draw_text(
                &num_s,
                px,
                py,
                pill_w,
                pill_h,
                10.8,
                true,
                Color::rgb(255, 255, 255),
                TextAlign::Center,
                false,
            );
        }
    }

    pub fn render_mouse_grid(&self, c: &mut dyn Canvas, width: f64, height: f64) {
        c.fill_rect(0.0, 0.0, width, height, Color::rgba(11, 14, 20, 0.45));
        let r = self.grid.rect;
        let rx = r.x as f64;
        let ry = r.y as f64;
        let rw = r.w as f64;
        let rh = r.h as f64;
        let cw = rw / 3.0;
        let ch = rh / 3.0;

        // إبراز المربع النشط بحدود زرقاء واضحة
        c.fill_rect(rx, ry, rw, rh, Color::rgba(59, 130, 246, 0.14));
        c.stroke_round_rect(rx + 1.0, ry + 1.0, (rw - 2.0).max(2.0), (rh - 2.0).max(2.0), 4.0, Theme::DARK.accent_2, 2.5);

        for row in 0..3 {
            for col in 0..3 {
                let digit = row * 3 + col + 1;
                let cx = rx + col as f64 * cw;
                let cy = ry + row as f64 * ch;
                c.stroke_round_rect(cx, cy, cw, ch, 0.0, Color::rgba(255, 255, 255, 0.72), 1.5);
                let sz = cw.min(ch).clamp(20.0, 56.0);
                let bx = cx + (cw - sz) / 2.0;
                let by = cy + (ch - sz) / 2.0;
                c.fill_round_rect(bx, by, sz, sz, sz * 0.28, Color::rgba(15, 23, 42, 0.86));
                c.stroke_round_rect(bx, by, sz, sz, sz * 0.28, Theme::DARK.accent_2, 1.5);
                c.draw_text(
                    &digit.to_string(),
                    bx,
                    by,
                    sz,
                    sz,
                    (sz * 0.48).clamp(11.0, 26.0),
                    true,
                    Color::rgb(255, 255, 255),
                    TextAlign::Center,
                    false,
                );
            }
        }
    }

    /// رسم كبسولة الـ Overlay العائمة المدمجة والقابلة للسحب (Talon-style Mini HUD)
    pub fn render_overlay(&self, c: &mut dyn Canvas, width: f64, height: f64) {
        let t = Theme::DARK;
        let accent = if self.sleeping {
            t.warn
        } else if self.recording {
            t.danger
        } else {
            t.accent
        };
        c.fill_round_rect(1.0, 1.0, width - 2.0, height - 2.0, 16.0, Color::rgba(13, 17, 25, 0.96));
        c.stroke_round_rect(1.5, 1.5, width - 3.0, height - 4.0 + 1.0, 15.5, accent, 1.3);

        // نقطة الحالة ومقبض السحب على اليمين (RTL)
        let dot_x = width - 16.0;
        let cy = height / 2.0;
        if self.recording && !self.sleeping {
            c.fill_circle(dot_x, cy, 6.0 + (self.level as f64) * 2.5, t.danger_soft);
        }
        c.fill_circle(dot_x, cy, 4.0, accent);

        // شارة وضع مدمجة على اليسار
        let mode_lbl = if self.sleeping {
            "نائم"
        } else {
            match self.settings.mode.as_str() {
                "command" => "أوامر",
                "code" => "كود",
                _ => "إملاء",
            }
        };
        c.fill_round_rect(7.0, 7.0, 44.0, height - 14.0, 8.0, t.surface_2);
        c.draw_text(
            mode_lbl,
            7.0,
            7.0,
            44.0,
            height - 14.0,
            9.5,
            true,
            accent,
            TextAlign::Center,
            true,
        );

        let body = if !self.overlay_flash.is_empty() {
            self.overlay_flash.chars().take(24).collect()
        } else if self.sleeping {
            "قل «اصحى»".into()
        } else if !self.partial_text.is_empty() {
            self.partial_text.chars().rev().take(22).collect::<String>().chars().rev().collect()
        } else {
            let m = self.elapsed_secs / 60;
            let s = self.elapsed_secs % 60;
            format!("يستمع  {:02}:{:02}", m, s)
        };
        c.draw_text(
            &body,
            55.0,
            0.0,
            width - 80.0,
            height,
            10.5,
            !self.overlay_flash.is_empty(),
            if !self.overlay_flash.is_empty() { t.ok } else { t.text },
            TextAlign::Right,
            true,
        );
    }

    pub fn render(&mut self, c: &mut dyn Canvas, width: f64, height: f64) {
        self.hits.clear();
        let t = self.theme();

        // خلفية كاملة
        c.fill_rect(0.0, 0.0, width, height, t.bg);

        // شريط جانبي RTL على اليمين
        let sb_x = width - SIDEBAR_W;
        c.fill_rect(sb_x, 0.0, SIDEBAR_W, height, t.sidebar);
        c.draw_line(sb_x, 0.0, sb_x, height, t.border, 1.0);

        self.draw_sidebar(c, sb_x, height, t);

        // منطقة المحتوى الرئيسية
        let main_w = sb_x;
        let footer_h = 38.0;
        let content_h = height - footer_h;

        match self.tab {
            Tab::Live => self.draw_live_tab(c, 0.0, 0.0, main_w, content_h, t),
            Tab::File => self.draw_file_tab(c, 0.0, 0.0, main_w, content_h, t),
            Tab::Settings => self.draw_settings_tab(c, 0.0, 0.0, main_w, content_h, t),
            Tab::Guide => self.draw_guide_tab(c, 0.0, 0.0, main_w, content_h, t),
        }

        // شريط الحالة السفلي
        let fy = height - footer_h;
        c.fill_rect(0.0, fy, main_w, footer_h, t.sidebar);
        c.draw_line(0.0, fy, main_w, fy, t.border, 1.0);
        let dot_col = if self.recording {
            t.danger
        } else if !self.engine_error.is_empty() {
            t.danger
        } else if self.engine_ready {
            t.ok
        } else {
            t.warn
        };
        c.fill_circle(main_w - 22.0, fy + footer_h / 2.0, 4.5, dot_col);
        let st_txt = if self.recording {
            "جارٍ الاستماع والكتابة المباشرة..."
        } else if let Some(msg) = &self.toast {
            msg.as_str()
        } else if !self.engine_error.is_empty() {
            self.engine_error.as_str()
        } else if self.engine_ready {
            "المحرّك جاهز · دون إنترنت · لا يتتبع بياناتك"
        } else {
            "جارٍ تحميل نموذج الصوت..."
        };
        c.draw_text(
            st_txt,
            200.0,
            fy,
            main_w - 234.0,
            footer_h,
            11.5,
            false,
            t.muted,
            TextAlign::Right,
            true,
        );
        let meta = format!("v{} · Rust · ~{} MB", VERSION, self.ram_mb);
        c.draw_text(
            &meta,
            18.0,
            fy,
            190.0,
            footer_h,
            11.0,
            false,
            t.muted,
            TextAlign::Left,
            false,
        );
    }

    fn draw_sidebar(&mut self, c: &mut dyn Canvas, x: f64, h: f64, t: Theme) {
        // الشعار والهوية (مطابق لأيقونة assets/mumli.svg)
        let logo_cx = x + SIDEBAR_W - 44.0;
        let logo_cy = 48.0;
        c.fill_gradient_round_rect(logo_cx - 22.0, logo_cy - 22.0, 44.0, 44.0, 13.0, t.accent, t.accent_2);
        c.stroke_round_rect(logo_cx - 21.0, logo_cy - 21.0, 42.0, 42.0, 12.0, Color::rgba(255, 255, 255, 0.28), 1.0);
        // موجات صوتية جانبية دقيقة + مايك أبيض
        c.draw_line(logo_cx - 13.5, logo_cy - 5.0, logo_cx - 13.5, logo_cy + 5.0, Color::rgba(255, 255, 255, 0.8), 2.0);
        c.draw_line(logo_cx + 13.5, logo_cy - 5.0, logo_cx + 13.5, logo_cy + 5.0, Color::rgba(255, 255, 255, 0.8), 2.0);
        draw_icon(c, Icon::Mic, logo_cx, logo_cy, 19.0, t.accent_text);

        c.draw_text(
            "مُملي",
            x + 18.0,
            25.0,
            SIDEBAR_W - 92.0,
            26.0,
            19.0,
            true,
            t.text,
            TextAlign::Right,
            true,
        );
        c.draw_text(
            "Rust · خفيف ودون إنترنت",
            x + 18.0,
            51.0,
            SIDEBAR_W - 92.0,
            18.0,
            10.5,
            false,
            t.muted,
            TextAlign::Right,
            true,
        );

        // خط فاصل ناعم
        c.draw_line(x + 20.0, 88.0, x + SIDEBAR_W - 20.0, 88.0, t.border_soft, 1.0);

        // عناصر التنقّل الرئيسية
        let nav = [
            (Tab::Live, Icon::Mic, "إملاء مباشر", "يكتب في أي تطبيق"),
            (Tab::File, Icon::File, "تفريغ ملف", "صوت وفيديو لنص"),
            (Tab::Settings, Icon::Settings, "الإعدادات", "اللغة والأوامر"),
            (Tab::Guide, Icon::Book, "الدليل", "كل المزايا والأوامر"),
        ];
        let mut ny = 108.0;
        for (tab, icon, title, sub) in nav {
            let active = self.tab == tab;
            let bx = x + 14.0;
            let bw = SIDEBAR_W - 28.0;
            let bh = 54.0;
            let hov = self.is_hover(bx, ny, bw, bh);
            if active {
                c.fill_round_rect(bx, ny, bw, bh, 12.0, t.accent_soft);
                c.fill_round_rect(bx + bw - 4.0, ny + 12.0, 4.0, bh - 24.0, 2.0, t.accent);
            } else if hov {
                c.fill_round_rect(bx, ny, bw, bh, 12.0, t.surface_2);
            }
            let ic_col = if active { t.accent } else { t.muted };
            draw_icon(c, icon, bx + bw - 28.0, ny + bh / 2.0, 17.0, ic_col);
            c.draw_text(
                title,
                bx + 12.0,
                ny + 8.0,
                bw - 56.0,
                20.0,
                13.0,
                active,
                if active { t.text } else { t.muted },
                TextAlign::Right,
                true,
            );
            c.draw_text(
                sub,
                bx + 12.0,
                ny + 29.0,
                bw - 56.0,
                16.0,
                10.0,
                false,
                t.muted,
                TextAlign::Right,
                true,
            );
            self.push_hit(bx, ny, bw, bh, UiAction::SwitchTab(tab));
            ny += bh + 8.0;
        }

        // بطاقة الاختصار العام في أسفل الشريط الجانبي
        let hk_h = 74.0;
        let hk_y = h - hk_h - 68.0;
        let hk_x = x + 14.0;
        let hk_w = SIDEBAR_W - 28.0;
        c.fill_round_rect(hk_x, hk_y, hk_w, hk_h, 12.0, t.surface_2);
        c.stroke_round_rect(hk_x, hk_y, hk_w, hk_h, 12.0, t.border, 1.0);
        c.draw_text(
            "اختصار البدء السريع",
            hk_x + 12.0,
            hk_y + 10.0,
            hk_w - 24.0,
            18.0,
            10.5,
            false,
            t.muted,
            TextAlign::Right,
            true,
        );
        let hk_lbl = match self.settings.hotkey.as_str() {
            "ctrl+alt+space" => "Ctrl + Alt + Space",
            "ctrl+shift+space" => "Ctrl + Shift + Space",
            "f8" => "F8",
            "f9" => "F9",
            "off" => "معطّل",
            _ => "Ctrl + Alt + M",
        };
        c.fill_round_rect(hk_x + 14.0, hk_y + 34.0, hk_w - 28.0, 28.0, 8.0, t.surface);
        c.stroke_round_rect(hk_x + 14.0, hk_y + 34.0, hk_w - 28.0, 28.0, 8.0, t.border, 1.0);
        c.draw_text(
            hk_lbl,
            hk_x + 14.0,
            hk_y + 34.0,
            hk_w - 28.0,
            28.0,
            11.5,
            true,
            t.accent,
            TextAlign::Center,
            false,
        );

        // زر تبديل الوضع الداكن / الفاتح
        let ty = h - 54.0;
        let tx = x + 14.0;
        let tw = SIDEBAR_W - 28.0;
        let th = 40.0;
        let hov = self.is_hover(tx, ty, tw, th);
        c.fill_round_rect(tx, ty, tw, th, 10.0, if hov { t.surface_hover } else { t.surface_2 });
        c.stroke_round_rect(tx, ty, tw, th, 10.0, t.border, 1.0);
        let (ic, lbl) = if self.dark {
            (Icon::Sun, "المظهر الفاتح")
        } else {
            (Icon::Moon, "المظهر الداكن")
        };
        draw_icon(c, ic, tx + tw - 24.0, ty + th / 2.0, 15.0, t.accent);
        if !self.dark {
            // قطع دائرة داخلية بلون الزر لتظهر أيقونة الهلال بوضوح
            c.fill_circle(
                tx + tw - 27.0,
                ty + th / 2.0 - 2.0,
                4.2,
                if hov { t.surface_hover } else { t.surface_2 },
            );
        }
        c.draw_text(
            lbl,
            tx + 12.0,
            ty,
            tw - 48.0,
            th,
            12.0,
            false,
            t.text,
            TextAlign::Right,
            true,
        );
        self.push_hit(tx, ty, tw, th, UiAction::ToggleTheme);
    }

    fn draw_header(&self, c: &mut dyn Canvas, w: f64, title: &str, subtitle: &str, t: Theme) {
        c.draw_text(
            title,
            28.0,
            22.0,
            w - 56.0,
            30.0,
            21.0,
            true,
            t.text,
            TextAlign::Right,
            true,
        );
        c.draw_text(
            subtitle,
            28.0,
            54.0,
            w - 56.0,
            20.0,
            12.0,
            false,
            t.muted,
            TextAlign::Right,
            true,
        );
    }

    fn draw_live_tab(&mut self, c: &mut dyn Canvas, _x: f64, _y: f64, w: f64, h: f64, t: Theme) {
        self.draw_header(
            c,
            w,
            "الإملاء المباشر",
            "تكلّم الآن — يكتب النص فورًا في التطبيق المفتوح وتظهر نسخة حيّة هنا",
            t,
        );

        let pad = 28.0;
        let cw = w - pad * 2.0;

        // بطاقة التحكم الرئيسية (Hero Card)
        let cy = 88.0;
        let ch = 172.0;
        c.fill_round_rect(pad, cy, cw, ch, 18.0, t.surface);
        c.stroke_round_rect(
            pad,
            cy,
            cw,
            ch,
            18.0,
            if self.recording { t.danger } else { t.border },
            if self.recording { 1.5 } else { 1.0 },
        );

        // زر المايك الدائري الكبير (على اليمين — RTL)
        let mic_cx = pad + cw - 68.0;
        let mic_cy = cy + 62.0;
        if self.recording {
            c.fill_circle(mic_cx, mic_cy, 44.0 + (self.level as f64) * 6.0, t.danger_soft);
            c.fill_circle(mic_cx, mic_cy, 34.0, t.danger);
            draw_icon(c, Icon::Stop, mic_cx, mic_cy, 20.0, t.accent_text);
        } else {
            let hov = self.is_hover(mic_cx - 38.0, mic_cy - 38.0, 76.0, 76.0);
            c.fill_circle(mic_cx, mic_cy, if hov { 42.0 } else { 40.0 }, t.accent_soft);
            c.fill_gradient_round_rect(mic_cx - 33.0, mic_cy - 33.0, 66.0, 66.0, 33.0, t.accent, t.accent_2);
            draw_icon(c, Icon::Mic, mic_cx, mic_cy, 24.0, t.accent_text);
        }
        self.push_hit(
            mic_cx - 38.0,
            mic_cy - 38.0,
            76.0,
            76.0,
            if self.recording {
                UiAction::StopRecording
            } else {
                UiAction::StartRecording
            },
        );

        // العنوان والحالة ومؤقت الجلسة بجانب زر المايك
        let info_w = cw - 250.0;
        let info_x = pad + 118.0;
        let main_lbl = if self.recording && self.sleeping {
            let m = self.elapsed_secs / 60;
            let s = self.elapsed_secs % 60;
            format!("نائم — قل «اصحى»  •  {:02}:{:02}", m, s)
        } else if self.recording {
            let m = self.elapsed_secs / 60;
            let s = self.elapsed_secs % 60;
            format!("جارٍ الاستماع  •  {:02}:{:02}", m, s)
        } else {
            "اضغط لبدء الإملاء المباشر".into()
        };
        c.draw_text(
            &main_lbl,
            info_x,
            cy + 22.0,
            info_w,
            28.0,
            17.5,
            true,
            if self.recording && self.sleeping {
                t.warn
            } else if self.recording {
                t.danger
            } else {
                t.text
            },
            TextAlign::Right,
            true,
        );

        let tgt_txt = if self.recording && self.mic_silent_warn {
            "⚠ لا يُلتقط صوت من المايك — تأكد من عدم كتمه أو اختر مايك آخر من الإعدادات".to_string()
        } else if !self.recording && !self.engine_error.is_empty() {
            self.engine_error.clone()
        } else if !self.target_title.is_empty() {
            format!("الهدف: {}  ·  حزمة: {}", self.target_title, self.app_profile)
        } else {
            "الهدف: أي تطبيق تركّز عليه (وورد، متصفح، واتساب، محرّر كود...)".into()
        };
        let warn_tgt = (self.recording && self.mic_silent_warn)
            || (!self.recording && !self.engine_error.is_empty());
        c.draw_text(
            &tgt_txt,
            info_x,
            cy + 52.0,
            info_w,
            20.0,
            11.5,
            warn_tgt,
            if self.recording && self.mic_silent_warn {
                t.warn
            } else if warn_tgt {
                t.danger
            } else {
                t.muted
            },
            TextAlign::Right,
            true,
        );

        // مؤشر الموجة الصوتية الحيّ (Waveform Bars) تحت العنوان مباشرةً
        let bars = 28;
        let bar_start_x = info_x + info_w - (bars as f64) * 7.5;
        let bar_y_mid = cy + 92.0;
        for i in 0..bars {
            let phase = (i as f32 * 0.65).sin().abs();
            let bh = if self.recording {
                (5.0 + (self.level.max(0.22) * phase * 22.0)) as f64
            } else {
                4.0
            };
            let col = if self.recording && self.sleeping {
                t.warn
            } else if self.recording {
                if i % 2 == 0 { t.danger } else { t.accent }
            } else {
                t.border
            };
            c.fill_round_rect(bar_start_x + (i as f64) * 7.5, bar_y_mid - bh / 2.0, 4.0, bh, 2.0, col);
        }

        // زر إلغاء واضح على يسار البطاقة عند التسجيل — بلا أي تداخل!
        if self.recording {
            let bx = pad + 22.0;
            let by = cy + 44.0;
            c.fill_round_rect(bx, by, 86.0, 34.0, 10.0, t.danger_soft);
            c.stroke_round_rect(bx, by, 86.0, 34.0, 10.0, t.danger, 1.0);
            c.draw_text("إلغاء", bx, by, 86.0, 34.0, 12.0, true, t.danger, TextAlign::Center, true);
            self.push_hit(bx, by, 86.0, 34.0, UiAction::CancelRecording);
        }

        // شريط التبديل السريع (الوضع · اللغة · السرعة) مباشر في الشاشة الرئيسية!
        let strip_y = cy + ch - 44.0;
        c.draw_line(pad + 18.0, strip_y - 10.0, pad + cw - 18.0, strip_y - 10.0, t.border_soft, 1.0);

        let mut rx = pad + cw - 20.0;
        for (val, lbl) in [("dictate", "إملاء"), ("command", "أوامر"), ("code", "كود")] {
            let pw = 70.0;
            rx -= pw;
            let on = self.settings.mode == val;
            self.draw_pill(c, rx, strip_y, pw, 30.0, lbl, on, t, UiAction::SetMode(val));
            rx -= 6.0;
        }
        rx -= 12.0;
        for (val, lbl) in [("ar", "عربي"), ("en", "EN")] {
            let pw = 56.0;
            rx -= pw;
            let on = self.settings.lang == val;
            self.draw_pill(c, rx, strip_y, pw, 30.0, lbl, on, t, UiAction::SetLang(val));
            rx -= 6.0;
        }
        rx -= 12.0;
        for (val, lbl) in [("fast", "سرعة قصوى"), ("balanced", "متوازن"), ("accurate", "دقة")] {
            let pw = if val == "fast" { 86.0 } else { 66.0 };
            rx -= pw;
            if rx >= pad + 18.0 {
                let on = self.settings.speed == val;
                self.draw_pill(c, rx, strip_y, pw, 30.0, lbl, on, t, UiAction::SetSpeed(val));
            }
            rx -= 6.0;
        }

        // بطاقة النص الحيّ
        let oy = cy + ch + 14.0;
        let oh = h - oy - 14.0 - 114.0;
        c.fill_round_rect(pad, oy, cw, oh, 16.0, t.surface);
        c.stroke_round_rect(pad, oy, cw, oh, 16.0, t.border, 1.0);

        let text_body = if !self.committed_text.is_empty() || !self.partial_text.is_empty() {
            format!("{}{}", self.committed_text, self.partial_text)
        } else {
            "سيظهر النص هنا لحظة بلحظة أثناء حديثك.\n• قل «وضع الأوامر» أو «وضع الكود» للتبديل بالصوت.\n• قل «حرف باء» للتهجئة أو «امسح آخر كلمة» للتعديل.\n• قل «إيقاف» للإنهاء أو «نام» للإيقاف المؤقت.".into()
        };
        let is_placeholder = self.committed_text.is_empty() && self.partial_text.is_empty();
        let display_text = if is_placeholder {
            text_body.clone()
        } else {
            slice_scrolled_tail(&text_body, self.live_scroll, 380)
        };
        c.draw_text_wrapped(
            &display_text,
            pad + 22.0,
            oy + 18.0,
            cw - 44.0,
            oh - 74.0,
            if is_placeholder { 13.0 } else { 18.0 },
            false,
            if is_placeholder { t.muted } else { t.text },
            true,
            if is_placeholder { 1.38 } else { 1.6 },
        );

        // أزرار أسفل بطاقة النص
        let ab_y = oy + oh - 46.0;
        c.fill_rect(pad + 2.0, ab_y - 8.0, cw - 4.0, 52.0, t.surface);
        c.draw_line(pad + 18.0, ab_y - 8.0, pad + cw - 18.0, ab_y - 8.0, t.border_soft, 1.0);
        let mut bx = pad + cw - 18.0;
        bx -= 118.0;
        self.draw_primary_btn(c, bx, ab_y, 118.0, 34.0, Icon::Copy, "نسخ النص", t, UiAction::CopyLive);
        bx -= 128.0;
        self.draw_ghost_btn(c, bx, ab_y, 120.0, 34.0, Icon::Sparkle, "تنسيق ونسخ", t, UiAction::ReformatLive);
        bx -= 100.0;
        self.draw_ghost_btn(c, bx, ab_y, 92.0, 34.0, Icon::Save, "حفظ .txt", t, UiAction::SaveLiveTxt);
        bx -= 90.0;
        self.draw_ghost_btn(c, bx, ab_y, 82.0, 34.0, Icon::Trash, "مسح", t, UiAction::ClearLive);

        // عدّاد الكلمات والحروف
        let words = if is_placeholder {
            0
        } else {
            text_body.split_whitespace().count()
        };
        let chars = if is_placeholder {
            0
        } else {
            text_body.chars().count()
        };
        let badge = format!("{} كلمة · {} حرف", words, chars);
        c.draw_text(&badge, pad + 20.0, ab_y, 160.0, 34.0, 11.5, false, t.muted, TextAlign::Left, true);

        // شريط آخر الإملاءات (مختصر وأنيق)
        let hy = oy + oh + 14.0;
        let hh = h - hy - 14.0;
        c.fill_round_rect(pad, hy, cw, hh, 14.0, t.surface);
        c.stroke_round_rect(pad, hy, cw, hh, 14.0, t.border, 1.0);
        c.draw_text(
            "آخر الإملاءات",
            pad + 120.0,
            hy + 10.0,
            cw - 140.0,
            22.0,
            13.0,
            true,
            t.text,
            TextAlign::Right,
            true,
        );
        if !self.history.is_empty() {
            // زر مسح السجل + أزرار تمرير ▲ ▼ للتصفّح بدون عجلة الماوس!
            let clr_hov = self.is_hover(pad + 16.0, hy + 8.0, 74.0, 24.0);
            c.fill_round_rect(
                pad + 16.0,
                hy + 8.0,
                74.0,
                24.0,
                7.0,
                if clr_hov { t.danger_soft } else { t.surface_2 },
            );
            c.draw_text(
                "مسح السجل",
                pad + 16.0,
                hy + 8.0,
                74.0,
                24.0,
                10.5,
                false,
                if clr_hov { t.danger } else { t.muted },
                TextAlign::Center,
                true,
            );
            self.push_hit(pad + 16.0, hy + 8.0, 74.0, 24.0, UiAction::ClearHistory);

            let max_hs = self.history.len().saturating_sub(2);
            let hs = self.history_scroll.min(max_hs);
            if self.history.len() > 2 {
                let up_hov = self.is_hover(pad + 98.0, hy + 8.0, 28.0, 24.0);
                let dn_hov = self.is_hover(pad + 130.0, hy + 8.0, 28.0, 24.0);
                c.fill_round_rect(pad + 98.0, hy + 8.0, 28.0, 24.0, 6.0, if up_hov { t.surface_hover } else { t.surface_2 });
                c.draw_text("▲", pad + 98.0, hy + 8.0, 28.0, 24.0, 10.0, false, if hs > 0 { t.text } else { t.border }, TextAlign::Center, false);
                self.push_hit(pad + 98.0, hy + 8.0, 28.0, 24.0, UiAction::ScrollHistory(-1));

                c.fill_round_rect(pad + 130.0, hy + 8.0, 28.0, 24.0, 6.0, if dn_hov { t.surface_hover } else { t.surface_2 });
                c.draw_text("▼", pad + 130.0, hy + 8.0, 28.0, 24.0, 10.0, false, if hs < max_hs { t.text } else { t.border }, TextAlign::Center, false);
                self.push_hit(pad + 130.0, hy + 8.0, 28.0, 24.0, UiAction::ScrollHistory(1));

                let range_txt = format!("{}-{} / {}", hs + 1, (hs + 2).min(self.history.len()), self.history.len());
                c.draw_text(&range_txt, pad + 164.0, hy + 8.0, 72.0, 24.0, 10.0, false, t.muted, TextAlign::Center, false);
            }
        }
        if self.history.is_empty() {
            c.draw_text(
                "لا توجد إملاءات محفوظة بعد — ستظهر آخر 20 إملاءً هنا للنسخ السريع.",
                pad + 20.0,
                hy + 42.0,
                cw - 40.0,
                24.0,
                12.0,
                false,
                t.muted,
                TextAlign::Right,
                true,
            );
        } else {
            let max_hs = self.history.len().saturating_sub(2);
            let hs = self.history_scroll.min(max_hs);
            let mut ry = hy + 38.0;
            let visible: Vec<(usize, String, String)> = self
                .history
                .iter()
                .enumerate()
                .skip(hs)
                .take(2)
                .map(|(i, (tm, tx))| (i, tm.clone(), tx.clone()))
                .collect();
            for (idx, tm, txt) in visible {
                let row_hov = self.is_hover(pad + 16.0, ry, cw - 32.0, 26.0);
                c.fill_round_rect(
                    pad + 16.0,
                    ry,
                    cw - 32.0,
                    26.0,
                    7.0,
                    if row_hov { t.surface_hover } else { t.surface_2 },
                );
                c.draw_text(&tm, pad + 24.0, ry, 54.0, 26.0, 10.5, false, t.muted, TextAlign::Left, false);
                c.draw_text(&txt, pad + 82.0, ry, cw - 110.0, 26.0, 11.5, false, t.text, TextAlign::Right, true);
                self.push_hit(pad + 16.0, ry, cw - 32.0, 26.0, UiAction::CopyHistory(idx));
                ry += 30.0;
            }
        }
    }

    fn draw_file_tab(&mut self, c: &mut dyn Canvas, _x: f64, _y: f64, w: f64, h: f64, t: Theme) {
        self.draw_header(
            c,
            w,
            "تفريغ ملف صوتي أو فيديو",
            "اختر أو اسحب ملفًا وأفلته هنا — WAV / MP3 / M4A / MP4 مدمج على ويندوز بدون ffmpeg",
            t,
        );
        let pad = 28.0;
        let cw = w - pad * 2.0;

        if self.file_phase == "done" {
            let oy = 92.0;
            let oh = h - oy - 24.0;
            c.fill_round_rect(pad, oy, cw, oh, 16.0, t.surface);
            c.stroke_round_rect(pad, oy, cw, oh, 16.0, t.border, 1.0);
            c.draw_text(
                &format!("النتيجة — {}", self.file_name),
                pad + 260.0,
                oy + 14.0,
                cw - 282.0,
                24.0,
                13.5,
                true,
                t.accent,
                TextAlign::Right,
                true,
            );
            if !self.file_meta.is_empty() {
                c.draw_text(
                    &self.file_meta,
                    pad + 22.0,
                    oy + 14.0,
                    240.0,
                    24.0,
                    11.0,
                    false,
                    t.muted,
                    TextAlign::Left,
                    true,
                );
            }
            let shown_file = slice_scrolled_text(&self.file_text, self.file_scroll, 820);
            c.draw_text_wrapped(
                &shown_file,
                pad + 22.0,
                oy + 48.0,
                cw - 44.0,
                oh - 110.0,
                16.0,
                false,
                t.text,
                true,
                1.65,
            );
            let ab_y = oy + oh - 50.0;
            let mut bx = pad + cw - 18.0;
            bx -= 104.0;
            self.draw_primary_btn(c, bx, ab_y, 104.0, 36.0, Icon::Copy, "نسخ النص", t, UiAction::CopyFile);
            bx -= 114.0;
            self.draw_ghost_btn(c, bx, ab_y, 106.0, 36.0, Icon::Sparkle, "تنسيق", t, UiAction::ReformatFile);
            bx -= 100.0;
            self.draw_ghost_btn(c, bx, ab_y, 92.0, 36.0, Icon::Save, "حفظ .txt", t, UiAction::SaveFileTxt);
            if !self.file_srt.is_empty() {
                bx -= 100.0;
                self.draw_ghost_btn(c, bx, ab_y, 92.0, 36.0, Icon::Save, "حفظ .srt", t, UiAction::SaveFileSrt);
            }
            if !self.file_vtt.is_empty() {
                bx -= 100.0;
                self.draw_ghost_btn(c, bx, ab_y, 92.0, 36.0, Icon::Save, "حفظ .vtt", t, UiAction::SaveFileVtt);
            }
            bx -= 102.0;
            self.draw_ghost_btn(c, bx, ab_y, 94.0, 36.0, Icon::File, "ملف آخر", t, UiAction::PickFile);
            return;
        }

        // منطقة اختيار الملف الجذابة
        let dy = 96.0;
        let dh = 320.0;
        c.fill_round_rect(pad, dy, cw, dh, 20.0, t.surface);
        c.stroke_round_rect(pad, dy, cw, dh, 20.0, t.border, 1.5);

        let cx = pad + cw / 2.0;
        let cy = dy + 94.0;
        if self.file_phase == "error" {
            c.fill_circle(cx, cy, 42.0, t.danger_soft);
            draw_icon(c, Icon::Stop, cx, cy, 26.0, t.danger);
            c.draw_text(
                "تعذّر تفريغ الملف",
                pad + 40.0,
                dy + 150.0,
                cw - 80.0,
                26.0,
                16.0,
                true,
                t.danger,
                TextAlign::Center,
                true,
            );
            let err_msg = if self.file_error.is_empty() {
                "حدث خطأ غير معروف — راجع ملف mumli.log داخل مجلد البرنامج."
            } else {
                self.file_error.as_str()
            };
            c.draw_text_wrapped(
                err_msg,
                pad + 48.0,
                dy + 184.0,
                cw - 96.0,
                56.0,
                12.5,
                false,
                t.text,
                true,
                1.45,
            );
            self.draw_primary_btn(
                c,
                cx - 108.0,
                dy + 250.0,
                216.0,
                44.0,
                Icon::File,
                "اختر ملفًا آخر",
                t,
                UiAction::PickFile,
            );
        } else if self.file_phase == "working" {
            c.fill_circle(cx, cy, 42.0, t.accent_soft);
            draw_icon(c, Icon::Wave, cx, cy, 34.0, t.accent);
            let title_q = if self.file_queue_count > 0 {
                format!("جارٍ تفريغ: {}  (متبقٍّ {} في الطابور)", self.file_name, self.file_queue_count)
            } else {
                format!("جارٍ تفريغ: {}", self.file_name)
            };
            c.draw_text(
                &title_q,
                pad + 40.0,
                dy + 158.0,
                cw - 80.0,
                26.0,
                15.0,
                true,
                t.text,
                TextAlign::Center,
                true,
            );
            let pw = cw * 0.62;
            let px = pad + (cw - pw) / 2.0;
            let py = dy + 200.0;
            c.fill_round_rect(px, py, pw, 12.0, 6.0, t.surface_2);
            let fw = (pw * self.file_progress.clamp(0.03, 1.0) as f64).max(12.0);
            c.fill_gradient_round_rect(px, py, fw, 12.0, 6.0, t.accent, t.accent_2);
            c.draw_text(
                &format!("{}%", (self.file_progress * 100.0).round() as u32),
                px,
                py + 18.0,
                pw,
                22.0,
                12.5,
                true,
                t.accent,
                TextAlign::Center,
                false,
            );
            self.draw_ghost_btn(c, cx - 56.0, dy + 252.0, 112.0, 36.0, Icon::Stop, "إلغاء", t, UiAction::CancelFile);
        } else {
            c.fill_circle(cx, cy, 42.0, t.accent_soft);
            draw_icon(c, Icon::Wave, cx, cy, 34.0, t.accent);
            self.draw_primary_btn(
                c,
                cx - 108.0,
                dy + 158.0,
                216.0,
                46.0,
                Icon::File,
                "اختر ملفًا صوتيًا",
                t,
                UiAction::PickFile,
            );
            c.draw_text(
                "wav · mp3 · m4a · ogg · flac · opus · mp4 · mkv · webm",
                pad + 40.0,
                dy + 224.0,
                cw - 80.0,
                22.0,
                12.0,
                false,
                t.muted,
                TextAlign::Center,
                false,
            );
            let pw = 340.0;
            let px = cx - pw / 2.0;
            let py = dy + 258.0;
            c.fill_round_rect(px, py, pw, 30.0, 15.0, t.ok_soft);
            draw_icon(c, Icon::Lock, px + pw - 22.0, py + 15.0, 13.0, t.ok);
            c.draw_text(
                "المعالجة محلية 100% — الملف لا يغادر جهازك",
                px + 14.0,
                py,
                pw - 46.0,
                30.0,
                11.5,
                true,
                t.ok,
                TextAlign::Center,
                true,
            );
        }

        // بطاقة المزايا السريعة أسفل منطقة الاختيار
        let my = dy + dh + 22.0;
        let card_gap = 14.0;
        let card_w = (cw - card_gap * 2.0) / 3.0;
        let cards = [
            (Icon::Sparkle, "سرعة فائقة", "تفريغ أسرع 15–20× من الزمن الحقيقي بمسار AVX2"),
            (Icon::Lock, "خصوصية 100%", "كل المعالجة داخل جهازك بدون أي اتصال شبكة"),
            (Icon::Folder, "ذاكرة خفيفة", "ملف exe واحد (~1MB) بدون WebView2 أو بايثون"),
        ];
        for (idx, (ic, heading, desc)) in cards.iter().enumerate() {
            let kx = pad + cw - (idx as f64 + 1.0) * card_w - (idx as f64) * card_gap;
            c.fill_round_rect(kx, my, card_w, 118.0, 14.0, t.surface);
            c.stroke_round_rect(kx, my, card_w, 118.0, 14.0, t.border, 1.0);
            draw_icon(c, *ic, kx + card_w - 28.0, my + 28.0, 18.0, t.accent);
            c.draw_text(heading, kx + 14.0, my + 16.0, card_w - 60.0, 24.0, 13.5, true, t.text, TextAlign::Right, true);
            c.draw_text_wrapped(desc, kx + 14.0, my + 48.0, card_w - 28.0, 58.0, 11.5, false, t.muted, true, 1.5);
        }
    }

    fn draw_settings_tab(&mut self, c: &mut dyn Canvas, _x: f64, _y: f64, w: f64, _h: f64, t: Theme) {
        self.draw_header(
            c,
            w,
            "الإعدادات والتخصيص",
            "كل تعديل يُحفظ تلقائيًا وبأمان ذرّي في settings.json",
            t,
        );
        let pad = 28.0;
        let cw = w - pad * 2.0;

        // بطاقة 1: الصوت واللغة والوضع والسلوك
        let y1 = 88.0;
        let h1 = 308.0;
        c.fill_round_rect(pad, y1, cw, h1, 16.0, t.surface);
        c.stroke_round_rect(pad, y1, cw, h1, 16.0, t.border, 1.0);

        let mut ry = y1 + 10.0;
        // لغة التعرّف
        self.draw_set_row_label(c, pad, ry, cw, "لغة التعرّف الأساسية", t);
        self.draw_pill(c, pad + 20.0, ry + 5.0, 96.0, 32.0, "English", self.settings.lang == "en", t, UiAction::SetLang("en"));
        self.draw_pill(c, pad + 124.0, ry + 5.0, 96.0, 32.0, "العربية", self.settings.lang == "ar", t, UiAction::SetLang("ar"));
        ry += 44.0;
        c.draw_line(pad + 20.0, ry, pad + cw - 20.0, ry, t.border_soft, 1.0);

        // اللهجة العربية
        ry += 5.0;
        self.draw_set_row_label(c, pad, ry, cw, "اللهجة العربية (لرفع الدقة)", t);
        let mut lx = pad + 20.0;
        for (val, lbl) in [("ar-IQ", "عراقي"), ("ar-Gulf", "خليجي"), ("ar-Levantine", "شامي"), ("ar-EG", "مصري"), ("ar", "فصحى")] {
            let pw = 68.0;
            self.draw_pill(c, lx, ry + 5.0, pw, 32.0, lbl, self.settings.dialect == val, t, UiAction::SetDialect(val));
            lx += pw + 6.0;
        }
        ry += 44.0;
        c.draw_line(pad + 20.0, ry, pad + cw - 20.0, ry, t.border_soft, 1.0);

        // وضع الإملاء
        ry += 5.0;
        self.draw_set_row_label(c, pad, ry, cw, "وضع الإملاء الافتراضي", t);
        self.draw_pill(c, pad + 20.0, ry + 5.0, 92.0, 32.0, "كود", self.settings.mode == "code", t, UiAction::SetMode("code"));
        self.draw_pill(c, pad + 120.0, ry + 5.0, 92.0, 32.0, "أوامر", self.settings.mode == "command", t, UiAction::SetMode("command"));
        self.draw_pill(c, pad + 220.0, ry + 5.0, 92.0, 32.0, "إملاء", self.settings.mode == "dictate", t, UiAction::SetMode("dictate"));
        ry += 44.0;
        c.draw_line(pad + 20.0, ry, pad + cw - 20.0, ry, t.border_soft, 1.0);

        // السرعة
        ry += 5.0;
        self.draw_set_row_label(c, pad, ry, cw, "سرعة التحويل والأداء", t);
        self.draw_pill(c, pad + 20.0, ry + 5.0, 96.0, 32.0, "أعلى دقة", self.settings.speed == "accurate", t, UiAction::SetSpeed("accurate"));
        self.draw_pill(c, pad + 124.0, ry + 5.0, 96.0, 32.0, "متوازن", self.settings.speed == "balanced", t, UiAction::SetSpeed("balanced"));
        self.draw_pill(c, pad + 228.0, ry + 5.0, 106.0, 32.0, "سرعة قصوى", self.settings.speed == "fast", t, UiAction::SetSpeed("fast"));
        ry += 44.0;
        c.draw_line(pad + 20.0, ry, pad + cw - 20.0, ry, t.border_soft, 1.0);

        // اختيار الميكروفون (عرض أوسع لقراءة الاسم الكامل)
        ry += 5.0;
        self.draw_set_row_label(c, pad, ry, cw, "الميكروفون المستخدم", t);
        let mic_lbl = if self.settings.mic.trim().is_empty() {
            "الافتراضي للنظام (اضغط للتبديل)".to_string()
        } else {
            let short: String = self.settings.mic.chars().take(34).collect();
            format!("مايك: {}", short)
        };
        self.draw_pill(
            c,
            pad + 20.0,
            ry + 5.0,
            340.0,
            32.0,
            &mic_lbl,
            !self.settings.mic.trim().is_empty(),
            t,
            UiAction::CycleMic,
        );
        ry += 44.0;
        c.draw_line(pad + 20.0, ry, pad + cw - 20.0, ry, t.border_soft, 1.0);

        // سلوك التطبيق (4 أزرار متناسقة: إلغاء الضوضاء · النغمة · نسخ تلقائي · بدء مخفيًا)
        ry += 5.0;
        self.draw_set_row_label(c, pad, ry, cw, "سلوك التطبيق والصوت", t);
        self.draw_pill(
            c,
            pad + 20.0,
            ry + 5.0,
            128.0,
            32.0,
            if self.settings.noise_suppress { "✓ إلغاء الضوضاء" } else { "إلغاء الضوضاء" },
            self.settings.noise_suppress,
            t,
            UiAction::ToggleNoiseSuppress,
        );
        self.draw_pill(
            c,
            pad + 154.0,
            ry + 5.0,
            106.0,
            32.0,
            if self.settings.beep { "✓ النغمة" } else { "النغمة" },
            self.settings.beep,
            t,
            UiAction::ToggleBeep,
        );
        self.draw_pill(
            c,
            pad + 266.0,
            ry + 5.0,
            142.0,
            32.0,
            if self.settings.auto_copy_file { "✓ نسخ تلقائي للملف" } else { "نسخ تلقائي للملف" },
            self.settings.auto_copy_file,
            t,
            UiAction::ToggleAutoCopyFile,
        );
        self.draw_pill(
            c,
            pad + 414.0,
            ry + 5.0,
            108.0,
            32.0,
            if self.settings.start_minimized { "✓ بدء مخفيًا" } else { "بدء مخفيًا" },
            self.settings.start_minimized,
            t,
            UiAction::ToggleStartMinimized,
        );

        // بطاقة 2: الاختصار العام + وضع اضغط-وتكلّم (Push-to-Talk)
        let y2 = y1 + h1 + 14.0;
        let h2 = 96.0;
        c.fill_round_rect(pad, y2, cw, h2, 16.0, t.surface);
        c.stroke_round_rect(pad, y2, cw, h2, 16.0, t.border, 1.0);
        c.draw_text("الاختصار العام لبدء وإيقاف الإملاء", pad + 200.0, y2 + 12.0, cw - 222.0, 24.0, 13.5, true, t.text, TextAlign::Right, true);
        self.draw_pill(
            c,
            pad + 22.0,
            y2 + 9.0,
            162.0,
            28.0,
            if self.settings.ptt { "✓ اضغط وتكلّم (PTT)" } else { "وضع: اضغط للتبديل" },
            self.settings.ptt,
            t,
            UiAction::TogglePtt,
        );
        let mut hx = pad + 22.0;
        for (val, lbl) in [
            ("off", "معطّل"),
            ("f9", "F9"),
            ("f8", "F8"),
            ("ctrl+shift+space", "Ctrl+Shift+Space"),
            ("ctrl+alt+space", "Ctrl+Alt+Space"),
            ("ctrl+alt+m", "Ctrl+Alt+M"),
        ] {
            let pw = if lbl.len() > 12 { 132.0 } else if lbl.len() > 4 { 104.0 } else { 64.0 };
            self.draw_pill(c, hx, y2 + 46.0, pw, 34.0, lbl, self.settings.hotkey == val, t, UiAction::SetHotkey(val));
            hx += pw + 8.0;
        }

        // بطاقة 3: الملفات المتقدّمة، التشغيل التلقائي، والفحص الذاتي
        let y3 = y2 + h2 + 14.0;
        let h3 = 104.0;
        c.fill_round_rect(pad, y3, cw, h3, 16.0, t.surface);
        c.stroke_round_rect(pad, y3, cw, h3, 16.0, t.border, 1.0);
        c.draw_text("أدوات سريعة والتشغيل مع ويندوز", pad + 22.0, y3 + 12.0, cw - 44.0, 22.0, 13.5, true, t.text, TextAlign::Right, true);

        let bw = (cw - 80.0) / 6.0;
        let mut fx = pad + cw - 20.0;
        fx -= bw;
        self.draw_ghost_btn(c, fx, y3 + 48.0, bw, 38.0, Icon::Settings, "settings", t, UiAction::OpenSettingsFile);
        fx -= bw + 8.0;
        self.draw_ghost_btn(c, fx, y3 + 48.0, bw, 38.0, Icon::Keyboard, "أوامري", t, UiAction::OpenCommandsFile);
        fx -= bw + 8.0;
        self.draw_ghost_btn(c, fx, y3 + 48.0, bw, 38.0, Icon::File, "notes.txt", t, UiAction::OpenNotesFile);
        fx -= bw + 8.0;
        self.draw_ghost_btn(c, fx, y3 + 48.0, bw, 38.0, Icon::Folder, "المجلد", t, UiAction::OpenAppFolder);
        fx -= bw + 8.0;
        self.draw_pill(
            c,
            fx,
            y3 + 48.0,
            bw,
            38.0,
            if self.autostart { "✓ مع ويندوز" } else { "مع ويندوز" },
            self.autostart,
            t,
            UiAction::ToggleAutostart,
        );
        fx -= bw + 8.0;
        self.draw_primary_btn(c, fx, y3 + 48.0, bw, 38.0, Icon::Check, "فحص ذاتي", t, UiAction::RunSelftest);
    }

    fn draw_guide_tab(&mut self, c: &mut dyn Canvas, _x: f64, _y: f64, w: f64, h: f64, t: Theme) {
        let filtered: Vec<crate::catalog::CatalogItem> = crate::catalog::filter_catalog(
            &self.guide_items,
            self.guide_category,
            &self.guide_query,
        )
        .into_iter()
        .cloned()
        .collect();
        let total = filtered.len();
        let subtitle = format!(
            "{} أمر متاح (مرّر بعجلة الماوس) — اضغط «تعديل» لتغيير عبارة أو اختصار أي أمر",
            total
        );
        self.draw_header(c, w, "دليل كل الأوامر (قابل للتعديل)", &subtitle, t);

        let pad = 24.0;
        let cw = w - pad * 2.0;

        // شريط الأدوات العلوي: بحث + مسح + + أمر جديد
        let top_y = 84.0;
        self.draw_primary_btn(c, pad, top_y, 118.0, 32.0, Icon::Sparkle, "+ أمر جديد", t, UiAction::AddCustomCommand);
        let search_lbl = if self.guide_query.trim().is_empty() {
            "بحث في الأوامر...".to_string()
        } else {
            format!("بحث: {}", self.guide_query.chars().take(18).collect::<String>())
        };
        self.draw_ghost_btn(c, pad + 126.0, top_y, 186.0, 32.0, Icon::Target, &search_lbl, t, UiAction::PromptGuideSearch);
        if !self.guide_query.trim().is_empty() {
            self.draw_ghost_btn(c, pad + 318.0, top_y, 76.0, 32.0, Icon::Trash, "مسح", t, UiAction::ClearGuideSearch);
        }
        let hint_badge = "قل «ارقام» للضغط على أي زر بالشاشة!";
        c.draw_text(hint_badge, pad + 402.0, top_y, cw - 402.0, 32.0, 11.2, true, t.accent, TextAlign::Right, true);

        // شريط تصنيف الأقسام
        let cat_y = top_y + 40.0;
        let mut cx = pad + cw;
        for &cat in crate::catalog::CATEGORIES {
            let pw = match cat {
                "ماوس وأزرار" => 96.0,
                "مخصّصة" => 74.0,
                "الكل" => 58.0,
                _ => 66.0,
            };
            cx -= pw;
            if cx >= pad {
                let on = self.guide_category == cat;
                self.draw_pill(c, cx, cat_y, pw, 28.0, cat, on, t, UiAction::SetGuideCategory(cat));
            }
            cx -= 6.0;
        }

        // إطار الجدول القابل للتمرير
        let ly = cat_y + 38.0;
        let lh = (h - ly - 14.0).max(260.0);
        c.fill_round_rect(pad, ly, cw, lh, 14.0, t.surface);
        c.stroke_round_rect(pad, ly, cw, lh, 14.0, t.border, 1.0);

        // رأس الأعمدة
        let hh = 34.0;
        c.draw_line(pad + 14.0, ly + hh, pad + cw - 14.0, ly + hh, t.border_soft, 1.0);
        c.draw_text("الأمر", pad + cw - 208.0, ly, 188.0, hh, 11.5, true, t.muted, TextAlign::Right, true);
        c.draw_text("تقول بالصوت", pad + cw - 472.0, ly, 250.0, hh, 11.5, true, t.muted, TextAlign::Right, true);
        c.draw_text("الإجراء / الاختصار", pad + 98.0, ly, cw - 580.0, hh, 11.5, true, t.muted, TextAlign::Right, true);
        c.draw_text("تحرير", pad + 18.0, ly, 72.0, hh, 11.5, true, t.muted, TextAlign::Center, true);

        let row_h = 46.0;
        let visible = ((lh - hh - 26.0) / row_h).floor().max(1.0) as usize;
        let max_scroll = total.saturating_sub(visible) as i32;
        let start = self.guide_scroll.clamp(0, max_scroll) as usize;
        let end = (start + visible).min(total);

        if filtered.is_empty() {
            c.draw_text(
                "لا توجد أوامر تطابق بحثك الحالي.",
                pad + 20.0,
                ly + hh + 60.0,
                cw - 40.0,
                32.0,
                13.5,
                false,
                t.muted,
                TextAlign::Center,
                true,
            );
        }

        for (slot, it) in filtered[start..end].iter().enumerate() {
            let ry = ly + hh + (slot as f64) * row_h;
            if slot % 2 == 1 {
                c.fill_rect(pad + 4.0, ry + 1.0, cw - 8.0, row_h - 2.0, Color::rgba(255, 255, 255, if self.dark { 0.02 } else { 0.0 }));
            }
            if slot > 0 {
                c.draw_line(pad + 14.0, ry, pad + cw - 14.0, ry, t.border_soft, 1.0);
            }

            let lbl_col = if it.disabled { t.muted } else { t.text };
            let badge = if it.disabled {
                " [معطّل]"
            } else if it.overridden {
                " [معدّل]"
            } else {
                ""
            };
            let lbl_disp: String = format!("{}{}", it.label, badge).chars().take(28).collect();
            c.draw_text(&lbl_disp, pad + cw - 208.0, ry, 188.0, row_h, 11.4, true, if it.overridden { t.accent } else { lbl_col }, TextAlign::Right, true);

            let aliases_s: String = it.aliases.iter().take(3).cloned().collect::<Vec<_>>().join(" · ");
            let aliases_disp: String = aliases_s.chars().take(38).collect();
            c.draw_text(&aliases_disp, pad + cw - 472.0, ry, 250.0, row_h, 11.0, false, lbl_col, TextAlign::Right, aliases_disp.chars().any(|ch| ('\u{0600}'..='\u{06FF}').contains(&ch)));

            let acts_s = it.actions.join(" → ");
            let acts_disp: String = acts_s.chars().take(36).collect();
            let acts_rtl = acts_disp.chars().any(|ch| ('\u{0600}'..='\u{06FF}').contains(&ch));
            c.draw_text(&acts_disp, pad + 96.0, ry, cw - 576.0, row_h, 10.4, false, t.muted, TextAlign::Right, acts_rtl);

            if it.editable {
                // نجد الفهرس الفعلي داخل self.guide_items لإرساله عند النقر
                let real_idx = self.guide_items.iter().position(|x| x.id == it.id).unwrap_or(0);
                self.draw_ghost_btn(
                    c,
                    pad + 18.0,
                    ry + 8.0,
                    72.0,
                    30.0,
                    Icon::Settings,
                    "تعديل",
                    t,
                    UiAction::EditCommandIndex(real_idx),
                );
            } else {
                c.draw_text("أساسي", pad + 18.0, ry, 72.0, row_h, 10.5, false, t.muted, TextAlign::Center, true);
            }
        }

        // شريط التمرير السفلي مع أزرار ▲ / ▼ للتصفّح بدون عجلة الماوس!
        let by = ly + lh - 30.0;
        let up_hov = self.is_hover(pad + cw - 126.0, by, 108.0, 24.0);
        c.fill_round_rect(pad + cw - 126.0, by, 108.0, 24.0, 7.0, if up_hov { t.surface_hover } else { t.surface_2 });
        c.stroke_round_rect(pad + cw - 126.0, by, 108.0, 24.0, 7.0, t.border, 1.0);
        c.draw_text(
            "▲ الصفحة السابقة",
            pad + cw - 126.0,
            by,
            108.0,
            24.0,
            10.2,
            false,
            if start > 0 { t.text } else { t.muted },
            TextAlign::Center,
            true,
        );
        self.push_hit(pad + cw - 126.0, by, 108.0, 24.0, UiAction::ScrollGuide(-(visible as i32)));

        let dn_hov = self.is_hover(pad + 18.0, by, 108.0, 24.0);
        c.fill_round_rect(pad + 18.0, by, 108.0, 24.0, 7.0, if dn_hov { t.surface_hover } else { t.surface_2 });
        c.stroke_round_rect(pad + 18.0, by, 108.0, 24.0, 7.0, t.border, 1.0);
        c.draw_text(
            "▼ الصفحة التالية",
            pad + 18.0,
            by,
            108.0,
            24.0,
            10.2,
            false,
            if end < total { t.text } else { t.muted },
            TextAlign::Center,
            true,
        );
        self.push_hit(pad + 18.0, by, 108.0, 24.0, UiAction::ScrollGuide(visible as i32));

        let foot_s = if total > 0 {
            format!("عرض {}–{} من {}", start + 1, end, total)
        } else {
            "0 أمر".into()
        };
        c.draw_text(&foot_s, pad + 132.0, by, cw - 264.0, 24.0, 10.8, false, t.muted, TextAlign::Center, true);
    }

    fn draw_set_row_label(&self, c: &mut dyn Canvas, pad: f64, ry: f64, cw: f64, lbl: &str, t: Theme) {
        c.draw_text(lbl, pad + cw - 260.0, ry, 240.0, 42.0, 13.0, true, t.text, TextAlign::Right, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pill(
        &mut self,
        c: &mut dyn Canvas,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        label: &str,
        active: bool,
        t: Theme,
        action: UiAction,
    ) {
        let hov = self.is_hover(x, y, w, h);
        if active {
            c.fill_gradient_round_rect(x, y, w, h, 9.0, t.accent, t.accent_2);
        } else {
            c.fill_round_rect(x, y, w, h, 9.0, if hov { t.surface_hover } else { t.surface_2 });
            c.stroke_round_rect(x, y, w, h, 9.0, t.border, 1.0);
        }
        c.draw_text(
            label,
            x + 4.0,
            y,
            w - 8.0,
            h,
            11.5,
            active,
            if active { t.accent_text } else { t.text },
            TextAlign::Center,
            label.chars().any(|ch| ('\u{0600}'..='\u{06FF}').contains(&ch)),
        );
        self.push_hit(x, y, w, h, action);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_primary_btn(
        &mut self,
        c: &mut dyn Canvas,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        icon: Icon,
        label: &str,
        t: Theme,
        action: UiAction,
    ) {
        c.fill_gradient_round_rect(x, y, w, h, 10.0, t.accent, t.accent_2);
        draw_icon(c, icon, x + w - 22.0, y + h / 2.0, 14.0, t.accent_text);
        c.draw_text(label, x + 8.0, y, w - 38.0, h, 12.0, true, t.accent_text, TextAlign::Center, true);
        self.push_hit(x, y, w, h, action);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_ghost_btn(
        &mut self,
        c: &mut dyn Canvas,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        icon: Icon,
        label: &str,
        t: Theme,
        action: UiAction,
    ) {
        let hov = self.is_hover(x, y, w, h);
        c.fill_round_rect(x, y, w, h, 10.0, if hov { t.surface_hover } else { t.surface_2 });
        c.stroke_round_rect(x, y, w, h, 10.0, t.border, 1.0);
        draw_icon(c, icon, x + w - 20.0, y + h / 2.0, 13.5, t.muted);
        let rtl = label.chars().any(|ch| ('\u{0600}'..='\u{06FF}').contains(&ch));
        c.draw_text(label, x + 8.0, y, w - 36.0, h, 11.8, false, t.text, TextAlign::Center, rtl);
        self.push_hit(x, y, w, h, action);
    }
}

/// قصّ ذكي للنص الطويل عند التمرير بعجلة الماوس (0 = من البداية).
pub fn slice_scrolled_text(text: &str, scroll_lines: i32, window_chars: usize) -> String {
    let total = text.chars().count();
    if total <= window_chars {
        return text.to_string();
    }
    let skip = (scroll_lines.max(0) as usize) * 60;
    let max_skip = total.saturating_sub(window_chars / 2);
    let actual_skip = skip.min(max_skip);
    let sliced: String = text.chars().skip(actual_skip).take(window_chars).collect();
    if actual_skip > 0 {
        format!("…{}", sliced)
    } else {
        sliced
    }
}

/// متابعة تلقائية لآخر الكلمات أثناء الإملاء الحي (0 = الأحدث، وكلما ارتفعت القيمة نرجع للوراء).
pub fn slice_scrolled_tail(text: &str, scroll_back_steps: i32, window_chars: usize) -> String {
    let total = text.chars().count();
    if total <= window_chars {
        return text.to_string();
    }
    let back = (scroll_back_steps.max(0) as usize) * 60;
    let end = total.saturating_sub(back).max(window_chars.min(total));
    let start = end.saturating_sub(window_chars);
    let sliced: String = text.chars().skip(start).take(end - start).collect();
    if start > 0 {
        format!("…{}", sliced)
    } else {
        sliced
    }
}

/// أيقونات خطّية نظيفة مرسومة متّجهيًا (لا إيموجي ولا ملفات صور).
pub fn draw_icon(c: &mut dyn Canvas, icon: Icon, cx: f64, cy: f64, s: f64, col: Color) {
    let r = s * 0.45;
    let lw = (s * 0.1).clamp(1.4, 2.4);
    match icon {
        Icon::Mic => {
            c.stroke_round_rect(cx - r * 0.45, cy - r * 0.95, r * 0.9, r * 1.25, r * 0.45, col, lw);
            c.draw_line(cx - r * 0.78, cy + r * 0.1, cx - r * 0.78, cy + r * 0.35, col, lw);
            c.draw_line(cx + r * 0.78, cy + r * 0.1, cx + r * 0.78, cy + r * 0.35, col, lw);
            c.draw_line(cx - r * 0.78, cy + r * 0.35, cx + r * 0.78, cy + r * 0.35, col, lw);
            c.draw_line(cx, cy + r * 0.35, cx, cy + r * 0.92, col, lw);
            c.draw_line(cx - r * 0.45, cy + r * 0.92, cx + r * 0.45, cy + r * 0.92, col, lw);
        }
        Icon::Stop => {
            c.fill_round_rect(cx - r * 0.7, cy - r * 0.7, r * 1.4, r * 1.4, r * 0.25, col);
        }
        Icon::File => {
            c.stroke_round_rect(cx - r * 0.65, cy - r * 0.85, r * 1.3, r * 1.7, 2.5, col, lw);
            c.draw_line(cx - r * 0.35, cy - r * 0.2, cx + r * 0.35, cy - r * 0.2, col, lw);
            c.draw_line(cx - r * 0.35, cy + r * 0.25, cx + r * 0.35, cy + r * 0.25, col, lw);
        }
        Icon::Settings => {
            c.stroke_round_rect(cx - r * 0.45, cy - r * 0.45, r * 0.9, r * 0.9, r * 0.45, col, lw);
            for (dx, dy) in [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0), (-0.7, -0.7), (0.7, -0.7), (-0.7, 0.7), (0.7, 0.7)] {
                c.draw_line(cx + dx * r * 0.52, cy + dy * r * 0.52, cx + dx * r * 0.85, cy + dy * r * 0.85, col, lw);
            }
        }
        Icon::Book => {
            c.stroke_round_rect(cx - r * 0.72, cy - r * 0.82, r * 1.44, r * 1.64, 2.5, col, lw);
            c.draw_line(cx - r * 0.25, cy - r * 0.82, cx - r * 0.25, cy + r * 0.82, col, lw);
        }
        Icon::Sun => {
            c.fill_circle(cx, cy, r * 0.42, col);
            for (dx, dy) in [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0), (-0.7, -0.7), (0.7, -0.7), (-0.7, 0.7), (0.7, 0.7)] {
                c.draw_line(cx + dx * r * 0.62, cy + dy * r * 0.62, cx + dx * r * 0.95, cy + dy * r * 0.95, col, lw);
            }
        }
        Icon::Moon => {
            c.fill_circle(cx, cy, r * 0.72, col);
        }
        Icon::Copy => {
            c.stroke_round_rect(cx - r * 0.35, cy - r * 0.35, r * 1.0, r * 1.05, 2.0, col, lw);
            c.draw_line(cx - r * 0.68, cy - r * 0.72, cx + r * 0.25, cy - r * 0.72, col, lw);
            c.draw_line(cx - r * 0.68, cy - r * 0.72, cx - r * 0.68, cy + r * 0.28, col, lw);
        }
        Icon::Sparkle => {
            c.draw_line(cx, cy - r * 0.85, cx, cy + r * 0.85, col, lw);
            c.draw_line(cx - r * 0.85, cy, cx + r * 0.85, cy, col, lw);
            c.draw_line(cx - r * 0.45, cy - r * 0.45, cx + r * 0.45, cy + r * 0.45, col, lw * 0.8);
            c.draw_line(cx + r * 0.45, cy - r * 0.45, cx - r * 0.45, cy + r * 0.45, col, lw * 0.8);
        }
        Icon::Trash => {
            c.draw_line(cx - r * 0.75, cy - r * 0.45, cx + r * 0.75, cy - r * 0.45, col, lw);
            c.stroke_round_rect(cx - r * 0.55, cy - r * 0.45, r * 1.1, r * 1.25, 2.0, col, lw);
            c.draw_line(cx - r * 0.3, cy - r * 0.78, cx + r * 0.3, cy - r * 0.78, col, lw);
        }
        Icon::Save => {
            c.stroke_round_rect(cx - r * 0.75, cy - r * 0.75, r * 1.5, r * 1.5, 2.0, col, lw);
            c.stroke_round_rect(cx - r * 0.38, cy - r * 0.75, r * 0.76, r * 0.5, 1.0, col, lw);
            c.stroke_round_rect(cx - r * 0.45, cy + r * 0.12, r * 0.9, r * 0.62, 1.0, col, lw);
        }
        Icon::Lock => {
            c.stroke_round_rect(cx - r * 0.65, cy - r * 0.05, r * 1.3, r * 0.85, 2.0, col, lw);
            c.stroke_round_rect(cx - r * 0.38, cy - r * 0.78, r * 0.76, r * 0.9, r * 0.38, col, lw);
        }
        Icon::Wave => {
            for (dx, hy) in [(-0.75, 0.3), (-0.37, 0.72), (0.0, 0.95), (0.37, 0.62), (0.75, 0.32)] {
                c.draw_line(cx + dx * r, cy - hy * r, cx + dx * r, cy + hy * r, col, lw * 1.35);
            }
        }
        Icon::Target => {
            c.stroke_round_rect(cx - r * 0.8, cy - r * 0.8, r * 1.6, r * 1.6, r * 0.8, col, lw);
            c.fill_circle(cx, cy, r * 0.28, col);
        }
        Icon::Folder => {
            c.stroke_round_rect(cx - r * 0.82, cy - r * 0.45, r * 1.64, r * 1.18, 2.5, col, lw);
            c.draw_line(cx - r * 0.82, cy - r * 0.45, cx - r * 0.1, cy - r * 0.75, col, lw);
        }
        Icon::Check => {
            c.draw_line(cx - r * 0.68, cy + r * 0.05, cx - r * 0.15, cy + r * 0.58, col, lw * 1.25);
            c.draw_line(cx - r * 0.15, cy + r * 0.58, cx + r * 0.72, cy - r * 0.55, col, lw * 1.25);
        }
        Icon::Keyboard => {
            c.stroke_round_rect(cx - r * 0.88, cy - r * 0.52, r * 1.76, r * 1.04, 2.5, col, lw);
            c.draw_line(cx - r * 0.42, cy + r * 0.18, cx + r * 0.42, cy + r * 0.18, col, lw);
        }
    }
}
