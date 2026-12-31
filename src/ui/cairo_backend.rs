//! خلفية رسم لينكس عبر `PangoCairo` + `HarfBuzz` (تشكيل عربي RTL مثالي)
//! وتصدير مباشر للقطات شاشة PNG بدون أي تبعيات Rust خارجية!

#[cfg(unix)]
pub mod imp {
    use std::f64::consts::PI;
    use std::ffi::{CString, c_char, c_double, c_int, c_void};
    use std::path::Path;

    use crate::ui::{Canvas, Color, TextAlign, UiState, WIN_H, WIN_W};

    const CAIRO_FORMAT_ARGB32: c_int = 0;
    const PANGO_ALIGN_LEFT: c_int = 0;
    const PANGO_ALIGN_CENTER: c_int = 1;
    const PANGO_ALIGN_RIGHT: c_int = 2;
    const PANGO_WRAP_WORD_CHAR: c_int = 2;
    const PANGO_WEIGHT_NORMAL: c_int = 400;
    const PANGO_WEIGHT_BOLD: c_int = 700;
    const PANGO_SCALE: c_int = 1024;

    #[link(name = "cairo")]
    unsafe extern "C" {
        fn cairo_image_surface_create(format: c_int, width: c_int, height: c_int) -> *mut c_void;
        fn cairo_surface_destroy(surface: *mut c_void);
        fn cairo_surface_write_to_png(surface: *mut c_void, filename: *const c_char) -> c_int;
        fn cairo_create(target: *mut c_void) -> *mut c_void;
        fn cairo_destroy(cr: *mut c_void);
        fn cairo_set_source_rgba(cr: *mut c_void, r: c_double, g: c_double, b: c_double, a: c_double);
        fn cairo_set_line_width(cr: *mut c_void, w: c_double);
        fn cairo_set_line_cap(cr: *mut c_void, cap: c_int);
        fn cairo_rectangle(cr: *mut c_void, x: c_double, y: c_double, w: c_double, h: c_double);
        fn cairo_fill(cr: *mut c_void);
        fn cairo_stroke(cr: *mut c_void);
        fn cairo_new_sub_path(cr: *mut c_void);
        fn cairo_arc(cr: *mut c_void, xc: c_double, yc: c_double, r: c_double, a1: c_double, a2: c_double);
        fn cairo_close_path(cr: *mut c_void);
        fn cairo_move_to(cr: *mut c_void, x: c_double, y: c_double);
        fn cairo_line_to(cr: *mut c_void, x: c_double, y: c_double);
        fn cairo_pattern_create_linear(x0: c_double, y0: c_double, x1: c_double, y1: c_double) -> *mut c_void;
        fn cairo_pattern_add_color_stop_rgba(p: *mut c_void, off: c_double, r: c_double, g: c_double, b: c_double, a: c_double);
        fn cairo_set_source(cr: *mut c_void, p: *mut c_void);
        fn cairo_pattern_destroy(p: *mut c_void);
        fn cairo_save(cr: *mut c_void);
        fn cairo_restore(cr: *mut c_void);
    }

    #[link(name = "pangocairo-1.0")]
    unsafe extern "C" {
        fn pango_cairo_create_layout(cr: *mut c_void) -> *mut c_void;
        fn pango_cairo_show_layout(cr: *mut c_void, layout: *mut c_void);
    }

    #[link(name = "pango-1.0")]
    unsafe extern "C" {
        fn pango_layout_set_text(layout: *mut c_void, text: *const c_char, length: c_int);
        fn pango_layout_set_width(layout: *mut c_void, width: c_int);
        fn pango_layout_set_wrap(layout: *mut c_void, wrap: c_int);
        fn pango_layout_set_alignment(layout: *mut c_void, align: c_int);
        fn pango_layout_set_auto_dir(layout: *mut c_void, auto_dir: c_int);
        fn pango_layout_set_spacing(layout: *mut c_void, spacing: c_int);
        fn pango_layout_set_font_description(layout: *mut c_void, desc: *const c_void);
        fn pango_layout_get_pixel_size(layout: *mut c_void, w: *mut c_int, h: *mut c_int);
        fn pango_font_description_new() -> *mut c_void;
        fn pango_font_description_set_family(desc: *mut c_void, family: *const c_char);
        fn pango_font_description_set_absolute_size(desc: *mut c_void, size: c_double);
        fn pango_font_description_set_weight(desc: *mut c_void, weight: c_int);
        fn pango_font_description_free(desc: *mut c_void);
    }

