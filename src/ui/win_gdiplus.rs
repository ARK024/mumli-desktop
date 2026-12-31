//! خلفية رسم ويندوز الأصلية عبر **GDI+ Flat API (`gdiplus.dll`)** — صفر crates خارجية!
//! - رسم مضاد للتعرّج (Anti-Aliased) + حواف دائرية + تدرّجات لونية ناعمة
//! - تشكيل عربي RTL أصلي عبر Uniscribe (`StringFormatFlagsDirectionRightToLeft`)
//! - نافذة Win32 خفيفة تفتح في `< 0.05s` وتستهلك `~10–15 MB RAM` فقط!

#[cfg(windows)]
pub mod imp {
    use std::ffi::c_void;
    use std::mem::zeroed;
    use std::sync::mpsc::Sender;
    use std::sync::{Mutex, OnceLock};

    use crate::ui::{Canvas, Color, TextAlign, UiAction, UiState, WIN_H, WIN_W};
    use crate::win32::imp::{DispatchMessageW, GetCursorPos, GetMessageW, Msg, Point, TranslateMessage};

    const SMOOTHING_ANTI_ALIAS: i32 = 4;
    const TEXT_CLEAR_TYPE: i32 = 5;
    const STRING_FORMAT_RTL: i32 = 0x0001;
    const STRING_ALIGN_NEAR: i32 = 0;
    const STRING_ALIGN_CENTER: i32 = 1;
    const STRING_ALIGN_FAR: i32 = 2;
    const WM_DESTROY: u32 = 0x0002;
    const WM_PAINT: u32 = 0x000F;
    const WM_CLOSE: u32 = 0x0010;
    const WM_SETICON: u32 = 0x0080;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_MOUSEWHEEL: u32 = 0x020A;
    const WM_DROPFILES: u32 = 0x0233;
    const WM_USER_REFRESH: u32 = 0x0400 + 88;
    const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    const LWA_ALPHA: u32 = 0x0000_0002;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SW_SHOW: i32 = 5;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const SW_HIDE: i32 = 0;
    const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;
    const OVERLAY_W: i32 = 236;
    const OVERLAY_H: i32 = 34;

    #[repr(C)]
    struct GdiplusStartupInput {
        version: u32,
        debug_event_callback: *mut c_void,
        suppress_background_thread: i32,
        suppress_external_codecs: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct RectF {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    }

    #[repr(C)]
    struct PointF {
        x: f32,
        y: f32,
    }

