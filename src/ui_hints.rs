//! الضغط على *أي* زر أو رابط أو حقل في الشاشة (متصفح أو برنامج) بالصوت!
//!
//! على ويندوز يعتمد على **Microsoft UI Automation (`IUIAutomation`)** — نفس المحرّك
//! الذي يعتمد عليه Windows Voice Access و Talon — لاكتشاف الأزرار والروابط والتبويبات
//! وحقول الإدخال في النافذة النشطة (Chrome / Edge / Firefox / Explorer / Word / VS Code…)
//! مع بديل تلقائي (`EnumChildWindows`) للتطبيقات القديمة.
//!
//! طرق الاستخدام بالصوت:
//! 1. **بالأرقام:** قل «ارقام» / «أظهر الأزرار» / «show numbers» → ثم قل الرقم (`5` أو `اضغط 5` أو `يمين 5` أو `دبل 5` أو `روح 5`).
//! 2. **بالاسم مباشرة:** قل «اضغط على حفظ» / «اضغط زر إرسال» / «click button search».

use crate::commands::normalize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiHint {
    pub num: usize,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub kind: &'static str,
}

impl UiHint {
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

#[derive(Debug, Clone, Default)]
pub struct UiHintsState {
    pub active: bool,
    pub target_hwnd: usize,
    pub items: Vec<UiHint>,
}

impl UiHintsState {
    pub fn open(&mut self, target_hwnd: usize, mut items: Vec<UiHint>) {
        // إعادة ترقيم مرتّب من أعلى لأسفل
        items.truncate(80);
        for (i, it) in items.iter_mut().enumerate() {
            it.num = i + 1;
        }
        self.active = !items.is_empty();
        self.target_hwnd = target_hwnd;
        self.items = items;
    }

    pub fn close(&mut self) {
        self.active = false;
        self.target_hwnd = 0;
        self.items.clear();
    }

    pub fn find_by_num(&self, num: usize) -> Option<&UiHint> {
        self.items.iter().find(|it| it.num == num)
    }

    #[allow(dead_code)]
    pub fn find_by_name(&self, query: &str) -> Option<&UiHint> {
        find_hint_by_name(&self.items, query)
    }
}

/// مطابقة عنصر باسمه (مطابقة تامة أولًا، ثم يبدأ بـ، ثم يحتوي على الاسم، ويفضّل الأقصر).
pub fn find_hint_by_name<'a>(items: &'a [UiHint], query: &str) -> Option<&'a UiHint> {
    let q = normalize(query);
    if q.is_empty() {
        return None;
    }
    let mut exact = None;
    let mut prefix: Option<(&UiHint, usize)> = None;
    let mut contains: Option<(&UiHint, usize)> = None;

    for it in items {
        let n = normalize(&it.name);
        if n.is_empty() {
            continue;
        }
        let nlen = n.chars().count();
        if n == q {
            exact = Some(it);
            break;
        } else if n.starts_with(&q) && prefix.is_none_or(|(_, bl)| nlen < bl) {
            prefix = Some((it, nlen));
        } else if n.contains(&q) && contains.is_none_or(|(_, bl)| nlen < bl) {
            contains = Some((it, nlen));
        }
    }
    exact
        .or_else(|| prefix.map(|(it, _)| it))
        .or_else(|| contains.map(|(it, _)| it))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HintClickMode {
    Left,
    Right,
    Double,
    Move,
}