    #[link(name = "gobject-2.0")]
    unsafe extern "C" {
        fn g_object_unref(obj: *mut c_void);
    }

    pub struct CairoCanvas {
        cr: *mut c_void,
    }

    impl CairoCanvas {
        fn round_rect_path(&self, x: f64, y: f64, w: f64, h: f64, r: f64) {
            let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
            unsafe {
                cairo_new_sub_path(self.cr);
                cairo_arc(self.cr, x + w - r, y + r, r, -PI / 2.0, 0.0);
                cairo_arc(self.cr, x + w - r, y + h - r, r, 0.0, PI / 2.0);
                cairo_arc(self.cr, x + r, y + h - r, r, PI / 2.0, PI);
                cairo_arc(self.cr, x + r, y + r, r, PI, 3.0 * PI / 2.0);
                cairo_close_path(self.cr);
            }
        }

        fn set_color(&self, col: Color) {
            unsafe {
                cairo_set_source_rgba(
                    self.cr,
                    col.r as f64 / 255.0,
                    col.g as f64 / 255.0,
                    col.b as f64 / 255.0,
                    col.a,
                );
            }
        }
    }

    impl Canvas for CairoCanvas {
        fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: Color) {
            self.set_color(color);
            unsafe {
                cairo_rectangle(self.cr, x, y, w, h);
                cairo_fill(self.cr);
            }
        }