    #[repr(C)]
    struct PaintStruct {
        hdc: *mut c_void,
        f_erase: i32,
        rc_paint: [i32; 4],
        f_restore: i32,
        f_inc_update: i32,
        rgb_reserved: [u8; 32],
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: *mut c_void,
        h_icon: *mut c_void,
        h_cursor: *mut c_void,
        hbr_background: *mut c_void,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[link(name = "gdiplus")]
    unsafe extern "system" {
        fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: *mut c_void) -> i32;
        fn GdipCreateFromHDC(hdc: *mut c_void, graphics: *mut *mut c_void) -> i32;
        fn GdipDeleteGraphics(graphics: *mut c_void) -> i32;
        fn GdipSetSmoothingMode(graphics: *mut c_void, mode: i32) -> i32;
        fn GdipSetTextRenderingHint(graphics: *mut c_void, hint: i32) -> i32;
        fn GdipCreateSolidFill(argb: u32, brush: *mut *mut c_void) -> i32;
        fn GdipCreateLineBrush(
            p1: *const PointF,
            p2: *const PointF,
            c1: u32,
            c2: u32,
            wrap: i32,
            brush: *mut *mut c_void,
        ) -> i32;
        fn GdipDeleteBrush(brush: *mut c_void) -> i32;
        fn GdipCreatePen1(argb: u32, width: f32, unit: i32, pen: *mut *mut c_void) -> i32;
        fn GdipSetPenLineCap197819(pen: *mut c_void, start: i32, end: i32, dash: i32) -> i32;
        fn GdipDeletePen(pen: *mut c_void) -> i32;
        fn GdipFillRectangle(g: *mut c_void, brush: *mut c_void, x: f32, y: f32, w: f32, h: f32) -> i32;
        fn GdipFillEllipse(g: *mut c_void, brush: *mut c_void, x: f32, y: f32, w: f32, h: f32) -> i32;
        fn GdipDrawLine(g: *mut c_void, pen: *mut c_void, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
        fn GdipCreatePath(fill_mode: i32, path: *mut *mut c_void) -> i32;
        fn GdipDeletePath(path: *mut c_void) -> i32;
        fn GdipAddPathArc(path: *mut c_void, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
        fn GdipClosePathFigure(path: *mut c_void) -> i32;
        fn GdipFillPath(g: *mut c_void, brush: *mut c_void, path: *mut c_void) -> i32;
        fn GdipDrawPath(g: *mut c_void, pen: *mut c_void, path: *mut c_void) -> i32;
        fn GdipCreateFontFamilyFromName(name: *const u16, coll: *mut c_void, fam: *mut *mut c_void) -> i32;
        fn GdipDeleteFontFamily(fam: *mut c_void) -> i32;
        fn GdipCreateFont(fam: *mut c_void, em_size: f32, style: i32, unit: i32, font: *mut *mut c_void) -> i32;
        fn GdipDeleteFont(font: *mut c_void) -> i32;
        fn GdipCreateStringFormat(flags: i32, lang: u16, fmt: *mut *mut c_void) -> i32;
        fn GdipDeleteStringFormat(fmt: *mut c_void) -> i32;
        fn GdipSetStringFormatAlign(fmt: *mut c_void, align: i32) -> i32;
        fn GdipSetStringFormatLineAlign(fmt: *mut c_void, align: i32) -> i32;
        fn GdipDrawString(
            g: *mut c_void,
            s: *const u16,
            len: i32,
            font: *mut c_void,
            rc: *const RectF,
            fmt: *mut c_void,
            brush: *mut c_void,
        ) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassW(wc: *const WndClassW) -> u16;
        fn CreateWindowExW(
            ex: u32,
            cls: *const u16,
            title: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: *mut c_void,
            menu: *mut c_void,
            inst: *mut c_void,
            param: *mut c_void,
        ) -> *mut c_void;
        fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize;
        fn BeginPaint(hwnd: *mut c_void, ps: *mut PaintStruct) -> *mut c_void;
        fn EndPaint(hwnd: *mut c_void, ps: *const PaintStruct) -> i32;
        fn GetClientRect(hwnd: *mut c_void, rc: *mut Rect) -> i32;
        fn InvalidateRect(hwnd: *mut c_void, rc: *const Rect, erase: i32) -> i32;
        fn PostMessageW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> i32;
        fn PostQuitMessage(code: i32);
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
        fn LoadCursorW(inst: *mut c_void, name: *const u16) -> *mut c_void;
        fn LoadIconW(inst: *mut c_void, name: *const u16) -> *mut c_void;
        fn SendMessageW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize;
        fn AdjustWindowRect(rc: *mut Rect, style: u32, menu: i32) -> i32;
        fn SetProcessDPIAware() -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
        fn SetLayeredWindowAttributes(hwnd: *mut c_void, key: u32, alpha: u8, flags: u32) -> i32;
        fn SetWindowPos(
            hwnd: *mut c_void,
            after: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        fn GetWindowRect(hwnd: *mut c_void, lp_rect: *mut Rect) -> i32;
        fn SetCapture(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseCapture() -> i32;
        fn SetWindowRgn(hwnd: *mut c_void, hrgn: *mut c_void, redraw: i32) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn DragAcceptFiles(hwnd: *mut c_void, accept: i32);
        fn DragQueryFileW(hdrop: *mut c_void, idx: u32, buf: *mut u16, cch: u32) -> u32;
        fn DragFinish(hdrop: *mut c_void);
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        fn CreateCompatibleBitmap(hdc: *mut c_void, w: i32, h: i32) -> *mut c_void;
        fn SelectObject(hdc: *mut c_void, obj: *mut c_void) -> *mut c_void;
        fn BitBlt(dst: *mut c_void, x: i32, y: i32, w: i32, h: i32, src: *mut c_void, sx: i32, sy: i32, rop: u32) -> i32;
        fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> *mut c_void;
        fn DeleteObject(obj: *mut c_void) -> i32;
        fn DeleteDC(hdc: *mut c_void) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetLastError() -> u32;
    }

    fn argb(c: Color) -> u32 {
        let a = (c.a.clamp(0.0, 1.0) * 255.0).round() as u32;
        (a << 24) | ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32)
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    struct GdipCanvas {
        g: *mut c_void,
    }

    impl GdipCanvas {
        unsafe fn round_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut c_void {
            let mut path: *mut c_void = std::ptr::null_mut();
            unsafe { GdipCreatePath(0, &mut path) };
            let r = r.min(w / 2.0).min(h / 2.0).max(0.5);
            let d = r * 2.0;
            unsafe {
                GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
                GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
                GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
                GdipClosePathFigure(path);
            }
            path
        }

        unsafe fn draw_string_impl(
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
            line_align: i32,
        ) {
            let wide: Vec<u16> = text.encode_utf16().collect();
            let fam_name = to_wide("Segoe UI");
            unsafe {
                let mut fam: *mut c_void = std::ptr::null_mut();
                if GdipCreateFontFamilyFromName(fam_name.as_ptr(), std::ptr::null_mut(), &mut fam) != 0 {
                    return;
                }
                let mut font: *mut c_void = std::ptr::null_mut();
                // UnitPixel = 2
                if GdipCreateFont(fam, size as f32, if bold { 1 } else { 0 }, 2, &mut font) != 0 {
                    GdipDeleteFontFamily(fam);
                    return;
                }
                let mut fmt: *mut c_void = std::ptr::null_mut();
                let flags = if rtl { STRING_FORMAT_RTL } else { 0 };
                GdipCreateStringFormat(flags, 0, &mut fmt);
                let gdi_align = match (align, rtl) {
                    (TextAlign::Center, _) => STRING_ALIGN_CENTER,
                    (TextAlign::Right, true) => STRING_ALIGN_NEAR,
                    (TextAlign::Left, true) => STRING_ALIGN_FAR,
                    (TextAlign::Right, false) => STRING_ALIGN_FAR,
                    (TextAlign::Left, false) => STRING_ALIGN_NEAR,
                };
                GdipSetStringFormatAlign(fmt, gdi_align);
                GdipSetStringFormatLineAlign(fmt, line_align);
                let mut br: *mut c_void = std::ptr::null_mut();
                GdipCreateSolidFill(argb(color), &mut br);
                let rc = RectF {
                    x: x as f32,
                    y: y as f32,
                    w: w as f32,
                    h: h as f32,
                };
                GdipDrawString(self.g, wide.as_ptr(), wide.len() as i32, font, &rc, fmt, br);
                GdipDeleteBrush(br);
                GdipDeleteStringFormat(fmt);
                GdipDeleteFont(font);
                GdipDeleteFontFamily(fam);
            }
        }
    }

    impl Canvas for GdipCanvas {
        fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: Color) {
            unsafe {
                let mut br: *mut c_void = std::ptr::null_mut();
                GdipCreateSolidFill(argb(color), &mut br);
                GdipFillRectangle(self.g, br, x as f32, y as f32, w as f32, h as f32);
                GdipDeleteBrush(br);
            }
        }

        fn fill_round_rect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, color: Color) {
            unsafe {
                let p = Self::round_path(x as f32, y as f32, w as f32, h as f32, r as f32);
                let mut br: *mut c_void = std::ptr::null_mut();
                GdipCreateSolidFill(argb(color), &mut br);
                GdipFillPath(self.g, br, p);
                GdipDeleteBrush(br);
                GdipDeletePath(p);
            }
        }

        fn fill_gradient_round_rect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, c1: Color, c2: Color) {
            unsafe {
                let p = Self::round_path(x as f32, y as f32, w as f32, h as f32, r as f32);
                let mut br: *mut c_void = std::ptr::null_mut();
                let p1 = PointF { x: x as f32, y: y as f32 };
                let p2 = PointF { x: (x + w) as f32, y: (y + h) as f32 };
                GdipCreateLineBrush(&p1, &p2, argb(c1), argb(c2), 0, &mut br);
                GdipFillPath(self.g, br, p);
                GdipDeleteBrush(br);
                GdipDeletePath(p);
            }
        }

        fn stroke_round_rect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, color: Color, width: f64) {
            unsafe {
                let p = Self::round_path(x as f32, y as f32, w as f32, h as f32, r as f32);
                let mut pen: *mut c_void = std::ptr::null_mut();
                GdipCreatePen1(argb(color), width as f32, 2, &mut pen);
                GdipDrawPath(self.g, pen, p);
                GdipDeletePen(pen);
                GdipDeletePath(p);
            }
        }