/// تحويل رقم عربي مكتوب أو أرقام غربية/هندية (1..99) إلى `usize`.
pub fn parse_hint_number(raw: &str) -> Option<usize> {
    let s = normalize(raw);
    if s.is_empty() {
        return None;
    }
    // أرقام غربية أو عربية-هندية
    let mut digits = String::new();
    for ch in s.chars() {
        if let Some(d) = ch.to_digit(10) {
            digits.push(char::from_digit(d, 10)?);
        } else if ('\u{0660}'..='\u{0669}').contains(&ch) {
            digits.push(char::from_digit((ch as u32) - 0x0660, 10)?);
        } else if !ch.is_whitespace() {
            digits.clear();
            break;
        }
    }
    if !digits.is_empty()
        && let Ok(v) = digits.parse::<usize>()
        && (1..=99).contains(&v)
    {
        return Some(v);
    }

    // كلمات الأرقام العربية والإنجليزية الشائعة (1..20)
    match s.as_str() {
        "واحد" | "one" | "won" => Some(1),
        "اتنين" | "اثنين" | "اثنان" | "two" | "too" => Some(2),
        "تلاته" | "ثلاثه" | "three" => Some(3),
        "اربعه" | "four" => Some(4),
        "خمسه" | "five" => Some(5),
        "سته" | "six" => Some(6),
        "سبعه" | "seven" => Some(7),
        "تمانيه" | "ثمانيه" | "eight" => Some(8),
        "تسعه" | "nine" => Some(9),
        "عشره" | "ten" => Some(10),
        "حداشر" | "احد عشر" | "eleven" => Some(11),
        "اتناشر" | "اثنا عشر" | "اثني عشر" | "twelve" => Some(12),
        "تلاتاشر" | "ثلاثه عشر" | "thirteen" => Some(13),
        "اربعتاشر" | "اربعه عشر" | "fourteen" => Some(14),
        "خمستاشر" | "خمسه عشر" | "fifteen" => Some(15),
        "ستاشر" | "سته عشر" | "sixteen" => Some(16),
        "سبعتاشر" | "سبعه عشر" | "seventeen" => Some(17),
        "تمنتاشر" | "ثمانيه عشر" | "eighteen" => Some(18),
        "تسعتاشر" | "تسعه عشر" | "nineteen" => Some(19),
        "عشرين" | "عشرون" | "twenty" => Some(20),
        _ => None,
    }
}

/// استخراج أمر ضغط برقم عندما تكون شارات الأرقام مفتوحة.
pub fn parse_hint_command(text: &str) -> Option<(HintClickMode, usize)> {
    let n = normalize(text);
    if n.is_empty() {
        return None;
    }
    if let Some(num) = parse_hint_number(&n) {
        return Some((HintClickMode::Left, num));
    }
    let prefixes: &[(&str, HintClickMode)] = &[
        ("يمين رقم ", HintClickMode::Right),
        ("كليك يمين ", HintClickMode::Right),
        ("يمين ", HintClickMode::Right),
        ("right click ", HintClickMode::Right),
        ("right ", HintClickMode::Right),
        ("دبل رقم ", HintClickMode::Double),
        ("دبل كليك ", HintClickMode::Double),
        ("دبل ", HintClickMode::Double),
        ("double click ", HintClickMode::Double),
        ("double ", HintClickMode::Double),
        ("روح رقم ", HintClickMode::Move),
        ("روح ل ", HintClickMode::Move),
        ("روح ", HintClickMode::Move),
        ("hover ", HintClickMode::Move),
        ("move ", HintClickMode::Move),
        ("اضغط رقم ", HintClickMode::Left),
        ("اضغط زر ", HintClickMode::Left),
        ("اضغط علي رقم ", HintClickMode::Left),
        ("دوس رقم ", HintClickMode::Left),
        ("انقر رقم ", HintClickMode::Left),
        ("رقم ", HintClickMode::Left),
        ("اضغط ", HintClickMode::Left),
        ("دوس ", HintClickMode::Left),
        ("انقر ", HintClickMode::Left),
        ("click number ", HintClickMode::Left),
        ("click ", HintClickMode::Left),
        ("press ", HintClickMode::Left),
    ];
    for &(p, mode) in prefixes {
        if let Some(rest) = n.strip_prefix(p)
            && let Some(num) = parse_hint_number(rest)
        {
            return Some((mode, num));
        }
    }
    None
}

/// استخراج أمر ضغط مباشر بالاسم (مثلاً: «اضغط على حفظ» أو «click button send»).
pub fn parse_click_by_name(raw: &str) -> Option<(HintClickMode, String)> {
    let n = normalize(raw);
    let prefixes: &[(&str, HintClickMode)] = &[
        ("كليك يمين علي ", HintClickMode::Right),
        ("دبل كليك علي ", HintClickMode::Double),
        ("اضغط علي زر ", HintClickMode::Left),
        ("اضغط علي رابط ", HintClickMode::Left),
        ("اضغط علي ", HintClickMode::Left),
        ("اضغط زر ", HintClickMode::Left),
        ("دوس علي زر ", HintClickMode::Left),
        ("دوس علي ", HintClickMode::Left),
        ("انقر علي ", HintClickMode::Left),
        ("click button ", HintClickMode::Left),
        ("click link ", HintClickMode::Left),
        ("click on ", HintClickMode::Left),
    ];
    for &(p, mode) in prefixes {
        if let Some(rest) = n.strip_prefix(p) {
            let target = rest.trim();
            if !target.is_empty() && parse_hint_number(target).is_none() {
                return Some((mode, target.to_string()));
            }
        }
    }
    None
}