        fn fill_round_rect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, color: Color) {
            self.set_color(color);
            self.round_rect_path(x, y, w, h, r);
            unsafe { cairo_fill(self.cr) };
        }

        fn fill_gradient_round_rect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, c1: Color, c2: Color) {
            unsafe {
                let pat = cairo_pattern_create_linear(x, y, x + w, y + h);
                cairo_pattern_add_color_stop_rgba(pat, 0.0, c1.r as f64 / 255.0, c1.g as f64 / 255.0, c1.b as f64 / 255.0, c1.a);
                cairo_pattern_add_color_stop_rgba(pat, 1.0, c2.r as f64 / 255.0, c2.g as f64 / 255.0, c2.b as f64 / 255.0, c2.a);
                self.round_rect_path(x, y, w, h, r);
                cairo_set_source(self.cr, pat);
                cairo_fill(self.cr);
                cairo_pattern_destroy(pat);
            }
        }

        fn stroke_round_rect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, color: Color, width: f64) {
            self.set_color(color);
            self.round_rect_path(x, y, w, h, r);
            unsafe {
                cairo_set_line_width(self.cr, width);
                cairo_stroke(self.cr);
            }
        }

        fn fill_circle(&mut self, cx: f64, cy: f64, r: f64, color: Color) {
            self.set_color(color);
            unsafe {
                cairo_new_sub_path(self.cr);
                cairo_arc(self.cr, cx, cy, r, 0.0, 2.0 * PI);
                cairo_fill(self.cr);
            }
        }

        fn draw_line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, color: Color, width: f64) {
            self.set_color(color);
            unsafe {
                cairo_set_line_width(self.cr, width);
                cairo_set_line_cap(self.cr, 1); // ROUND
                cairo_move_to(self.cr, x1, y1);
                cairo_line_to(self.cr, x2, y2);
                cairo_stroke(self.cr);
            }
        }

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
        ) {
            let clean = if rtl { format!("\u{200F}{}", text) } else { text.to_string() };
            let Ok(c_text) = CString::new(clean) else { return };
            let Ok(c_fam) = CString::new("Noto Sans Arabic, Noto Kufi Arabic, DejaVu Sans, sans-serif") else { return };
            unsafe {
                let layout = pango_cairo_create_layout(self.cr);
                let desc = pango_font_description_new();
                pango_font_description_set_family(desc, c_fam.as_ptr());
                pango_font_description_set_absolute_size(desc, size * PANGO_SCALE as f64);
                pango_font_description_set_weight(desc, if bold { PANGO_WEIGHT_BOLD } else { PANGO_WEIGHT_NORMAL });
                pango_layout_set_font_description(layout, desc);
                pango_layout_set_width(layout, (w.max(1.0) * PANGO_SCALE as f64) as c_int);
                pango_layout_set_auto_dir(layout, if rtl { 0 } else { 1 });
                pango_layout_set_alignment(
                    layout,
                    match align {
                        TextAlign::Left => PANGO_ALIGN_LEFT,
                        TextAlign::Center => PANGO_ALIGN_CENTER,
                        TextAlign::Right => PANGO_ALIGN_RIGHT,
                    },
                );
                pango_layout_set_text(layout, c_text.as_ptr(), -1);
                let (mut tw, mut th) = (0, 0);
                pango_layout_get_pixel_size(layout, &mut tw, &mut th);
                let ty = y + (h - th as f64) / 2.0;
                cairo_save(self.cr);
                self.set_color(color);
                cairo_move_to(self.cr, x, ty);
                pango_cairo_show_layout(self.cr, layout);
                cairo_restore(self.cr);
                pango_font_description_free(desc);
                g_object_unref(layout);
            }
        }

        fn draw_text_wrapped(
            &mut self,
            text: &str,
            x: f64,
            y: f64,
            w: f64,
            _h: f64,
            size: f64,
            bold: bool,
            color: Color,
            rtl: bool,
            line_spacing: f64,
        ) {
            let clean = if rtl {
                text.lines()
                    .map(|l| format!("\u{200F}{}", l))
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                text.to_string()
            };
            let Ok(c_text) = CString::new(clean) else { return };
            let Ok(c_fam) = CString::new("Noto Sans Arabic, Noto Kufi Arabic, DejaVu Sans, sans-serif") else { return };
            unsafe {
                let layout = pango_cairo_create_layout(self.cr);
                let desc = pango_font_description_new();
                pango_font_description_set_family(desc, c_fam.as_ptr());
                pango_font_description_set_absolute_size(desc, size * PANGO_SCALE as f64);
                pango_font_description_set_weight(desc, if bold { PANGO_WEIGHT_BOLD } else { PANGO_WEIGHT_NORMAL });
                pango_layout_set_font_description(layout, desc);
                pango_layout_set_width(layout, (w.max(1.0) * PANGO_SCALE as f64) as c_int);
                pango_layout_set_wrap(layout, PANGO_WRAP_WORD_CHAR);
                pango_layout_set_auto_dir(layout, 0);
                pango_layout_set_alignment(layout, if rtl { PANGO_ALIGN_RIGHT } else { PANGO_ALIGN_LEFT });
                let extra_px = ((line_spacing - 1.0).max(0.0) * size * 0.55) as c_int;
                pango_layout_set_spacing(layout, extra_px * PANGO_SCALE);
                pango_layout_set_text(layout, c_text.as_ptr(), -1);
                cairo_save(self.cr);
                self.set_color(color);
                cairo_move_to(self.cr, x, y);
                pango_cairo_show_layout(self.cr, layout);
                cairo_restore(self.cr);
                pango_font_description_free(desc);
                g_object_unref(layout);
            }
        }
    }

    pub fn render_to_png(state: &mut UiState, out_path: &Path) -> Result<(), String> {
        let w = WIN_W as c_int;
        let h = WIN_H as c_int;
        let c_out = CString::new(out_path.to_string_lossy().as_bytes())
            .map_err(|_| "مسار صورة غير صالح".to_string())?;
        unsafe {
            let surf = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, w, h);
            if surf.is_null() {
                return Err("فشل إنشاء سطح Cairo".into());
            }
            let cr = cairo_create(surf);
            let mut canvas = CairoCanvas { cr };
            state.render(&mut canvas, WIN_W, WIN_H);
            let rc = cairo_surface_write_to_png(surf, c_out.as_ptr());
            cairo_destroy(cr);
            cairo_surface_destroy(surf);
            if rc != 0 {
                Err(format!("فشل حفظ PNG (رمز {})", rc))
            } else {
                Ok(())
            }
        }
    }

    pub fn render_overlay_to_png(state: &UiState, out_path: &Path) -> Result<(), String> {
        let w = 236.0;
        let h = 34.0;
        let c_out = CString::new(out_path.to_string_lossy().as_bytes())
            .map_err(|_| "مسار صورة غير صالح".to_string())?;
        unsafe {
            let surf = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, w as c_int, h as c_int);
            if surf.is_null() {
                return Err("فشل إنشاء سطح Cairo".into());
            }
            let cr = cairo_create(surf);
            let mut canvas = CairoCanvas { cr };
            state.render_overlay(&mut canvas, w, h);
            let rc = cairo_surface_write_to_png(surf, c_out.as_ptr());
            cairo_destroy(cr);
            cairo_surface_destroy(surf);
            if rc != 0 {
                Err(format!("فشل حفظ PNG (رمز {})", rc))
            } else {
                Ok(())
            }
        }
    }
    pub fn render_grid_to_png(state: &UiState, out_path: &Path) -> Result<(), String> {
        let w = 960.0;
        let h = 540.0;
        let c_out = CString::new(out_path.to_string_lossy().as_bytes())
            .map_err(|_| "مسار صورة غير صالح".to_string())?;
        unsafe {
            let surf = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, w as c_int, h as c_int);
            if surf.is_null() {
                return Err("فشل إنشاء سطح Cairo".into());
            }
            let cr = cairo_create(surf);
            let mut canvas = CairoCanvas { cr };
            state.render_mouse_grid(&mut canvas, w, h);
            let rc = cairo_surface_write_to_png(surf, c_out.as_ptr());
            cairo_destroy(cr);
            cairo_surface_destroy(surf);
            if rc != 0 {
                Err(format!("فشل حفظ PNG (رمز {})", rc))
            } else {
                Ok(())
            }
        }
    }
    pub fn render_hints_to_png(state: &UiState, out_path: &Path) -> Result<(), String> {
        let w = 960.0;
        let h = 540.0;
        let c_out = CString::new(out_path.to_string_lossy().as_bytes())
            .map_err(|_| "مسار صورة غير صالح".to_string())?;
        unsafe {
            let surf = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, w as c_int, h as c_int);
            if surf.is_null() {
                return Err("فشل إنشاء سطح Cairo".into());
            }
            let cr = cairo_create(surf);
            let mut canvas = CairoCanvas { cr };
            // خلفية محاكاة لنافذة متصفح داكنة لإظهار شارات الأرقام بوضوح في اللقطة
            use crate::ui::Canvas;
            canvas.fill_rect(0.0, 0.0, w, h, Color::rgb(22, 27, 36));
            canvas.fill_rect(0.0, 0.0, w, 62.0, Color::rgb(30, 36, 48));
            for it in &state.hints.items {
                canvas.fill_round_rect(
                    it.x as f64,
                    it.y as f64,
                    it.w as f64,
                    it.h as f64,
                    6.0,
                    Color::rgb(39, 48, 66),
                );
                canvas.draw_text(
                    &it.name,
                    it.x as f64 + 8.0,
                    it.y as f64,
                    (it.w as f64 - 16.0).max(20.0),
                    it.h as f64,
                    12.0,
                    false,
                    Color::rgb(226, 232, 240),
                    TextAlign::Center,
                    it.name.chars().any(|ch| ('\u{0600}'..='\u{06FF}').contains(&ch)),
                );
            }
            state.render_ui_hints(&mut canvas, w, h);
            let rc = cairo_surface_write_to_png(surf, c_out.as_ptr());
            cairo_destroy(cr);
            cairo_surface_destroy(surf);
            if rc != 0 {
                Err(format!("فشل حفظ PNG (رمز {})", rc))
            } else {
                Ok(())
            }
        }
    }
}

#[cfg(unix)]
pub use imp::{render_grid_to_png, render_hints_to_png, render_overlay_to_png, render_to_png};