        fn fill_circle(&mut self, cx: f64, cy: f64, r: f64, color: Color) {
            unsafe {
                let mut br: *mut c_void = std::ptr::null_mut();
                GdipCreateSolidFill(argb(color), &mut br);
                GdipFillEllipse(self.g, br, (cx - r) as f32, (cy - r) as f32, (r * 2.0) as f32, (r * 2.0) as f32);
                GdipDeleteBrush(br);
            }
        }

        fn draw_line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, color: Color, width: f64) {
            unsafe {
                let mut pen: *mut c_void = std::ptr::null_mut();
                GdipCreatePen1(argb(color), width as f32, 2, &mut pen);
                GdipSetPenLineCap197819(pen, 2, 2, 0); // LineCapRound
                GdipDrawLine(self.g, pen, x1 as f32, y1 as f32, x2 as f32, y2 as f32);
                GdipDeletePen(pen);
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
            unsafe {
                self.draw_string_impl(text, x, y, w, h, size, bold, color, align, rtl, STRING_ALIGN_CENTER);
            }
        }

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
            _line_spacing: f64,
        ) {
            let align = if rtl { TextAlign::Right } else { TextAlign::Left };
            unsafe {
                self.draw_string_impl(text, x, y, w, h, size, bold, color, align, rtl, STRING_ALIGN_NEAR);
            }
        }
    }