/// جمع كل العناصر القابلة للضغط داخل النافذة النشطة (`hwnd`) — يعمل عبر Microsoft UI Automation
/// مع احتياطي `EnumChildWindows` على ويندوز.
#[cfg(windows)]
pub fn collect_hints(target_hwnd: usize) -> Vec<UiHint> {
    if target_hwnd == 0 {
        return Vec::new();
    }
    let scr_w = crate::win32::screen_size().0;
    let scr_h = crate::win32::screen_size().1;

    // محاولة أولى عبر UI Automation في خيط مستقل (مضمون مع COINIT_MULTITHREADED ولا يفسد COM للواجهة)
    let uia_res = std::thread::spawn(move || uia_imp::collect_uia(target_hwnd, scr_w, scr_h))
        .join()
        .unwrap_or_default();
    if !uia_res.is_empty() {
        return uia_res;
    }
    // بديل احتياطي للتطبيقات القديمة التي لا تدعم UIA
    uia_imp::collect_enum_child_windows(target_hwnd, scr_w, scr_h)
}

#[cfg(not(windows))]
pub fn collect_hints(_target_hwnd: usize) -> Vec<UiHint> {
    Vec::new()
}

#[cfg(windows)]
mod uia_imp {
    use std::ffi::c_void;
    use std::mem::zeroed;

    use super::UiHint;

