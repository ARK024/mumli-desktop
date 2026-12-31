//! منطق شبكة الماوس التفاعلية 3×3 (Talon-style Mouse Grid) — نقية وقابلة للاختبار على كل الأنظمة.
//!
//! - «شبكة» / «grid»: تقسّم الشاشة إلى 9 مربعات (1–9، ترتيب آلة حاسبة/هاتف من أعلى اليسار لأسفل اليمين)
//! - «واحد»..«تسعة» / «1»..«9»: تضييق الشبكة داخل المربع المختار وتحريك المؤشر إلى مركزه
//! - «رجوع» / «back»: التراجع خطوة واحدة للخلف
//! - «اضغط» / «كليك» / «دبل كليك» / «كليك يمين»: تنفيذ النقر وإغلاق الشبكة

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl GridRect {
    pub fn center(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }

    pub fn cell(self, digit: u8) -> Option<GridRect> {
        if !(1..=9).contains(&digit) {
            return None;
        }
        let idx = (digit - 1) as i32;
        let row = idx / 3;
        let col = idx % 3;
        let cw = (self.w / 3).max(6);
        let ch = (self.h / 3).max(6);
        Some(GridRect {
            x: self.x + col * cw,
            y: self.y + row * ch,
            w: if col == 2 { self.w - cw * 2 } else { cw },
            h: if row == 2 { self.h - ch * 2 } else { ch },
        })
    }
}

#[derive(Debug, Clone)]
pub struct MouseGridState {
    pub active: bool,
    pub rect: GridRect,
    pub history: Vec<GridRect>,
}

impl Default for MouseGridState {
    fn default() -> Self {
        Self {
            active: false,
            rect: GridRect {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080,
            },
            history: Vec::new(),
        }
    }
}

impl MouseGridState {
    pub fn open(&mut self, screen_w: i32, screen_h: i32) {
        self.active = true;
        self.history.clear();
        self.rect = GridRect {
            x: 0,
            y: 0,
            w: screen_w.max(300),
            h: screen_h.max(200),
        };
    }

    pub fn close(&mut self) {
        self.active = false;
        self.history.clear();
    }

    pub fn narrow(&mut self, digit: u8) -> Option<(i32, i32)> {
        if !self.active {
            return None;
        }
        let next = self.rect.cell(digit)?;
        self.history.push(self.rect);
        self.rect = next;
        Some(self.rect.center())
    }

    pub fn step_back(&mut self) -> Option<(i32, i32)> {
        if !self.active {
            return None;
        }
        let prev = self.history.pop()?;
        self.rect = prev;
        Some(self.rect.center())
    }

    pub fn parse_digit(raw: &str) -> Option<u8> {
        let norm = crate::commands::normalize(raw);
        match norm.as_str() {
            "1" | "١" | "واحد" | "واحده" | "مربع واحد" | "one" => Some(1),
            "2" | "٢" | "اثنين" | "اتنين" | "مربع اثنين" | "two" => Some(2),
            "3" | "٣" | "ثلاثه" | "تلاته" | "مربع ثلاثه" | "three" => Some(3),
            "4" | "٤" | "اربعه" | "اربع" | "مربع اربعه" | "four" => Some(4),
            "5" | "٥" | "خمسه" | "خمس" | "وسط" | "منتصف" | "five" => Some(5),
            "6" | "٦" | "سته" | "ست" | "مربع سته" | "six" => Some(6),
            "7" | "٧" | "سبعه" | "سبع" | "مربع سبعه" | "seven" => Some(7),
            "8" | "٨" | "ثمانيه" | "تمانيه" | "مربع ثمانيه" | "eight" => Some(8),
            "9" | "٩" | "تسعه" | "تسع" | "مربع تسعه" | "nine" => Some(9),
            _ => None,
        }
    }
}