    static UI_STATE: OnceLock<Mutex<UiState>> = OnceLock::new();
    static UI_TX: OnceLock<Mutex<Option<Sender<UiAction>>>> = OnceLock::new();
    static DROP_TX: OnceLock<Mutex<Option<Sender<std::path::PathBuf>>>> = OnceLock::new();
    static UI_HWND: OnceLock<Mutex<usize>> = OnceLock::new();
    static OVERLAY_HWND: OnceLock<Mutex<usize>> = OnceLock::new();
    static GRID_HWND: OnceLock<Mutex<usize>> = OnceLock::new();

    pub fn update_state(f: impl FnOnce(&mut UiState)) {
        if let Some(m) = UI_STATE.get()
            && let Ok(mut g) = m.lock()
        {
            f(&mut g);
        }
        if let Some(hm) = UI_HWND.get()
            && let Ok(h) = hm.lock()
            && *h != 0
        {
            unsafe { PostMessageW(*h as *mut c_void, WM_USER_REFRESH, 0, 0) };
        }
        if let Some(om) = OVERLAY_HWND.get()
            && let Ok(h) = om.lock()
            && *h != 0
        {
            unsafe { PostMessageW(*h as *mut c_void, WM_USER_REFRESH, 0, 0) };
        }
        if let Some(gm) = GRID_HWND.get()
            && let Ok(h) = gm.lock()
            && *h != 0
        {
            unsafe { PostMessageW(*h as *mut c_void, WM_USER_REFRESH, 0, 0) };
        }
    }

    pub fn set_grid_visible(show: bool) {
        if let Some(gm) = GRID_HWND.get()
            && let Ok(h) = gm.lock()
            && *h != 0
        {
            unsafe {
                if show {
                    ShowWindow(*h as *mut c_void, SW_SHOWNOACTIVATE);
                    InvalidateRect(*h as *mut c_void, std::ptr::null(), 0);
                } else {
                    ShowWindow(*h as *mut c_void, SW_HIDE);
                }
            }
        }
    }

    pub fn set_overlay_visible(show: bool) {
        if let Some(om) = OVERLAY_HWND.get()
            && let Ok(h) = om.lock()
            && *h != 0
        {
            unsafe {
                if show {
                    ShowWindow(*h as *mut c_void, SW_SHOWNOACTIVATE);
                    InvalidateRect(*h as *mut c_void, std::ptr::null(), 0);
                } else {
                    ShowWindow(*h as *mut c_void, SW_HIDE);
                }
            }
        }
    }

    pub fn show_window() {
        if let Some(hm) = UI_HWND.get()
            && let Ok(h) = hm.lock()
            && *h != 0
        {
            unsafe {
                ShowWindow(*h as *mut c_void, SW_SHOW);
                SetForegroundWindow(*h as *mut c_void);
            }
        }
    }