    // GUIDs مستخرجة مباشرةً من /usr/x86_64-w64-mingw32/include/uiautomationclient.h
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        d1: u32,
        d2: u16,
        d3: u16,
        d4: [u8; 8],
    }

    const CLSID_CUI_AUTOMATION: Guid = Guid {
        d1: 0xff48_dba4,
        d2: 0x60ef,
        d3: 0x4201,
        d4: [0xaa, 0x87, 0x54, 0x10, 0x3e, 0xef, 0x59, 0x4e],
    };
    const IID_IUI_AUTOMATION: Guid = Guid {
        d1: 0x30cb_e57d,
        d2: 0xd9d0,
        d3: 0x452a,
        d4: [0xab, 0x13, 0x7a, 0xc5, 0xac, 0x48, 0x25, 0xee],
    };

    const COINIT_MULTITHREADED: u32 = 0x0;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    const TREE_SCOPE_DESCENDANTS: i32 = 0x4;
    const UIA_CONTROL_TYPE_PROPERTY_ID: i32 = 30003;
    const VT_I4: u16 = 3;

    // أنواع العناصر القابلة للضغط (أزرار، روابط، قوائم، تبويبات، خانات، حقول نص...)
    const CLICKABLE_TYPES: &[(i32, &str)] = &[
        (50000, "btn"),   // Button
        (50005, "link"),  // Hyperlink
        (50019, "tab"),   // TabItem
        (50011, "menu"),  // MenuItem
        (50031, "btn"),   // SplitButton
        (50002, "check"), // CheckBox
        (50013, "radio"), // RadioButton
        (50003, "combo"), // ComboBox
        (50004, "edit"),  // Edit
        (50007, "item"),  // ListItem
    ];

    // تخطيط VARIANT مطابق تمامًا لـ Windows x64 (24 بايت)
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct VariantI4 {
        vt: u16,
        r1: u16,
        r2: u16,
        r3: u16,
        lval: i32,
        pad0: i32,
        pad1: u64,
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(
            rclsid: *const Guid,
            p_unk_outer: *mut c_void,
            dw_cls_context: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
    }

    #[link(name = "oleaut32")]
    unsafe extern "system" {
        fn SysStringLen(bstr: *const u16) -> u32;
        fn SysFreeString(bstr: *mut u16);
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowRect(hwnd: *mut c_void, lp_rect: *mut Rect) -> i32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
        fn IsWindowEnabled(hwnd: *mut c_void) -> i32;
        fn GetWindowTextLengthW(hwnd: *mut c_void) -> i32;
        fn GetWindowTextW(hwnd: *mut c_void, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn EnumChildWindows(
            hwnd_parent: *mut c_void,
            lp_enum_func: unsafe extern "system" fn(*mut c_void, isize) -> i32,
            l_param: isize,
        ) -> i32;
    }

    unsafe fn vtbl_fn<F: Copy>(obj: *mut c_void, index: usize) -> F {
        unsafe {
            let vtbl = *(obj as *const *const usize);
            let fp = *vtbl.add(index);
            std::mem::transmute_copy(&fp)
        }
    }

    unsafe fn release(obj: *mut c_void) {
        if !obj.is_null() {
            let f: unsafe extern "system" fn(*mut c_void) -> u32 = unsafe { vtbl_fn(obj, 2) };
            unsafe { f(obj) };
        }
    }

    fn kind_for(ct: i32) -> &'static str {
        CLICKABLE_TYPES
            .iter()
            .find(|(id, _)| *id == ct)
            .map(|(_, k)| *k)
            .unwrap_or("btn")
    }

    pub fn collect_uia(target_hwnd: usize, scr_w: i32, scr_h: i32) -> Vec<UiHint> {
        let mut out = Vec::new();
        unsafe {
            let hr_init = CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED);
            let should_uninit = hr_init >= 0; // S_OK or S_FALSE

            let mut uia: *mut c_void = std::ptr::null_mut();
            let hr = CoCreateInstance(
                &CLSID_CUI_AUTOMATION,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_IUI_AUTOMATION,
                &mut uia,
            );
            if hr < 0 || uia.is_null() {
                if should_uninit {
                    CoUninitialize();
                }
                return out;
            }

            // حدود النافذة المستهدفة لإهمال العناصر خارجها
            let mut wrc: Rect = zeroed();
            let has_wrc = GetWindowRect(target_hwnd as *mut c_void, &mut wrc) != 0;
            let clip_l = if has_wrc { wrc.left.max(0) } else { 0 };
            let clip_t = if has_wrc { wrc.top.max(0) } else { 0 };
            let clip_r = if has_wrc { wrc.right.min(scr_w) } else { scr_w };
            let clip_b = if has_wrc { wrc.bottom.min(scr_h) } else { scr_h };

            // slot 6: IUIAutomation::ElementFromHandle
            let el_from_hwnd: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *mut *mut c_void,
            ) -> i32 = vtbl_fn(uia, 6);
            let mut root_el: *mut c_void = std::ptr::null_mut();
            if el_from_hwnd(uia, target_hwnd as *mut c_void, &mut root_el) < 0 || root_el.is_null() {
                release(uia);
                if should_uninit {
                    CoUninitialize();
                }
                return out;
            }

            // slot 23: IUIAutomation::CreatePropertyCondition
            let create_prop_cond: unsafe extern "system" fn(
                *mut c_void,
                i32,
                VariantI4,
                *mut *mut c_void,
            ) -> i32 = vtbl_fn(uia, 23);
            let mut conds: Vec<*mut c_void> = Vec::with_capacity(CLICKABLE_TYPES.len());
            for &(ct_id, _) in CLICKABLE_TYPES {
                let v = VariantI4 {
                    vt: VT_I4,
                    r1: 0,
                    r2: 0,
                    r3: 0,
                    lval: ct_id,
                    pad0: 0,
                    pad1: 0,
                };
                let mut c: *mut c_void = std::ptr::null_mut();
                if create_prop_cond(uia, UIA_CONTROL_TYPE_PROPERTY_ID, v, &mut c) >= 0 && !c.is_null()
                {
                    conds.push(c);
                }
            }

            // slot 30: IUIAutomation::CreateOrConditionFromNativeArray
            let mut or_cond: *mut c_void = std::ptr::null_mut();
            if conds.len() >= 2 {
                let create_or: unsafe extern "system" fn(
                    *mut c_void,
                    *mut *mut c_void,
                    i32,
                    *mut *mut c_void,
                ) -> i32 = vtbl_fn(uia, 30);
                let _ = create_or(uia, conds.as_mut_ptr(), conds.len() as i32, &mut or_cond);
            }
            for c in conds {
                release(c);
            }

            if !or_cond.is_null() {
                // slot 6: IUIAutomationElement::FindAll
                let find_all: unsafe extern "system" fn(
                    *mut c_void,
                    i32,
                    *mut c_void,
                    *mut *mut c_void,
                ) -> i32 = vtbl_fn(root_el, 6);
                let mut arr: *mut c_void = std::ptr::null_mut();
                if find_all(root_el, TREE_SCOPE_DESCENDANTS, or_cond, &mut arr) >= 0 && !arr.is_null()
                {
                    // slot 3: get_Length, slot 4: GetElement
                    let get_len: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                        vtbl_fn(arr, 3);
                    let get_el: unsafe extern "system" fn(
                        *mut c_void,
                        i32,
                        *mut *mut c_void,
                    ) -> i32 = vtbl_fn(arr, 4);
                    let mut len: i32 = 0;
                    if get_len(arr, &mut len) >= 0 {
                        let scan_max = len.min(260);
                        for i in 0..scan_max {
                            if out.len() >= 80 {
                                break;
                            }
                            let mut el: *mut c_void = std::ptr::null_mut();
                            if get_el(arr, i, &mut el) < 0 || el.is_null() {
                                continue;
                            }
                            // slot 38: get_CurrentIsOffscreen
                            let get_off: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                                vtbl_fn(el, 38);
                            let mut offscreen: i32 = 0;
                            if get_off(el, &mut offscreen) >= 0 && offscreen != 0 {
                                release(el);
                                continue;
                            }
                            // slot 28: get_CurrentIsEnabled
                            let get_en: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                                vtbl_fn(el, 28);
                            let mut enabled: i32 = 1;
                            if get_en(el, &mut enabled) >= 0 && enabled == 0 {
                                release(el);
                                continue;
                            }
                            // slot 43: get_CurrentBoundingRectangle
                            let get_rect: unsafe extern "system" fn(*mut c_void, *mut Rect) -> i32 =
                                vtbl_fn(el, 43);
                            let mut rc: Rect = zeroed();
                            if get_rect(el, &mut rc) < 0 {
                                release(el);
                                continue;
                            }
                            let w = rc.right - rc.left;
                            let h = rc.bottom - rc.top;
                            if w < 10
                                || h < 10
                                || w > scr_w - 40
                                || h > scr_h - 40
                                || rc.right < clip_l + 4
                                || rc.left > clip_r - 4
                                || rc.bottom < clip_t + 4
                                || rc.top > clip_b - 4
                            {
                                release(el);
                                continue;
                            }
                            // تفادي تكدّس شارتين فوق نفس المركز تقريبًا
                            let cx = rc.left + w / 2;
                            let cy = rc.top + h / 2;
                            if out.iter().any(|h0: &UiHint| {
                                (h0.x + h0.w / 2 - cx).abs() < 16
                                    && (h0.y + h0.h / 2 - cy).abs() < 14
                            }) {
                                release(el);
                                continue;
                            }
                            // slot 21: get_CurrentControlType
                            let get_ct: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                                vtbl_fn(el, 21);
                            let mut ct: i32 = 0;
                            let _ = get_ct(el, &mut ct);

                            // slot 23: get_CurrentName
                            let get_name: unsafe extern "system" fn(
                                *mut c_void,
                                *mut *mut u16,
                            ) -> i32 = vtbl_fn(el, 23);
                            let mut bstr: *mut u16 = std::ptr::null_mut();
                            let name = if get_name(el, &mut bstr) >= 0 && !bstr.is_null() {
                                let blen = SysStringLen(bstr) as usize;
                                let s = if blen > 0 {
                                    String::from_utf16_lossy(std::slice::from_raw_parts(bstr, blen))
                                } else {
                                    String::new()
                                };
                                SysFreeString(bstr);
                                s.trim().to_string()
                            } else {
                                String::new()
                            };

                            out.push(UiHint {
                                num: 0,
                                name,
                                x: rc.left.max(0),
                                y: rc.top.max(0),
                                w,
                                h,
                                kind: kind_for(ct),
                            });
                            release(el);
                        }
                    }
                    release(arr);
                }
                release(or_cond);
            }

            release(root_el);
            release(uia);
            if should_uninit {
                CoUninitialize();
            }
        }
        // ترتيب منطقي: من الأعلى إلى الأسفل (بشرائح 18px) ثم من اليمين لليسار/أو اليسار لليمين
        out.sort_by_key(|it| (it.y / 18, it.x));
        for (i, it) in out.iter_mut().enumerate() {
            it.num = i + 1;
        }
        out
    }

    struct EnumCtx {
        out: Vec<UiHint>,
        scr_w: i32,
        scr_h: i32,
    }

    unsafe extern "system" fn enum_proc(hwnd: *mut c_void, lp: isize) -> i32 {
        unsafe {
            let ctx = &mut *(lp as *mut EnumCtx);
            if ctx.out.len() >= 80 {
                return 0;
            }
            if IsWindowVisible(hwnd) == 0 || IsWindowEnabled(hwnd) == 0 {
                return 1;
            }
            let mut rc: Rect = zeroed();
            if GetWindowRect(hwnd, &mut rc) == 0 {
                return 1;
            }
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if w < 16 || h < 14 || w > ctx.scr_w - 80 || h > ctx.scr_h - 80 {
                return 1;
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 || len > 120 {
                return 1;
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let got = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
            let name = if got > 0 {
                String::from_utf16_lossy(&buf[..got as usize])
                    .trim()
                    .to_string()
            } else {
                String::new()
            };
            if name.is_empty() {
                return 1;
            }
            let cx = rc.left + w / 2;
            let cy = rc.top + h / 2;
            if ctx.out.iter().any(|h0| {
                (h0.x + h0.w / 2 - cx).abs() < 16 && (h0.y + h0.h / 2 - cy).abs() < 14
            }) {
                return 1;
            }
            ctx.out.push(UiHint {
                num: 0,
                name,
                x: rc.left.max(0),
                y: rc.top.max(0),
                w,
                h,
                kind: "btn",
            });
            1
        }
    }

    pub fn collect_enum_child_windows(target_hwnd: usize, scr_w: i32, scr_h: i32) -> Vec<UiHint> {
        let mut ctx = EnumCtx {
            out: Vec::new(),
            scr_w,
            scr_h,
        };
        unsafe {
            EnumChildWindows(
                target_hwnd as *mut c_void,
                enum_proc,
                (&mut ctx as *mut EnumCtx) as isize,
            );
        }
        ctx.out.sort_by_key(|it| (it.y / 18, it.x));
        for (i, it) in ctx.out.iter_mut().enumerate() {
            it.num = i + 1;
        }
        ctx.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hint_numbers_and_commands() {
        assert_eq!(parse_hint_number("5"), Some(5));
        assert_eq!(parse_hint_number("١٢"), Some(12));
        assert_eq!(parse_hint_number("خمسة"), Some(5));
        assert_eq!(parse_hint_number("twelve"), Some(12));
        assert_eq!(parse_hint_command("اضغط 7"), Some((HintClickMode::Left, 7)));
        assert_eq!(parse_hint_command("يمين 3"), Some((HintClickMode::Right, 3)));
        assert_eq!(parse_hint_command("دبل رقم خمسة"), Some((HintClickMode::Double, 5)));
        assert_eq!(parse_hint_command("click 14"), Some((HintClickMode::Left, 14)));
        assert_eq!(
            parse_click_by_name("اضغط على حفظ"),
            Some((HintClickMode::Left, "حفظ".into()))
        );
        assert_eq!(
            parse_click_by_name("click button search"),
            Some((HintClickMode::Left, "search".into()))
        );
        assert_eq!(parse_click_by_name("اضغط 5"), None);
    }

    #[test]
    fn finds_best_hint_by_name() {
        let items = vec![
            UiHint { num: 1, name: "حفظ باسم".into(), x: 10, y: 10, w: 80, h: 30, kind: "btn" },
            UiHint { num: 2, name: "حفظ".into(), x: 100, y: 10, w: 60, h: 30, kind: "btn" },
            UiHint { num: 3, name: "إرسال الرسالة".into(), x: 200, y: 10, w: 90, h: 30, kind: "btn" },
        ];
        assert_eq!(find_hint_by_name(&items, "حفظ").map(|h| h.num), Some(2));
        assert_eq!(find_hint_by_name(&items, "إرسال").map(|h| h.num), Some(3));
    }
}