    pub fn hide_window() {
        if let Some(hm) = UI_HWND.get()
            && let Ok(h) = hm.lock()
            && *h != 0
        {
            unsafe {
                ShowWindow(*h as *mut c_void, SW_HIDE);
            }
        }
    }

    pub fn close_window() {
        if let Some(gm) = GRID_HWND.get()
            && let Ok(h) = gm.lock()
            && *h != 0
        {
            unsafe { PostMessageW(*h as *mut c_void, WM_DESTROY, 0, 0) };
        }
        if let Some(om) = OVERLAY_HWND.get()
            && let Ok(h) = om.lock()
            && *h != 0
        {
            unsafe { PostMessageW(*h as *mut c_void, WM_DESTROY, 0, 0) };
        }
        if let Some(hm) = UI_HWND.get()
            && let Ok(h) = hm.lock()
            && *h != 0
        {
            unsafe { PostMessageW(*h as *mut c_void, WM_DESTROY, 0, 0) };
        }
    }

    unsafe extern "system" fn wndproc(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize {
        match msg {
            WM_PAINT => {
                unsafe {
                    let mut ps: PaintStruct = zeroed();
                    let hdc = BeginPaint(hwnd, &mut ps);
                    let mut rc: Rect = zeroed();
                    GetClientRect(hwnd, &mut rc);
                    let w = (rc.right - rc.left).max(1);
                    let h = (rc.bottom - rc.top).max(1);
                    // Double buffering: يمنع أي وميض عند التحديث
                    let mem = CreateCompatibleDC(hdc);
                    let bmp = CreateCompatibleBitmap(hdc, w, h);
                    let old = SelectObject(mem, bmp);
                    let mut g: *mut c_void = std::ptr::null_mut();
                    GdipCreateFromHDC(mem, &mut g);
                    GdipSetSmoothingMode(g, SMOOTHING_ANTI_ALIAS);
                    GdipSetTextRenderingHint(g, TEXT_CLEAR_TYPE);
                    let mut canvas = GdipCanvas { g };
                    if let Some(m) = UI_STATE.get()
                        && let Ok(mut st) = m.lock()
                    {
                        st.render(&mut canvas, w as f64, h as f64);
                    }
                    GdipDeleteGraphics(g);
                    BitBlt(hdc, 0, 0, w, h, mem, 0, 0, 0x00CC_0020); // SRCCOPY
                    SelectObject(mem, old);
                    DeleteObject(bmp);
                    DeleteDC(mem);
                    EndPaint(hwnd, &ps);
                }
                0
            }
            WM_MOUSEMOVE => {
                let x = (lp & 0xFFFF) as i16 as f64;
                let y = ((lp >> 16) & 0xFFFF) as i16 as f64;
                if let Some(m) = UI_STATE.get()
                    && let Ok(mut st) = m.lock()
                {
                    st.hover = Some((x, y));
                }
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                0
            }
            WM_LBUTTONUP => {
                let x = (lp & 0xFFFF) as i16 as f64;
                let y = ((lp >> 16) & 0xFFFF) as i16 as f64;
                let action = UI_STATE
                    .get()
                    .and_then(|m| m.lock().ok())
                    .and_then(|st| st.hit_test(x, y));
                if let Some(act) = action {
                    if let Some(tm) = UI_TX.get()
                        && let Ok(g) = tm.lock()
                        && let Some(tx) = g.as_ref()
                    {
                        let _ = tx.send(act);
                    }
                }
                0
            }
            WM_MOUSEWHEEL => {
                let raw_delta = ((wp >> 16) & 0xFFFF) as i16;
                let steps = if raw_delta > 0 { -2 } else { 2 };
                let tab = UI_STATE
                    .get()
                    .and_then(|m| m.lock().ok())
                    .map(|st| st.tab);
                let act = match tab {
                    Some(crate::ui::Tab::File) => Some(UiAction::ScrollFile(steps)),
                    Some(crate::ui::Tab::Live) => Some(UiAction::ScrollLive(steps)),
                    Some(crate::ui::Tab::Guide) => Some(UiAction::ScrollGuide(steps)),
                    _ => None,
                };
                if let Some(a) = act
                    && let Some(tm) = UI_TX.get()
                    && let Ok(g) = tm.lock()
                    && let Some(tx) = g.as_ref()
                {
                    let _ = tx.send(a);
                }
                0
            }
            WM_DROPFILES => {
                let hdrop = wp as *mut c_void;
                let count = unsafe { DragQueryFileW(hdrop, u32::MAX, std::ptr::null_mut(), 0) };
                if count > 0
                    && let Some(dm) = DROP_TX.get()
                    && let Ok(g) = dm.lock()
                    && let Some(tx) = g.as_ref()
                {
                    let mut buf = [0u16; 1024];
                    for idx in 0..count {
                        let len =
                            unsafe { DragQueryFileW(hdrop, idx, buf.as_mut_ptr(), buf.len() as u32) };
                        if len > 0 {
                            let s = String::from_utf16_lossy(&buf[..len as usize]);
                            let _ = tx.send(std::path::PathBuf::from(s));
                        }
                    }
                }
                unsafe { DragFinish(hdrop) };
                0
            }
            WM_USER_REFRESH => {
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                0
            }
            WM_CLOSE => {
                // زر X يخفي النافذة فورًا وتبقى أيقونة الـ tray جاهزة بلا انتظار
                unsafe { ShowWindow(hwnd, SW_HIDE) };
                0
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        }
    }

    static OV_DRAG: Mutex<(bool, i32, i32, i32, i32)> = Mutex::new((false, 0, 0, 0, 0));

    unsafe extern "system" fn overlay_wndproc(
        hwnd: *mut c_void,
        msg: u32,
        wp: usize,
        lp: isize,
    ) -> isize {
        match msg {
            WM_LBUTTONDOWN => {
                unsafe {
                    let mut cur = Point { x: 0, y: 0 };
                    let mut rc: Rect = zeroed();
                    if GetCursorPos(&mut cur) != 0 && GetWindowRect(hwnd, &mut rc) != 0 {
                        if let Ok(mut d) = OV_DRAG.lock() {
                            *d = (true, cur.x, cur.y, rc.left, rc.top);
                        }
                        SetCapture(hwnd);
                    }
                }
                0
            }
            WM_MOUSEMOVE => {
                let drag_to = OV_DRAG.lock().ok().and_then(|d| {
                    if d.0 {
                        let mut cur = Point { x: 0, y: 0 };
                        if unsafe { GetCursorPos(&mut cur) } != 0 {
                            Some((d.3 + (cur.x - d.1), d.4 + (cur.y - d.2)))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                });
                if let Some((nx, ny)) = drag_to {
                    let scr_w = unsafe { GetSystemMetrics(0) }.max(320);
                    let scr_h = unsafe { GetSystemMetrics(1) }.max(240);
                    let cx = nx.clamp(0, (scr_w - OVERLAY_W).max(0));
                    let cy = ny.clamp(0, (scr_h - OVERLAY_H).max(0));
                    unsafe {
                        SetWindowPos(
                            hwnd,
                            std::ptr::null_mut(),
                            cx,
                            cy,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
                0
            }
            WM_LBUTTONUP => {
                let was_dragging = OV_DRAG
                    .lock()
                    .ok()
                    .map(|mut d| {
                        let w = d.0;
                        d.0 = false;
                        w
                    })
                    .unwrap_or(false);
                if was_dragging {
                    unsafe { ReleaseCapture() };
                    let mut rc: Rect = unsafe { zeroed() };
                    if unsafe { GetWindowRect(hwnd, &mut rc) } != 0
                        && let Some(tm) = UI_TX.get()
                        && let Ok(g) = tm.lock()
                        && let Some(tx) = g.as_ref()
                    {
                        let _ = tx.send(UiAction::OverlayMoved(rc.left, rc.top));
                    }
                }
                0
            }
            WM_PAINT => {
                unsafe {
                    let mut ps: PaintStruct = zeroed();
                    let hdc = BeginPaint(hwnd, &mut ps);
                    let w = OVERLAY_W;
                    let h = OVERLAY_H;
                    let mem = CreateCompatibleDC(hdc);
                    let bmp = CreateCompatibleBitmap(hdc, w, h);
                    let old = SelectObject(mem, bmp);
                    let mut g: *mut c_void = std::ptr::null_mut();
                    GdipCreateFromHDC(mem, &mut g);
                    GdipSetSmoothingMode(g, SMOOTHING_ANTI_ALIAS);
                    GdipSetTextRenderingHint(g, TEXT_CLEAR_TYPE);
                    let mut canvas = GdipCanvas { g };
                    if let Some(m) = UI_STATE.get()
                        && let Ok(st) = m.lock()
                    {
                        st.render_overlay(&mut canvas, w as f64, h as f64);
                    }
                    GdipDeleteGraphics(g);
                    BitBlt(hdc, 0, 0, w, h, mem, 0, 0, 0x00CC_0020);
                    SelectObject(mem, old);
                    DeleteObject(bmp);
                    DeleteDC(mem);
                    EndPaint(hwnd, &ps);
                }
                0
            }
            WM_USER_REFRESH => {
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        }
    }

    unsafe extern "system" fn grid_wndproc(
        hwnd: *mut c_void,
        msg: u32,
        wp: usize,
        lp: isize,
    ) -> isize {
        match msg {
            WM_PAINT => {
                unsafe {
                    let mut ps: PaintStruct = zeroed();
                    let hdc = BeginPaint(hwnd, &mut ps);
                    let mut rc: Rect = zeroed();
                    GetClientRect(hwnd, &mut rc);
                    let w = (rc.right - rc.left).max(1);
                    let h = (rc.bottom - rc.top).max(1);
                    let mem = CreateCompatibleDC(hdc);
                    let bmp = CreateCompatibleBitmap(hdc, w, h);
                    let old = SelectObject(mem, bmp);
                    let mut g: *mut c_void = std::ptr::null_mut();
                    GdipCreateFromHDC(mem, &mut g);
                    GdipSetSmoothingMode(g, SMOOTHING_ANTI_ALIAS);
                    GdipSetTextRenderingHint(g, TEXT_CLEAR_TYPE);
                    let mut canvas = GdipCanvas { g };
                    if let Some(m) = UI_STATE.get()
                        && let Ok(st) = m.lock()
                    {
                        if st.hints.active {
                            st.render_ui_hints(&mut canvas, w as f64, h as f64);
                        } else {
                            st.render_mouse_grid(&mut canvas, w as f64, h as f64);
                        }
                    }
                    GdipDeleteGraphics(g);
                    BitBlt(hdc, 0, 0, w, h, mem, 0, 0, 0x00CC_0020);
                    SelectObject(mem, old);
                    DeleteObject(bmp);
                    DeleteDC(mem);
                    EndPaint(hwnd, &ps);
                }
                0
            }
            WM_USER_REFRESH => {
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        }
    }

    pub fn run_window_loop(
        initial: UiState,
        tx: Sender<UiAction>,
        drop_tx: Sender<std::path::PathBuf>,
        start_minimized: bool,
    ) {
        let _ = UI_STATE.set(Mutex::new(initial));
        let _ = UI_TX.set(Mutex::new(Some(tx)));
        let _ = DROP_TX.set(Mutex::new(Some(drop_tx)));
        unsafe {
            SetProcessDPIAware();
            let mut token: usize = 0;
            let input = GdiplusStartupInput {
                version: 1,
                debug_event_callback: std::ptr::null_mut(),
                suppress_background_thread: 0,
                suppress_external_codecs: 0,
            };
            GdiplusStartup(&mut token, &input, std::ptr::null_mut());

            let cls = to_wide("MumliRsGuiClass");
            let title = to_wide("مُملي للكمبيوتر — تفريغ صوتي وإملاء دون إنترنت");
            let hinst = GetModuleHandleW(std::ptr::null());
            let hicon = LoadIconW(hinst, 1 as *const u16); // resource ID 1 من assets/mumli.rc
            let wc = WndClassW {
                style: 0,
                lpfn_wnd_proc: Some(wndproc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: hicon,
                h_cursor: LoadCursorW(std::ptr::null_mut(), 32512 as *const u16),
                hbr_background: std::ptr::null_mut(),
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: cls.as_ptr(),
            };
            if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return;
            }
            let mut rc = Rect {
                left: 0,
                top: 0,
                right: WIN_W as i32,
                bottom: WIN_H as i32,
            };
            AdjustWindowRect(&mut rc, WS_OVERLAPPEDWINDOW, 0);
            let hwnd = CreateWindowExW(
                0,
                cls.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                120,
                80,
                rc.right - rc.left,
                rc.bottom - rc.top,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                return;
            }
            if !hicon.is_null() {
                SendMessageW(hwnd, WM_SETICON, 0, hicon as isize); // ICON_SMALL
                SendMessageW(hwnd, WM_SETICON, 1, hicon as isize); // ICON_BIG
            }
            DragAcceptFiles(hwnd, 1);
            let _ = UI_HWND.set(Mutex::new(hwnd as usize));
            if !start_minimized {
                ShowWindow(hwnd, SW_SHOW);
            }

            // إنشاء كبسولة Overlay العائمة غير السارقة للتركيز (WS_EX_NOACTIVATE | WS_EX_TOPMOST)
            let ov_cls = to_wide("MumliRsOverlayClass");
            let ov_wc = WndClassW {
                style: 0,
                lpfn_wnd_proc: Some(overlay_wndproc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: std::ptr::null_mut(),
                h_cursor: LoadCursorW(std::ptr::null_mut(), 32512 as *const u16),
                hbr_background: std::ptr::null_mut(),
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: ov_cls.as_ptr(),
            };
            if RegisterClassW(&ov_wc) != 0 || GetLastError() == ERROR_CLASS_ALREADY_EXISTS {
                let scr_w = GetSystemMetrics(0).max(800);
                let scr_h = GetSystemMetrics(1).max(600);
                let (saved_x, saved_y) = UI_STATE
                    .get()
                    .and_then(|m| m.lock().ok())
                    .map(|st| (st.settings.overlay_x, st.settings.overlay_y))
                    .unwrap_or((-1, -1));
                let ov_x = if saved_x >= 0 && saved_x <= scr_w - OVERLAY_W {
                    saved_x
                } else {
                    (scr_w - OVERLAY_W) / 2
                };
                let ov_y = if saved_y >= 0 && saved_y <= scr_h - OVERLAY_H {
                    saved_y
                } else {
                    18
                };
                let ov_hwnd = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE,
                    ov_cls.as_ptr(),
                    to_wide("Mumli HUD").as_ptr(),
                    WS_POPUP,
                    ov_x,
                    ov_y,
                    OVERLAY_W,
                    OVERLAY_H,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    hinst,
                    std::ptr::null_mut(),
                );
                if !ov_hwnd.is_null() {
                    let rgn = CreateRoundRectRgn(0, 0, OVERLAY_W + 1, OVERLAY_H + 1, 17, 17);
                    if !rgn.is_null() {
                        SetWindowRgn(ov_hwnd, rgn, 1);
                    }
                    SetLayeredWindowAttributes(ov_hwnd, 0, 238, LWA_ALPHA);
                    let _ = OVERLAY_HWND.set(Mutex::new(ov_hwnd as usize));
                }
            }

            // إنشاء نافذة شبكة الماوس الشفّافة القابلة للنقر خلالها (WS_EX_TRANSPARENT | WS_EX_NOACTIVATE)
            let gr_cls = to_wide("MumliRsGridClass");
            let gr_wc = WndClassW {
                style: 0,
                lpfn_wnd_proc: Some(grid_wndproc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: std::ptr::null_mut(),
                h_cursor: LoadCursorW(std::ptr::null_mut(), 32512 as *const u16),
                hbr_background: std::ptr::null_mut(),
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: gr_cls.as_ptr(),
            };
            if RegisterClassW(&gr_wc) != 0 || GetLastError() == ERROR_CLASS_ALREADY_EXISTS {
                let scr_w = GetSystemMetrics(0).max(640);
                let scr_h = GetSystemMetrics(1).max(480);
                let gr_hwnd = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                    gr_cls.as_ptr(),
                    to_wide("Mumli Mouse Grid").as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    scr_w,
                    scr_h,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    hinst,
                    std::ptr::null_mut(),
                );
                if !gr_hwnd.is_null() {
                    SetLayeredWindowAttributes(gr_hwnd, 0, 185, LWA_ALPHA);
                    let _ = GRID_HWND.set(Mutex::new(gr_hwnd as usize));
                }
            }
            let mut msg: Msg = zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

#[cfg(windows)]
pub use imp::*;
