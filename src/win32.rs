//! طبقة ويندوز الأصلية (Win32 FFI خالص بلا أي crates خارجية):
//! - حارس نسخة واحدة (`CreateMutexW`)
//! - `SendInput` يونيكود (UTF-16LE + `KEYEVENTF_EXTENDEDKEY`)
//! - تتبّع وإعادة التركيز (`AttachThreadInput` + مطابقة `PID`)
//! - الماوس (نقر/تمرير/سحب) + شبكة 3×3
//! - نغمة (`Beep`) + قفل الشاشة (`LockWorkStation`) + فتح الروابط/البرامج
//! - التقاط الميكروفون (`waveInOpen` — `winmm.dll`)
//! - أيقونة شريط المهام (`Shell_NotifyIconW`) + اختصار عام (`RegisterHotKey`)
//!
//! على غير ويندوز تعود الدوال بهدوء لتبقى الوحدة قابلة للبناء والاختبار على لينكس/ماك.

#[cfg(windows)]
pub mod imp {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex, OnceLock, atomic::{AtomicBool, Ordering}};

    pub type Hwnd = usize;
    pub const INPUT_KEYBOARD: u32 = 1;
    pub const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
    pub const KEYEVENTF_KEYUP: u32 = 0x0002;
    pub const KEYEVENTF_UNICODE: u32 = 0x0004;
    pub const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    pub const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    pub const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    pub const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    pub const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
    pub const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
    pub const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    pub const SW_RESTORE: i32 = 9;
    pub const SW_SHOW: i32 = 5;

    pub const WM_USER: u32 = 0x0400;
    pub const WM_NULL: u32 = 0x0000;
    pub const WM_COMMAND: u32 = 0x0111;
    pub const WM_DESTROY: u32 = 0x0002;
    #[allow(dead_code)]
    pub const WM_QUIT: u32 = 0x0012;
    pub const WM_LBUTTONUP: u32 = 0x0202;
    pub const WM_RBUTTONUP: u32 = 0x0205;
    pub const WM_HOTKEY: u32 = 0x0312;
    pub const TRAY_CB_MSG: u32 = WM_USER + 100;
    const WM_USER_SET_HOTKEY: u32 = WM_USER + 101;

    const NIM_ADD: u32 = 0;
    const NIM_MODIFY: u32 = 1;
    const NIM_DELETE: u32 = 2;
    const NIF_MESSAGE: u32 = 1;
    const NIF_ICON: u32 = 2;
    const NIF_TIP: u32 = 4;
    const NIF_INFO: u32 = 0x10;
    const MF_STRING: u32 = 0;
    const MF_SEPARATOR: u32 = 0x800;
    const MF_CHECKED: u32 = 8;
    const TPM_RIGHTBUTTON: u32 = 2;
    const TPM_RETURNCMD: u32 = 0x100;
    const TPM_LEFTBUTTON: u32 = 0;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;
    const MOD_ALT: u32 = 1;
    const MOD_CONTROL: u32 = 2;
    const MOD_SHIFT: u32 = 4;
    const MOD_NOREPEAT: u32 = 0x4000;
    const HOTKEY_ID: i32 = 0x4D4D;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeybdInput {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MouseInput {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct HardwareInput {
        u_msg: u32,
        w_param_l: u16,
        w_param_h: u16,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    union InputUnion {
        ki: KeybdInput,
        mi: MouseInput,
        hi: HardwareInput,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Input {
        r#type: u32,
        u: InputUnion,
    }

    #[repr(C)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }

    #[repr(C)]
    pub struct Msg {
        pub hwnd: *mut c_void,
        pub message: u32,
        pub w_param: usize,
        pub l_param: isize,
        pub time: u32,
        pub pt: Point,
        pub l_private: u32,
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

    #[repr(C)]
    struct NotifyIconDataW {
        cb_size: u32,
        hwnd: *mut c_void,
        u_id: u32,
        u_flags: u32,
        u_callback_message: u32,
        h_icon: *mut c_void,
        sz_tip: [u16; 128],
        dw_state: u32,
        dw_state_mask: u32,
        sz_info: [u16; 256],
        u_timeout_or_version: u32,
        sz_info_title: [u16; 64],
        dw_info_flags: u32,
        guid_item: [u8; 16],
        h_balloon_icon: *mut c_void,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct IconInfo {
        f_icon: i32,
        x_hotspot: u32,
        y_hotspot: u32,
        hbm_mask: *mut c_void,
        hbm_color: *mut c_void,
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct WaveFormatEx {
        w_format_tag: u16,
        n_channels: u16,
        n_samples_per_sec: u32,
        n_avg_bytes_per_sec: u32,
        n_block_align: u16,
        w_bits_per_sample: u16,
        cb_size: u16,
    }

    #[repr(C)]
    struct WaveHdr {
        lp_data: *mut u8,
        dw_buffer_length: u32,
        dw_bytes_recorded: u32,
        dw_user: usize,
        dw_flags: u32,
        dw_loops: u32,
        lp_next: *mut WaveHdr,
        reserved: usize,
    }

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: *mut c_void,
        h_instance: *mut c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: usize,
        lpfn_hook: *mut c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowW(cls: *const u16, title: *const u16) -> *mut c_void;
        fn OpenClipboard(hwnd: *mut c_void) -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(fmt: u32) -> *mut c_void;
        fn SetClipboardData(fmt: u32, hmem: *mut c_void) -> *mut c_void;
        fn CloseClipboard() -> i32;
        fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
        fn GetForegroundWindow() -> *mut c_void;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
        fn IsWindow(hwnd: *mut c_void) -> i32;
        fn IsIconic(hwnd: *mut c_void) -> i32;
        fn ShowWindow(hwnd: *mut c_void, n_cmd_show: i32) -> i32;
        fn GetWindowTextLengthW(hwnd: *mut c_void) -> i32;
        fn GetWindowTextW(hwnd: *mut c_void, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetClassNameW(hwnd: *mut c_void, lp_class: *mut u16, n_max_count: i32) -> i32;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, lpdw_process_id: *mut u32) -> u32;
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
        fn LockWorkStation() -> i32;
        fn mouse_event(dw_flags: u32, dx: i32, dy: i32, dw_data: i32, dw_extra: usize);
        pub fn GetCursorPos(lp_point: *mut Point) -> i32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
        fn CreateIconIndirect(piconinfo: *const IconInfo) -> *mut c_void;
        fn DestroyIcon(hicon: *mut c_void) -> i32;
        fn RegisterClassW(lp_wnd_class: *const WndClassW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: *mut c_void,
            menu: *mut c_void,
            instance: *mut c_void,
            param: *mut c_void,
        ) -> *mut c_void;
        fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize;
        pub fn GetMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32) -> i32;
        pub fn TranslateMessage(msg: *const Msg) -> i32;
        pub fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostMessageW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> i32;
        fn PostQuitMessage(exit_code: i32);
        fn DestroyWindow(hwnd: *mut c_void) -> i32;
        fn EnableWindow(hwnd: *mut c_void, enable: i32) -> i32;
        fn SetWindowTextW(hwnd: *mut c_void, text: *const u16) -> i32;
        fn SetFocus(hwnd: *mut c_void) -> *mut c_void;
        fn GetParent(hwnd: *mut c_void) -> *mut c_void;
        fn GetDlgItem(hwnd: *mut c_void, id: i32) -> *mut c_void;
        fn GetWindowLongPtrW(hwnd: *mut c_void, idx: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: *mut c_void, idx: i32, val: isize) -> isize;
        fn CreatePopupMenu() -> *mut c_void;
        fn AppendMenuW(hmenu: *mut c_void, flags: u32, id: usize, text: *const u16) -> i32;
        fn DestroyMenu(hmenu: *mut c_void) -> i32;
        fn TrackPopupMenu(
            hmenu: *mut c_void,
            flags: u32,
            x: i32,
            y: i32,
            reserved: i32,
            hwnd: *mut c_void,
            prc_rect: *const Rect,
        ) -> i32;
        fn RegisterHotKey(hwnd: *mut c_void, id: i32, fs_modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: *mut c_void, id: i32) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetCurrentProcessId() -> u32;
        fn GetCurrentProcess() -> *mut c_void;
        fn GetTickCount64() -> u64;
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetLastError() -> u32;
        fn CreateMutexW(attrs: *mut c_void, initial_owner: i32, name: *const u16) -> *mut c_void;
        fn CloseHandle(h: *mut c_void) -> i32;
        fn Beep(freq: u32, duration: u32) -> i32;
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalLock(hmem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(hmem: *mut c_void) -> i32;
        fn GlobalSize(hmem: *mut c_void) -> usize;
    }

    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
        fn GetSaveFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }

    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            proc_handle: *mut c_void,
            pmc: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NotifyIconDataW) -> i32;
        fn ShellExecuteW(
            hwnd: *mut c_void,
            op: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show_cmd: i32,
        ) -> isize;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateDIBSection(
            hdc: *mut c_void,
            pbmi: *const BitmapInfoHeader,
            usage: u32,
            ppv_bits: *mut *mut c_void,
            h_section: *mut c_void,
            offset: u32,
        ) -> *mut c_void;
        fn CreateBitmap(w: i32, h: i32, planes: u32, bpp: u32, bits: *const c_void) -> *mut c_void;
        fn DeleteObject(ho: *mut c_void) -> i32;
    }

    #[repr(C)]
    struct WaveInCapsW {
        w_mid: u16,
        w_pid: u16,
        v_driver_version: u32,
        sz_pname: [u16; 32],
        dw_formats: u32,
        w_channels: u16,
        w_reserved1: u16,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveInGetNumDevs() -> u32;
        fn waveInGetDevCapsW(u_device_id: usize, pwic: *mut WaveInCapsW, cbwic: u32) -> u32;
        fn waveInOpen(
            phwi: *mut *mut c_void,
            u_device_id: u32,
            pwfx: *const WaveFormatEx,
            dw_callback: usize,
            dw_instance: usize,
            fdw_open: u32,
        ) -> u32;
        fn waveInPrepareHeader(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveInUnprepareHeader(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveInAddBuffer(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveInStart(hwi: *mut c_void) -> u32;
        fn waveInReset(hwi: *mut c_void) -> u32;
        fn waveInClose(hwi: *mut c_void) -> u32;
    }

    pub fn mic_device_count() -> u32 {
        unsafe { waveInGetNumDevs() }
    }

    pub fn list_mic_devices() -> Vec<String> {
        let n = mic_device_count();
        let mut out = Vec::with_capacity(n as usize);
        for i in 0..n {
            let mut caps: WaveInCapsW = unsafe { zeroed() };
            let rc = unsafe { waveInGetDevCapsW(i as usize, &mut caps, size_of::<WaveInCapsW>() as u32) };
            let name = if rc == 0 {
                let end = caps.sz_pname.iter().position(|&c| c == 0).unwrap_or(caps.sz_pname.len());
                String::from_utf16_lossy(&caps.sz_pname[..end])
            } else {
                format!("Microphone {}", i + 1)
            };
            out.push(name);
        }
        out
    }

    pub fn log_mic_devices() {
        for (i, name) in list_mic_devices().iter().enumerate() {
            crate::storage::log_line(&format!("[mic] جهاز #{}: {}", i, name));
        }
    }

    fn mm_error_desc(code: u32) -> &'static str {
        match code {
            0 => "OK",
            1 => "خطأ عام (MMSYSERR_ERROR)",
            2 => "لا يوجد جهاز إدخال صالح (MMSYSERR_BADDEVICEID)",
            4 => "الميكروفون مستخدم بواسطة برنامج آخر (MMSYSERR_ALLOCATED)",
            6 => "لا يوجد تعريف للميكروفون (MMSYSERR_NODRIVER)",
            7 => "نفدت الذاكرة (MMSYSERR_NOMEM)",
            11 => "معامل غير صالح (MMSYSERR_INVALPARAM)",
            32 => "صيغة الصوت غير مدعومة (WAVERR_BADFORMAT)",
            _ => "خطأ غير معروف في WinMM",
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn fill_wide(dst: &mut [u16], s: &str) {
        dst.fill(0);
        for (i, u) in s.encode_utf16().take(dst.len().saturating_sub(1)).enumerate() {
            dst[i] = u;
        }
    }

    pub fn acquire_mutex(name: &str) -> Option<usize> {
        let w = to_wide(name);
        let h = unsafe { CreateMutexW(std::ptr::null_mut(), 0, w.as_ptr()) };
        if h.is_null() {
            return Some(0);
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe { CloseHandle(h) };
            return None;
        }
        Some(h as usize)
    }

    pub fn release_mutex(handle: usize) {
        if handle != 0 {
            unsafe { CloseHandle(handle as *mut c_void) };
        }
    }

    pub fn get_foreground() -> Hwnd {
        unsafe { GetForegroundWindow() as usize }
    }

    pub fn exists(hwnd: Hwnd) -> bool {
        hwnd != 0 && unsafe { IsWindow(hwnd as *mut c_void) != 0 }
    }

    pub fn get_title(hwnd: Hwnd) -> String {
        if hwnd == 0 {
            return String::new();
        }
        let n = unsafe { GetWindowTextLengthW(hwnd as *mut c_void) };
        if n <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (n + 1) as usize];
        let got = unsafe { GetWindowTextW(hwnd as *mut c_void, buf.as_mut_ptr(), n + 1) };
        if got <= 0 {
            String::new()
        } else {
            String::from_utf16_lossy(&buf[..got as usize])
        }
    }

    pub fn is_own(hwnd: Hwnd) -> bool {
        if hwnd == 0 {
            return false;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd as *mut c_void, &mut pid) };
        pid != 0 && pid == unsafe { GetCurrentProcessId() }
    }

    pub fn is_shell(hwnd: Hwnd) -> bool {
        if hwnd == 0 {
            return false;
        }
        let mut buf = [0u16; 128];
        let n = unsafe { GetClassNameW(hwnd as *mut c_void, buf.as_mut_ptr(), 128) };
        if n <= 0 {
            return false;
        }
        let cls = String::from_utf16_lossy(&buf[..n as usize]);
        matches!(
            cls.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "Progman"
                | "WorkerW"
        )
    }

    pub fn restore(hwnd: Hwnd) -> bool {
        if !exists(hwnd) {
            return false;
        }
        let h = hwnd as *mut c_void;
        if get_foreground() == hwnd {
            return true;
        }
        let our = unsafe { GetCurrentThreadId() };
        for _ in 0..6 {
            let fg = unsafe { GetForegroundWindow() };
            let fg_tid = if !fg.is_null() {
                unsafe { GetWindowThreadProcessId(fg, std::ptr::null_mut()) }
            } else {
                0
            };
            let attached = fg_tid != 0 && fg_tid != our;
            if attached {
                unsafe { AttachThreadInput(fg_tid, our, 1) };
            }
            unsafe {
                if IsIconic(h) != 0 {
                    ShowWindow(h, SW_RESTORE);
                }
                SetForegroundWindow(h);
            }
            if attached {
                unsafe { AttachThreadInput(fg_tid, our, 0) };
            }
            if get_foreground() == hwnd {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(70));
        }
        get_foreground() == hwnd
    }

    fn key_input(vk: u16, flags: u32) -> Input {
        Input {
            r#type: INPUT_KEYBOARD,
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: vk,
                    w_scan: 0,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        }
    }

    fn send_inputs(items: &[Input]) -> bool {
        if items.is_empty() {
            return false;
        }
        let sent = unsafe { SendInput(items.len() as u32, items.as_ptr(), size_of::<Input>() as i32) };
        sent as usize == items.len()
    }

    pub fn type_text(text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        let clean = text.replace("\r\n", "\n").replace('\n', "\r");
        let codes: Vec<u16> = clean.encode_utf16().collect();
        for chunk in codes.chunks(128) {
            let mut items = Vec::with_capacity(chunk.len() * 2);
            for &code in chunk {
                items.push(Input {
                    r#type: INPUT_KEYBOARD,
                    u: InputUnion {
                        ki: KeybdInput {
                            w_vk: 0,
                            w_scan: code,
                            dw_flags: KEYEVENTF_UNICODE,
                            time: 0,
                            dw_extra_info: 0,
                        },
                    },
                });
                items.push(Input {
                    r#type: INPUT_KEYBOARD,
                    u: InputUnion {
                        ki: KeybdInput {
                            w_vk: 0,
                            w_scan: code,
                            dw_flags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                            time: 0,
                            dw_extra_info: 0,
                        },
                    },
                });
            }
            if !send_inputs(&items) {
                return false;
            }
        }
        true
    }

    fn vk_lookup(name: &str) -> Option<(u16, u32)> {
        let low = name.trim().to_ascii_lowercase();
        let (vk, ext) = match low.as_str() {
            "backspace" => (0x08, false),
            "enter" => (0x0D, false),
            "tab" => (0x09, false),
            "esc" => (0x1B, false),
            "space" => (0x20, false),
            "delete" => (0x2E, true),
            "home" => (0x24, true),
            "end" => (0x23, true),
            "up" => (0x26, true),
            "down" => (0x28, true),
            "left" => (0x25, true),
            "right" => (0x27, true),
            "pgup" => (0x21, true),
            "pgdn" => (0x22, true),
            "ctrl" => (0x11, false),
            "alt" => (0x12, false),
            "shift" => (0x10, false),
            "win" => (0x5B, true),
            "volup" => (0xAF, true),
            "voldown" => (0xAE, true),
            "volmute" => (0xAD, true),
            "playpause" => (0xB3, true),
            "medianext" => (0xB0, true),
            "mediaprev" => (0xB1, true),
            "mediastop" => (0xB2, true),
            "printscr" => (0x2C, true),
            "insert" => (0x2D, true),
            "apps" => (0x5D, true),
            "capslock" => (0x14, false),
            "plus" | "+" => (0xBB, false),
            "minus" => (0xBD, false),
            "/" => (0xBF, false),
            ";" => (0xBA, false),
            "=" => (0xBB, false),
            "," => (0xBC, false),
            "." => (0xBE, false),
            "-" => (0xBD, false),
            "'" => (0xDE, false),
            "`" => (0xC0, false),
            "\\" => (0xDC, false),
            "[" => (0xDB, false),
            "]" => (0xDD, false),
            s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
                (s.as_bytes()[0].to_ascii_uppercase() as u16, false)
            }
            s if s.starts_with('f') => {
                let n = s[1..].parse::<u16>().ok()?;
                if (1..=12).contains(&n) {
                    (0x6F + n, false)
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        Some((vk, if ext { KEYEVENTF_EXTENDEDKEY } else { 0 }))
    }

    pub fn send_chord(keys: &[String]) -> bool {
        if keys.is_empty() {
            return false;
        }
        let mut downs = Vec::with_capacity(keys.len());
        let mut ups = Vec::with_capacity(keys.len());
        for k in keys {
            let Some((vk, ext)) = vk_lookup(k) else {
                return false;
            };
            downs.push(key_input(vk, ext));
            ups.push(key_input(vk, ext | KEYEVENTF_KEYUP));
        }
        ups.reverse();
        if !send_inputs(&downs) {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        send_inputs(&ups)
    }

    pub fn backspace_n(count: usize) -> bool {
        let n = count.min(400);
        if n == 0 {
            return false;
        }
        for done in (0..n).step_by(32) {
            let batch = (n - done).min(32);
            let mut items = Vec::with_capacity(batch * 2);
            for _ in 0..batch {
                items.push(key_input(0x08, 0));
                items.push(key_input(0x08, KEYEVENTF_KEYUP));
            }
            if !send_inputs(&items) {
                return false;
            }
        }
        true
    }

    pub fn lock_screen() -> bool {
        unsafe { LockWorkStation() != 0 }
    }

    pub fn click(right: bool, double: bool) -> bool {
        let (down, up) = if right {
            (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
        } else {
            (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
        };
        let reps = if double { 2 } else { 1 };
        for i in 0..reps {
            unsafe {
                mouse_event(down, 0, 0, 0, 0);
                mouse_event(up, 0, 0, 0, 0);
            }
            if i + 1 < reps {
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
        }
        true
    }

    pub fn middle_click() -> bool {
        unsafe {
            mouse_event(MOUSEEVENTF_MIDDLEDOWN, 0, 0, 0, 0);
            mouse_event(MOUSEEVENTF_MIDDLEUP, 0, 0, 0, 0);
        }
        true
    }

    pub fn mouse_hold(right: bool) -> bool {
        let flag = if right {
            MOUSEEVENTF_RIGHTDOWN
        } else {
            MOUSEEVENTF_LEFTDOWN
        };
        unsafe { mouse_event(flag, 0, 0, 0, 0) };
        true
    }

    pub fn mouse_release(right: bool) -> bool {
        let flag = if right {
            MOUSEEVENTF_RIGHTUP
        } else {
            MOUSEEVENTF_LEFTUP
        };
        unsafe { mouse_event(flag, 0, 0, 0, 0) };
        true
    }

    pub fn scroll(lines: i32) -> bool {
        unsafe { mouse_event(MOUSEEVENTF_WHEEL, 0, 0, lines * 120, 0) };
        true
    }

    pub fn nudge(dx: i32, dy: i32) -> bool {
        let mut pt = Point { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut pt) } == 0 {
            return false;
        }
        unsafe { SetCursorPos(pt.x + dx, pt.y + dy) != 0 }
    }

    pub fn set_cursor(x: i32, y: i32) -> bool {
        unsafe { SetCursorPos(x, y) != 0 }
    }

    pub fn screen_size() -> (i32, i32) {
        unsafe extern "system" {
            fn GetSystemMetrics(index: i32) -> i32;
        }
        unsafe { (GetSystemMetrics(0).max(640), GetSystemMetrics(1).max(480)) }
    }

    pub fn is_hotkey_down(spec: &str) -> bool {
        unsafe extern "system" {
            fn GetAsyncKeyState(vkey: i32) -> i16;
        }
        let (mods, vk) = parse_hotkey(spec);
        if vk == 0 {
            return false;
        }
        let down = |k: i32| unsafe { (GetAsyncKeyState(k) as u16 & 0x8000) != 0 };
        if !down(vk as i32) {
            return false;
        }
        if (mods & MOD_CONTROL) != 0 && !down(0x11) {
            return false;
        }
        if (mods & MOD_ALT) != 0 && !down(0x12) {
            return false;
        }
        if (mods & MOD_SHIFT) != 0 && !down(0x10) {
            return false;
        }
        true
    }

    // --------------------- التشغيل التلقائي مع ويندوز (HKCU Run) --------------------- //
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hkey: usize,
            sub_key: *const u16,
            options: u32,
            sam: u32,
            phk_result: *mut usize,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: usize,
            value_name: *const u16,
            reserved: *mut u32,
            lp_type: *mut u32,
            data: *mut u8,
            cb_data: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            hkey: usize,
            value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegDeleteValueW(hkey: usize, value_name: *const u16) -> i32;
        fn RegCloseKey(hkey: usize) -> i32;
    }

    const HKEY_CURRENT_USER: usize = 0x8000_0001;
    const KEY_READ: u32 = 0x20019;
    const KEY_WRITE: u32 = 0x20006;
    const REG_SZ: u32 = 1;
    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_VALUE: &str = "MumliDesktop";

    pub fn is_autostart_enabled() -> bool {
        let sub = to_wide(RUN_SUBKEY);
        let val = to_wide(RUN_VALUE);
        let mut hkey: usize = 0;
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut hkey) } != 0 {
            return false;
        }
        let mut cb: u32 = 0;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                val.as_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut cb,
            )
        };
        unsafe { RegCloseKey(hkey) };
        rc == 0 && cb > 2
    }

    pub fn set_autostart(enabled: bool) -> bool {
        let sub = to_wide(RUN_SUBKEY);
        let val = to_wide(RUN_VALUE);
        let mut hkey: usize = 0;
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_WRITE, &mut hkey) } != 0 {
            return false;
        }
        let ok = if enabled {
            let exe = std::env::current_exe()
                .map(|p| format!("\"{}\"", p.display()))
                .unwrap_or_default();
            if exe.is_empty() {
                false
            } else {
                let w = to_wide(&exe);
                let bytes = (w.len() * 2) as u32;
                unsafe {
                    RegSetValueExW(hkey, val.as_ptr(), 0, REG_SZ, w.as_ptr() as *const u8, bytes)
                        == 0
                }
            }
        } else {
            let rc = unsafe { RegDeleteValueW(hkey, val.as_ptr()) };
            rc == 0 || rc == 2 // ERROR_FILE_NOT_FOUND
        };
        unsafe { RegCloseKey(hkey) };
        ok
    }

    pub fn play_chime(start: bool) {
        let (freq, dur) = if start { (880, 65) } else { (520, 75) };
        std::thread::spawn(move || unsafe {
            Beep(freq, dur);
        });
    }

    pub fn shell_open(target: &str) -> bool {
        let op = to_wide("open");
        let file = to_wide(target);
        let res = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOW,
            )
        };
        res > 32
    }

    pub fn focus_existing_window(class_name: &str) {
        let cls = to_wide(class_name);
        let hwnd = unsafe { FindWindowW(cls.as_ptr(), std::ptr::null()) };
        if !hwnd.is_null() {
            unsafe {
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
        }
    }

    pub fn clipboard_get_text() -> Option<String> {
        const CF_UNICODETEXT: u32 = 13;
        const MAX_CLIP_BYTES: usize = 1024 * 1024;
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return None;
            }
            let hmem = GetClipboardData(CF_UNICODETEXT);
            if hmem.is_null() {
                CloseClipboard();
                return None;
            }
            let size = GlobalSize(hmem).min(MAX_CLIP_BYTES);
            let max_u16 = size / 2;
            if max_u16 == 0 {
                CloseClipboard();
                return None;
            }
            let ptr = GlobalLock(hmem) as *const u16;
            let result = if !ptr.is_null() {
                let slice = std::slice::from_raw_parts(ptr, max_u16);
                let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
                let s = String::from_utf16_lossy(&slice[..end]);
                GlobalUnlock(hmem);
                Some(s)
            } else {
                None
            };
            CloseClipboard();
            result
        }
    }

    pub fn clipboard_set_text(text: &str) -> bool {
        const CF_UNICODETEXT: u32 = 13;
        const GMEM_MOVEABLE: u32 = 0x0002;
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let bytes = wide.len() * 2;
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return false;
            }
            EmptyClipboard();
            let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if hmem.is_null() {
                CloseClipboard();
                return false;
            }
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                GlobalUnlock(hmem);
            }
            let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
            CloseClipboard();
            ok
        }
    }

    pub fn open_audio_file_dialog() -> Option<std::path::PathBuf> {
        let filter: Vec<u16> = "ملفات صوت وفيديو\0*.mp3;*.m4a;*.wav;*.ogg;*.flac;*.opus;*.aac;*.3gp;*.mp4;*.mkv;*.mov;*.webm\0كل الملفات\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title = to_wide("اختر ملفًا صوتيًا أو فيديو");
        let mut buf = vec![0u16; 1024];
        let mut ofn: OpenFileNameW = unsafe { zeroed() };
        ofn.l_struct_size = size_of::<OpenFileNameW>() as u32;
        ofn.lpstr_filter = filter.as_ptr();
        ofn.lpstr_file = buf.as_mut_ptr();
        ofn.n_max_file = buf.len() as u32;
        ofn.lpstr_title = title.as_ptr();
        ofn.flags = 0x0000_0800 | 0x0000_1000 | 0x0008_0000; // PATHMUSTEXIST | FILEMUSTEXIST | EXPLORER
        if unsafe { GetOpenFileNameW(&mut ofn) } != 0 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let path = String::from_utf16_lossy(&buf[..end]);
            if !path.is_empty() {
                return Some(std::path::PathBuf::from(path));
            }
        }
        None
    }

    pub fn save_text_file_dialog(default_name: &str) -> Option<std::path::PathBuf> {
        let filter: Vec<u16> = "ملف نصي (*.txt)\0*.txt\0كل الملفات\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title = to_wide("حفظ النص المفرَّغ");
        let def_ext = to_wide("txt");
        let mut buf = vec![0u16; 1024];
        fill_wide(&mut buf, default_name);
        let mut ofn: OpenFileNameW = unsafe { zeroed() };
        ofn.l_struct_size = size_of::<OpenFileNameW>() as u32;
        ofn.lpstr_filter = filter.as_ptr();
        ofn.lpstr_file = buf.as_mut_ptr();
        ofn.n_max_file = buf.len() as u32;
        ofn.lpstr_title = title.as_ptr();
        ofn.lpstr_def_ext = def_ext.as_ptr();
        ofn.flags = 0x0000_0002 | 0x0000_0800 | 0x0008_0000; // OVERWRITEPROMPT | PATHMUSTEXIST | EXPLORER
        let ok = unsafe { GetSaveFileNameW(&mut ofn) != 0 };
        if ok {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let path = String::from_utf16_lossy(&buf[..end]);
            if !path.is_empty() {
                return Some(std::path::PathBuf::from(path));
            }
        }
        None
    }

    pub enum EditDialogResult {
        Save { aliases: String, actions: String },
        ToggleDisable,
        ResetDefault,
        Cancel,
    }

    struct EditDlgState {
        done: bool,
        res: EditDialogResult,
        aliases_hwnd: *mut c_void,
        actions_hwnd: *mut c_void,
        capture_btn_hwnd: *mut c_void,
        capturing: bool,
        single_input: bool,
    }

    fn is_vk_down(vk: i32) -> bool {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetAsyncKeyState(vkey: i32) -> i16;
        }
        unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
    }

    fn vk_to_key_name(vk: usize) -> Option<String> {
        let s = match vk {
            0x08 => "backspace",
            0x09 => "tab",
            0x0D => "enter",
            0x13 => "pause",
            0x1B => "esc",
            0x20 => "space",
            0x21 => "pgup",
            0x22 => "pgdn",
            0x23 => "end",
            0x24 => "home",
            0x25 => "left",
            0x26 => "up",
            0x27 => "right",
            0x28 => "down",
            0x2C => "printscr",
            0x2D => "insert",
            0x2E => "delete",
            0x30..=0x39 => return Some(((vk as u8) as char).to_string()),
            0x41..=0x5A => return Some((((vk as u8) + 32) as char).to_string()),
            0x70..=0x7B => return Some(format!("f{}", vk - 0x6F)),
            0xBA => ";",
            0xBB => "plus",
            0xBC => ",",
            0xBD => "minus",
            0xBE => ".",
            0xBF => "/",
            0xC0 => "`",
            0xDB => "[",
            0xDC => "\\",
            0xDD => "]",
            0xDE => "'",
            _ => return None,
        };
        Some(s.to_string())
    }

    fn format_captured_chord(vk: usize) -> Option<String> {
        // تجاهل مفاتيح التعديل وحدها أثناء الانتظار حتى يضغط المستخدم الزر الفعلي
        if matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5) {
            return None;
        }
        let key = vk_to_key_name(vk)?;
        let mut parts: Vec<String> = Vec::new();
        if is_vk_down(0x11) {
            parts.push("ctrl".into());
        }
        if is_vk_down(0x12) {
            parts.push("alt".into());
        }
        if is_vk_down(0x10) {
            parts.push("shift".into());
        }
        if is_vk_down(0x5B) || is_vk_down(0x5C) {
            parts.push("win".into());
        }
        parts.push(key);
        Some(format!("@{}", parts.join("+")))
    }

    unsafe fn read_ctrl_text(hwnd: *mut c_void) -> String {
        if hwnd.is_null() {
            return String::new();
        }
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let got = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1) };
        if got > 0 {
            String::from_utf16_lossy(&buf[..got as usize]).trim().to_string()
        } else {
            String::new()
        }
    }

    unsafe extern "system" fn edit_dlg_proc(
        hwnd: *mut c_void,
        msg: u32,
        wp: usize,
        lp: isize,
    ) -> isize {
        const GWLP_USERDATA: i32 = -21;
        const WM_CLOSE: u32 = 0x0010;
        const ID_SAVE: usize = 101;
        const ID_DISABLE: usize = 102;
        const ID_RESET: usize = 103;
        const ID_CANCEL: usize = 104;
        const ID_CAPTURE: usize = 105;

        unsafe {
            if msg == WM_COMMAND {
                let id = wp & 0xFFFF;
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditDlgState;
                if !ptr.is_null() {
                    let st = &mut *ptr;
                    match id {
                        ID_CAPTURE => {
                            st.capturing = !st.capturing;
                            let lbl = if st.capturing {
                                "اضغط الزر الآن..."
                            } else {
                                "التقط زر"
                            };
                            SetWindowTextW(st.capture_btn_hwnd, to_wide(lbl).as_ptr());
                            SetFocus(hwnd);
                            return 0;
                        }
                        ID_SAVE => {
                            let aliases = read_ctrl_text(st.aliases_hwnd);
                            let actions = if st.single_input {
                                String::new()
                            } else {
                                read_ctrl_text(st.actions_hwnd)
                            };
                            st.res = EditDialogResult::Save { aliases, actions };
                            st.done = true;
                            DestroyWindow(hwnd);
                            return 0;
                        }
                        ID_DISABLE => {
                            st.res = EditDialogResult::ToggleDisable;
                            st.done = true;
                            DestroyWindow(hwnd);
                            return 0;
                        }
                        ID_RESET => {
                            st.res = EditDialogResult::ResetDefault;
                            st.done = true;
                            DestroyWindow(hwnd);
                            return 0;
                        }
                        ID_CANCEL => {
                            st.res = EditDialogResult::Cancel;
                            st.done = true;
                            DestroyWindow(hwnd);
                            return 0;
                        }
                        _ => {}
                    }
                }
            } else if msg == WM_CLOSE {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditDlgState;
                if !ptr.is_null() {
                    (*ptr).done = true;
                }
                DestroyWindow(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }

    pub fn edit_command_dialog(
        title: &str,
        initial_aliases: &str,
        initial_actions: &str,
        is_disabled: bool,
        can_reset: bool,
    ) -> EditDialogResult {
        const WS_POPUP: u32 = 0x8000_0000;
        const WS_CAPTION: u32 = 0x00C0_0000;
        const WS_SYSMENU: u32 = 0x0008_0000;
        const WS_CHILD: u32 = 0x4000_0000;
        const WS_VISIBLE: u32 = 0x1000_0000;
        const WS_BORDER: u32 = 0x0080_0000;
        const WS_TABSTOP: u32 = 0x0001_0000;
        const ES_AUTOHSCROLL: u32 = 0x0080;
        const WS_EX_RTLREADING: u32 = 0x0000_2000;
        const WS_EX_LAYOUTRTL: u32 = 0x0040_0000;
        const GWLP_USERDATA: i32 = -21;

        let cls_name = to_wide("MumliCmdEditDlg");
        let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
        let wc = WndClassW {
            style: 0,
            lpfn_wnd_proc: Some(edit_dlg_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: std::ptr::null_mut(),
            h_cursor: std::ptr::null_mut(),
            hbr_background: 6 as *mut c_void, // COLOR_WINDOW + 1
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: cls_name.as_ptr(),
        };
        unsafe {
            let _ = RegisterClassW(&wc);
            let w = 520;
            let h = 250;
            let hwnd = CreateWindowExW(
                0x0000_0008, // WS_EX_TOPMOST
                cls_name.as_ptr(),
                to_wide(title).as_ptr(),
                WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                260,
                180,
                w,
                h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                return EditDialogResult::Cancel;
            }
            let st_cls = to_wide("STATIC");
            let ed_cls = to_wide("EDIT");
            let bt_cls = to_wide("BUTTON");

            CreateWindowExW(
                WS_EX_RTLREADING,
                st_cls.as_ptr(),
                to_wide("العبارات الصوتية (مفصولة بفاصلة ، أو ,):").as_ptr(),
                WS_CHILD | WS_VISIBLE,
                20, 14, 464, 22, hwnd, std::ptr::null_mut(), hinst, std::ptr::null_mut(),
            );
            let aliases_hwnd = CreateWindowExW(
                WS_EX_LAYOUTRTL,
                ed_cls.as_ptr(),
                to_wide(initial_aliases).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
                20, 40, 464, 28, hwnd, 11 as *mut c_void, hinst, std::ptr::null_mut(),
            );
            CreateWindowExW(
                WS_EX_RTLREADING,
                st_cls.as_ptr(),
                to_wide("الإجراء / الاختصار (أو اضغط «التقط زر» ثم اضغط المفتاح مباشرةً):").as_ptr(),
                WS_CHILD | WS_VISIBLE,
                20, 82, 464, 22, hwnd, std::ptr::null_mut(), hinst, std::ptr::null_mut(),
            );
            let actions_hwnd = CreateWindowExW(
                0,
                ed_cls.as_ptr(),
                to_wide(initial_actions).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
                20, 108, 344, 28, hwnd, 12 as *mut c_void, hinst, std::ptr::null_mut(),
            );
            let capture_btn_hwnd = CreateWindowExW(
                0,
                bt_cls.as_ptr(),
                to_wide("التقط زر").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                372, 108, 112, 28, hwnd, 105 as *mut c_void, hinst, std::ptr::null_mut(),
            );

            CreateWindowExW(
                0, bt_cls.as_ptr(), to_wide("حفظ").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | 1, // BS_DEFPUSHBUTTON
                384, 158, 100, 34, hwnd, 101 as *mut c_void, hinst, std::ptr::null_mut(),
            );
            CreateWindowExW(
                0, bt_cls.as_ptr(),
                to_wide(if is_disabled { "تفعيل الأمر" } else { "تعطيل الأمر" }).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                268, 158, 108, 34, hwnd, 102 as *mut c_void, hinst, std::ptr::null_mut(),
            );
            let reset_btn = CreateWindowExW(
                0, bt_cls.as_ptr(), to_wide("استعادة الافتراضي").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                132, 158, 128, 34, hwnd, 103 as *mut c_void, hinst, std::ptr::null_mut(),
            );
            if !can_reset && !reset_btn.is_null() {
                EnableWindow(reset_btn, 0);
            }
            CreateWindowExW(
                0, bt_cls.as_ptr(), to_wide("إلغاء").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                20, 158, 104, 34, hwnd, 104 as *mut c_void, hinst, std::ptr::null_mut(),
            );

            let mut state = Box::new(EditDlgState {
                done: false,
                res: EditDialogResult::Cancel,
                aliases_hwnd,
                actions_hwnd,
                capture_btn_hwnd,
                capturing: false,
                single_input: false,
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *state as *mut EditDlgState) as isize);
            SetFocus(aliases_hwnd);

            let mut msg: Msg = zeroed();
            while !state.done && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                // التقاط أي زر أو اختصار من الكيبورد مباشرةً (WM_KEYDOWN / WM_SYSKEYDOWN)
                if state.capturing && (msg.message == 0x0100 || msg.message == 0x0104) {
                    if msg.w_param == 0x1B && !is_vk_down(0x11) && !is_vk_down(0x12) && !is_vk_down(0x10) {
                        state.capturing = false;
                        SetWindowTextW(capture_btn_hwnd, to_wide("التقط زر").as_ptr());
                        continue;
                    }
                    if let Some(chord) = format_captured_chord(msg.w_param) {
                        SetWindowTextW(actions_hwnd, to_wide(&chord).as_ptr());
                        state.capturing = false;
                        SetWindowTextW(capture_btn_hwnd, to_wide("التقط زر").as_ptr());
                    }
                    continue;
                }
                if msg.message == 0x0100 && msg.w_param == 0x0D {
                    // Enter = حفظ
                    PostMessageW(hwnd, WM_COMMAND, 101, 0);
                    continue;
                }
                if msg.message == 0x0100 && msg.w_param == 0x1B {
                    // Esc = إلغاء
                    PostMessageW(hwnd, WM_COMMAND, 104, 0);
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = (GetParent, GetDlgItem);
            state.res
        }
    }

    pub fn prompt_text_dialog(title: &str, prompt: &str, initial: &str) -> Option<String> {
        const WS_POPUP: u32 = 0x8000_0000;
        const WS_CAPTION: u32 = 0x00C0_0000;
        const WS_SYSMENU: u32 = 0x0008_0000;
        const WS_CHILD: u32 = 0x4000_0000;
        const WS_VISIBLE: u32 = 0x1000_0000;
        const WS_BORDER: u32 = 0x0080_0000;
        const WS_TABSTOP: u32 = 0x0001_0000;
        const ES_AUTOHSCROLL: u32 = 0x0080;
        const WS_EX_RTLREADING: u32 = 0x0000_2000;
        const WS_EX_LAYOUTRTL: u32 = 0x0040_0000;
        const GWLP_USERDATA: i32 = -21;

        let cls_name = to_wide("MumliCmdEditDlg");
        let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
        let wc = WndClassW {
            style: 0,
            lpfn_wnd_proc: Some(edit_dlg_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: std::ptr::null_mut(),
            h_cursor: std::ptr::null_mut(),
            hbr_background: 6 as *mut c_void,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: cls_name.as_ptr(),
        };
        unsafe {
            let _ = RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0x0000_0008,
                cls_name.as_ptr(),
                to_wide(title).as_ptr(),
                WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                300, 210, 420, 165,
                std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                return None;
            }
            let st_cls = to_wide("STATIC");
            let ed_cls = to_wide("EDIT");
            let bt_cls = to_wide("BUTTON");
            CreateWindowExW(
                WS_EX_RTLREADING, st_cls.as_ptr(), to_wide(prompt).as_ptr(),
                WS_CHILD | WS_VISIBLE,
                18, 12, 368, 22, hwnd, std::ptr::null_mut(), hinst, std::ptr::null_mut(),
            );
            let ed = CreateWindowExW(
                WS_EX_LAYOUTRTL, ed_cls.as_ptr(), to_wide(initial).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
                18, 38, 368, 28, hwnd, 11 as *mut c_void, hinst, std::ptr::null_mut(),
            );
            CreateWindowExW(
                0, bt_cls.as_ptr(), to_wide("بحث").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | 1,
                286, 80, 100, 32, hwnd, 101 as *mut c_void, hinst, std::ptr::null_mut(),
            );
            CreateWindowExW(
                0, bt_cls.as_ptr(), to_wide("مسح").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                174, 80, 100, 32, hwnd, 103 as *mut c_void, hinst, std::ptr::null_mut(),
            );
            CreateWindowExW(
                0, bt_cls.as_ptr(), to_wide("إلغاء").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                18, 80, 100, 32, hwnd, 104 as *mut c_void, hinst, std::ptr::null_mut(),
            );
            let mut state = Box::new(EditDlgState {
                done: false,
                res: EditDialogResult::Cancel,
                aliases_hwnd: ed,
                actions_hwnd: std::ptr::null_mut(),
                capture_btn_hwnd: std::ptr::null_mut(),
                capturing: false,
                single_input: true,
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *state as *mut EditDlgState) as isize);
            SetFocus(ed);
            let mut msg: Msg = zeroed();
            while !state.done && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                if msg.message == 0x0100 && msg.w_param == 0x0D {
                    PostMessageW(hwnd, WM_COMMAND, 101, 0);
                    continue;
                }
                if msg.message == 0x0100 && msg.w_param == 0x1B {
                    PostMessageW(hwnd, WM_COMMAND, 104, 0);
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            match state.res {
                EditDialogResult::Save { aliases, .. } => Some(aliases),
                EditDialogResult::ResetDefault => Some(String::new()),
                _ => None,
            }
        }
    }

    pub fn process_ram_mb() -> u32 {
        unsafe {
            let mut pmc: ProcessMemoryCounters = zeroed();
            pmc.cb = size_of::<ProcessMemoryCounters>() as u32;
            if GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) != 0 {
                (pmc.working_set_size / (1024 * 1024)) as u32
            } else {
                0
            }
        }
    }

    // --------------------- التقاط الميكروفون (waveInOpen) --------------------- //
    pub struct MicCapture {
        stop: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl MicCapture {
        pub fn start(tx: Sender<Vec<f32>>, preferred_mic: &str) -> Result<Self, String> {
            let devs = list_mic_devices();
            let num_devs = devs.len() as u32;
            let chosen_id = if preferred_mic.trim().is_empty() {
                u32::MAX // WAVE_MAPPER
            } else {
                let key = preferred_mic.trim().to_lowercase();
                devs.iter()
                    .position(|d| d.to_lowercase() == key || d.to_lowercase().contains(&key))
                    .map(|i| i as u32)
                    .unwrap_or(u32::MAX)
            };
            crate::storage::log_line(&format!(
                "[mic] بدء الفتح · الأجهزة={} · المختار='{}' (id={})",
                num_devs,
                if preferred_mic.is_empty() { "الافتراضي" } else { preferred_mic },
                chosen_id
            ));
            if num_devs == 0 {
                return Err("لم يُعثر على أي ميكروفون متصل (تأكد من توصيل المايك وإذن ويندوز).".into());
            }
            let stop = Arc::new(AtomicBool::new(false));
            let stop_bg = stop.clone();
            let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
            let handle = std::thread::Builder::new()
                .name("mumli-mic".into())
                .spawn(move || unsafe {
                    run_wave_in(tx, stop_bg, ready_tx, chosen_id);
                })
                .map_err(|e| format!("فشل تشغيل خيط الميكروفون: {}", e))?;
            match ready_rx.recv_timeout(std::time::Duration::from_secs(3)) {
                Ok(Ok(())) => Ok(Self {
                    stop,
                    handle: Some(handle),
                }),
                Ok(Err(e)) => {
                    let _ = handle.join();
                    Err(e)
                }
                Err(_) => {
                    stop.store(true, Ordering::SeqCst);
                    Err("انتهت مهلة فتح الميكروفون — تحقّق من إذن الميكروفون في إعدادات ويندوز.".into())
                }
            }
        }

        pub fn stop(mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    unsafe fn run_wave_in(
        tx: Sender<Vec<f32>>,
        stop: Arc<AtomicBool>,
        ready_tx: Sender<Result<(), String>>,
        device_id: u32,
    ) {
        let candidates: [(u32, u16); 5] = [
            (16_000, 1),
            (48_000, 1),
            (44_100, 1),
            (48_000, 2),
            (44_100, 2),
        ];
        let mut hwi: *mut c_void = std::ptr::null_mut();
        let mut chosen_rate = 16_000u32;
        let mut chosen_ch = 1u16;
        let mut last_err = 0u32;
        let mut opened = false;
        for (rate, ch) in candidates {
            let block_align = ch * 2;
            let fmt = WaveFormatEx {
                w_format_tag: 1, // WAVE_FORMAT_PCM
                n_channels: ch,
                n_samples_per_sec: rate,
                n_avg_bytes_per_sec: rate * block_align as u32,
                n_block_align: block_align,
                w_bits_per_sample: 16,
                cb_size: 0,
            };
            let mut try_hwi: *mut c_void = std::ptr::null_mut();
            let rc = unsafe { waveInOpen(&mut try_hwi, device_id, &fmt, 0, 0, 0) };
            if rc == 0 && !try_hwi.is_null() {
                hwi = try_hwi;
                chosen_rate = rate;
                chosen_ch = ch;
                opened = true;
                crate::storage::log_line(&format!(
                    "[mic] فُتح الميكروفون بنجاح: {}Hz · {}ch PCM16",
                    rate, ch
                ));
                break;
            }
            last_err = rc;
            crate::storage::log_line(&format!(
                "[mic] فشل فتح {}Hz · {}ch: rc={} ({})",
                rate,
                ch,
                rc,
                mm_error_desc(rc)
            ));
            // إذا لم يكن خطأ صيغة فلا داعي لتجربة صيغ أخرى
            if rc != 32 {
                break;
            }
        }
        if !opened {
            let msg = format!(
                "تعذّر فتح الميكروفون (رمز {}): {}",
                last_err,
                mm_error_desc(last_err)
            );
            let _ = ready_tx.send(Err(msg));
            return;
        }
        const BUF_COUNT: usize = 6;
        let samples_per_buf: usize = (chosen_rate as usize / 10).max(160); // 100ms
        let frame_bytes: usize = chosen_ch as usize * 2;
        let bytes_per_buf: usize = samples_per_buf * frame_bytes;
        const WHDR_DONE: u32 = 1;

        let mut raw_bufs: Vec<Vec<u8>> = (0..BUF_COUNT).map(|_| vec![0u8; bytes_per_buf]).collect();
        let mut hdrs: Vec<WaveHdr> = raw_bufs
            .iter_mut()
            .map(|b| WaveHdr {
                lp_data: b.as_mut_ptr(),
                dw_buffer_length: bytes_per_buf as u32,
                dw_bytes_recorded: 0,
                dw_user: 0,
                dw_flags: 0,
                dw_loops: 0,
                lp_next: std::ptr::null_mut(),
                reserved: 0,
            })
            .collect();

        for h in &mut hdrs {
            let p_rc = unsafe { waveInPrepareHeader(hwi, h, size_of::<WaveHdr>() as u32) };
            let a_rc = unsafe { waveInAddBuffer(hwi, h, size_of::<WaveHdr>() as u32) };
            if p_rc != 0 || a_rc != 0 {
                crate::storage::log_line(&format!(
                    "[mic] تحذير تجهيز مخزن: prepare={} add={}",
                    p_rc, a_rc
                ));
            }
        }
        let s_rc = unsafe { waveInStart(hwi) };
        if s_rc != 0 {
            let msg = format!(
                "تعذّر بدء التقاط الصوت (رمز {}): {}",
                s_rc,
                mm_error_desc(s_rc)
            );
            crate::storage::log_line(&format!("[mic] {}", msg));
            unsafe {
                for h in &mut hdrs {
                    waveInUnprepareHeader(hwi, h, size_of::<WaveHdr>() as u32);
                }
                waveInClose(hwi);
            }
            let _ = ready_tx.send(Err(msg));
            return;
        }
        let _ = ready_tx.send(Ok(()));

        let ch_n = chosen_ch as usize;
        let mut logged_first = false;
        let mut logged_voice = false;
        while !stop.load(Ordering::Relaxed) {
            let mut got_any = false;
            for (i, h) in hdrs.iter_mut().enumerate() {
                if (h.dw_flags & WHDR_DONE) != 0 {
                    got_any = true;
                    let nbytes = (h.dw_bytes_recorded as usize).min(bytes_per_buf);
                    if nbytes >= frame_bytes {
                        let mono: Vec<f32> = raw_bufs[i][..nbytes]
                            .chunks_exact(frame_bytes)
                            .map(|frame| {
                                let mut sum = 0.0f32;
                                for c in 0..ch_n {
                                    let v = i16::from_le_bytes([frame[c * 2], frame[c * 2 + 1]]);
                                    sum += v as f32 / 32768.0;
                                }
                                sum / ch_n as f32
                            })
                            .collect();
                        let samples = if chosen_rate == 16_000 {
                            mono
                        } else {
                            crate::audio::resample_linear(&mono, chosen_rate, 16_000)
                        };
                        let peak = samples.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
                        if !logged_first {
                            logged_first = true;
                            crate::storage::log_line(&format!(
                                "[mic] أول حزمة صوت: {} عيّنة (16kHz) · peak={:.4}",
                                samples.len(),
                                peak
                            ));
                        }
                        if !logged_voice && peak > 0.015 {
                            logged_voice = true;
                            crate::storage::log_line(&format!(
                                "[mic] تم التقاط صوت فعلي! peak={:.4}",
                                peak
                            ));
                        }
                        let _ = tx.send(samples);
                    }
                    h.dw_bytes_recorded = 0;
                    h.dw_flags &= !WHDR_DONE;
                    unsafe { waveInAddBuffer(hwi, h, size_of::<WaveHdr>() as u32) };
                }
            }
            if !got_any {
                std::thread::sleep(std::time::Duration::from_millis(12));
            }
        }

        unsafe {
            waveInReset(hwi);
            for h in &mut hdrs {
                waveInUnprepareHeader(hwi, h, size_of::<WaveHdr>() as u32);
            }
            waveInClose(hwi);
        }
        crate::storage::log_line("[mic] تم إغلاق الميكروفون");
    }

    // --------------------- أيقونة الـ tray + الاختصار العام --------------------- //
    #[derive(Debug, Clone, Copy)]
    pub enum TrayEvent {
        Toggle,
        Start,
        Stop,
        Mode(&'static str),
        Lang(&'static str),
        OpenWindow,
        OpenCommands,
        OpenSettings,
        OpenNotes,
        OpenLog,
        ReloadConfig,
        ToggleStartMinimized,
        Quit,
    }

    static TRAY_TX: OnceLock<Mutex<Option<Sender<TrayEvent>>>> = OnceLock::new();
    static TRAY_REC: AtomicBool = AtomicBool::new(false);
    static TRAY_START_MIN: AtomicBool = AtomicBool::new(false);
    static TRAY_MODE: OnceLock<Mutex<&'static str>> = OnceLock::new();
    static TRAY_HOTKEY_REQ: OnceLock<Mutex<String>> = OnceLock::new();

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum TrayVisual {
        Idle,
        Recording,
        Sleeping,
    }

    fn sd_round_rect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
        let qx = (px - cx).abs() - hw + r;
        let qy = (py - cy).abs() - hh + r;
        let out = ((qx.max(0.0)).powi(2) + (qy.max(0.0)).powi(2)).sqrt();
        out + qx.max(qy).min(0.0) - r
    }

    unsafe fn make_icon(state: TrayVisual) -> *mut c_void {
        let w = 32i32;
        let h = 32i32;
        let hdc = unsafe { GetDC(std::ptr::null_mut()) };
        let bmi = BitmapInfoHeader {
            bi_size: size_of::<BitmapInfoHeader>() as u32,
            bi_width: w,
            bi_height: -h,
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbm = unsafe { CreateDIBSection(hdc, &bmi, 0, &mut bits, std::ptr::null_mut(), 0) };
        unsafe { ReleaseDC(std::ptr::null_mut(), hdc) };
        if hbm.is_null() || bits.is_null() {
            return std::ptr::null_mut();
        }
        let (c0, c1) = match state {
            TrayVisual::Idle => ((29.0f32, 78.0f32, 216.0f32), (56.0f32, 189.0f32, 248.0f32)),
            TrayVisual::Recording => ((220.0, 38.0, 38.0), (249.0, 115.0, 22.0)),
            TrayVisual::Sleeping => ((180.0, 83.0, 9.0), (245.0, 158.0, 11.0)),
        };
        let buf = unsafe { std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize) };
        for y in 0..h {
            for x in 0..w {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let d_bg = sd_round_rect(px, py, 16.0, 16.0, 14.5, 14.5, 7.2);
                let cov_bg = (0.5 - d_bg).clamp(0.0, 1.0);
                let t = ((px + py) / 64.0).clamp(0.0, 1.0);
                let mut r = c0.0 + (c1.0 - c0.0) * t;
                let mut g = c0.1 + (c1.1 - c0.1) * t;
                let mut b = c0.2 + (c1.2 - c0.2) * t;

                // رسم الرمز الأبيض المضاد للتعرّج حسب الحالة
                let cov_fg = match state {
                    TrayVisual::Idle => {
                        let d_cap = sd_round_rect(px, py, 16.0, 13.5, 3.6, 5.8, 3.5);
                        let d_l = sd_round_rect(px, py, 9.0, 14.0, 1.3, 4.2, 1.3);
                        let d_r = sd_round_rect(px, py, 23.0, 14.0, 1.3, 4.2, 1.3);
                        let d_stem = sd_round_rect(px, py, 16.0, 22.0, 1.4, 3.0, 1.0);
                        let d_base = sd_round_rect(px, py, 16.0, 24.5, 5.0, 1.4, 1.4);
                        let d_all = d_cap.min(d_l).min(d_r).min(d_stem).min(d_base);
                        (0.5 - d_all).clamp(0.0, 1.0)
                    }
                    TrayVisual::Recording => {
                        let d_dot = ((px - 16.0).powi(2) + (py - 16.0).powi(2)).sqrt() - 5.2;
                        let d_l = sd_round_rect(px, py, 7.6, 16.0, 1.4, 5.0, 1.4);
                        let d_r = sd_round_rect(px, py, 24.4, 16.0, 1.4, 5.0, 1.4);
                        let d_all = d_dot.min(d_l).min(d_r);
                        (0.5 - d_all).clamp(0.0, 1.0)
                    }
                    TrayVisual::Sleeping => {
                        let d_p1 = sd_round_rect(px, py, 12.2, 16.0, 2.2, 6.2, 1.6);
                        let d_p2 = sd_round_rect(px, py, 19.8, 16.0, 2.2, 6.2, 1.6);
                        (0.5 - d_p1.min(d_p2)).clamp(0.0, 1.0)
                    }
                };
                if cov_fg > 0.0 {
                    r = r + (255.0 - r) * cov_fg;
                    g = g + (255.0 - g) * cov_fg;
                    b = b + (255.0 - b) * cov_fg;
                }
                let a = (cov_bg * 255.0).round() as u8;
                let idx = ((y * w + x) * 4) as usize;
                // BGRA premultiplied
                buf[idx] = (b * cov_bg).round() as u8;
                buf[idx + 1] = (g * cov_bg).round() as u8;
                buf[idx + 2] = (r * cov_bg).round() as u8;
                buf[idx + 3] = a;
            }
        }
        let zeros = vec![0u8; (4 * h) as usize];
        let mask = unsafe { CreateBitmap(w, h, 1, 1, zeros.as_ptr() as *const c_void) };
        let ii = IconInfo {
            f_icon: 1,
            x_hotspot: 0,
            y_hotspot: 0,
            hbm_mask: mask,
            hbm_color: hbm,
        };
        let hicon = unsafe { CreateIconIndirect(&ii) };
        unsafe {
            if !mask.is_null() {
                DeleteObject(mask);
            }
            DeleteObject(hbm);
        }
        hicon
    }

    fn emit(ev: TrayEvent) {
        if let Some(m) = TRAY_TX.get()
            && let Ok(g) = m.lock()
            && let Some(tx) = g.as_ref()
        {
            let _ = tx.send(ev);
        }
    }

    unsafe extern "system" fn tray_wndproc(
        hwnd: *mut c_void,
        msg: u32,
        wp: usize,
        lp: isize,
    ) -> isize {
        match msg {
            WM_HOTKEY if wp == HOTKEY_ID as usize => {
                use std::sync::atomic::AtomicU64;
                static LAST_HK_MS: AtomicU64 = AtomicU64::new(0);
                let now_ms = unsafe { GetTickCount64() };
                let prev = LAST_HK_MS.load(Ordering::Relaxed);
                if now_ms.saturating_sub(prev) > 350 {
                    LAST_HK_MS.store(now_ms, Ordering::Relaxed);
                    emit(TrayEvent::Toggle);
                }
                0
            }
            WM_USER_SET_HOTKEY => {
                let spec = TRAY_HOTKEY_REQ
                    .get()
                    .and_then(|m| m.lock().ok())
                    .map(|g| g.clone())
                    .unwrap_or_default();
                unsafe { UnregisterHotKey(hwnd, HOTKEY_ID) };
                let (mods, vk) = parse_hotkey(&spec);
                if vk != 0 {
                    let ok = unsafe { RegisterHotKey(hwnd, HOTKEY_ID, mods, vk) != 0 };
                    eprintln!("[hotkey] {}: {}", spec, if ok { "جاهز ✓" } else { "محجوز ✗" });
                }
                0
            }
            TRAY_CB_MSG => {
                use std::sync::atomic::AtomicU64;
                static LAST_LCLICK_MS: AtomicU64 = AtomicU64::new(0);
                let ev = (lp & 0xFFFF) as u32;
                let now_ms = unsafe { GetTickCount64() };
                if ev == WM_LBUTTONUP {
                    let prev = LAST_LCLICK_MS.load(Ordering::Relaxed);
                    LAST_LCLICK_MS.store(now_ms, Ordering::Relaxed);
                    if now_ms.saturating_sub(prev) > 350 {
                        // إرسال أمر صريح (Start أو Stop) حسب حالة التسجيل اللحظية يمنع الارتداد نهائيًا
                        if TRAY_REC.load(Ordering::Relaxed) {
                            emit(TrayEvent::Stop);
                        } else {
                            emit(TrayEvent::Start);
                        }
                    }
                } else if ev == WM_RBUTTONUP {
                    // تجاهل أي رسالة يمين شبحية تصل مباشرة بعد نقرة يسار (تاتش باد / ويندوز)
                    let prev = LAST_LCLICK_MS.load(Ordering::Relaxed);
                    if now_ms.saturating_sub(prev) > 450 {
                        unsafe { show_tray_menu(hwnd) };
                    }
                }
                0
            }
            0x007B => 0, // WM_CONTEXTMENU — نتحكّم بالقائمة يدويًا عند WM_RBUTTONUP فقط
            WM_COMMAND => {
                let cmd = (wp & 0xFFFF) as u32;
                match cmd {
                    100 => {
                        if TRAY_REC.load(Ordering::Relaxed) {
                            emit(TrayEvent::Stop);
                        } else {
                            emit(TrayEvent::Start);
                        }
                    }
                    101 => emit(TrayEvent::Mode("dictate")),
                    102 => emit(TrayEvent::Mode("command")),
                    103 => emit(TrayEvent::Mode("code")),
                    104 => emit(TrayEvent::Lang("ar")),
                    105 => emit(TrayEvent::Lang("en")),
                    109 => emit(TrayEvent::OpenWindow),
                    110 => emit(TrayEvent::OpenSettings),
                    111 => emit(TrayEvent::OpenNotes),
                    113 => emit(TrayEvent::OpenCommands),
                    114 => emit(TrayEvent::OpenLog),
                    115 => emit(TrayEvent::ReloadConfig),
                    116 => emit(TrayEvent::ToggleStartMinimized),
                    112 => emit(TrayEvent::Quit),
                    _ => {}
                }
                0
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        }
    }

    unsafe fn show_tray_menu(hwnd: *mut c_void) {
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return;
        }
        let rec = TRAY_REC.load(Ordering::Relaxed);
        let cur_mode = TRAY_MODE
            .get()
            .and_then(|m| m.lock().ok())
            .map(|g| *g)
            .unwrap_or("dictate");
        let add = |flags: u32, id: usize, label: &str| {
            let w = to_wide(label);
            unsafe { AppendMenuW(menu, flags, id, w.as_ptr()) };
        };
        add(MF_STRING, 100, if rec { "■ إيقاف الإملاء" } else { "▶ بدء الإملاء" });
        unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null()) };
        add(MF_STRING | if cur_mode == "dictate" { MF_CHECKED } else { 0 }, 101, "وضع: إملاء");
        add(MF_STRING | if cur_mode == "command" { MF_CHECKED } else { 0 }, 102, "وضع: أوامر");
        add(MF_STRING | if cur_mode == "code" { MF_CHECKED } else { 0 }, 103, "وضع: كود");
        unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null()) };
        add(MF_STRING, 104, "اللغة: العربية");
        add(MF_STRING, 105, "اللغة: English");
        unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null()) };
        add(MF_STRING, 109, "فتح النافذة الرئيسية");
        add(MF_STRING, 113, "فتح أوامري المخصّصة (custom.mumli)");
        add(MF_STRING, 110, "فتح الإعدادات (settings.json)");
        add(MF_STRING, 111, "فتح الملاحظات (notes.txt)");
        add(MF_STRING, 114, "فتح سجل التشخيص (mumli.log)");
        unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null()) };
        add(MF_STRING, 115, "🔄 إعادة تحميل الأوامر والإعدادات");
        let smin = TRAY_START_MIN.load(Ordering::Relaxed);
        add(
            MF_STRING | if smin { MF_CHECKED } else { 0 },
            116,
            "بدء مخفيًا في شريط المهام",
        );
        unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null()) };
        add(MF_STRING, 112, "خروج");

        let mut pt = Point { x: 0, y: 0 };
        unsafe {
            GetCursorPos(&mut pt);
            SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(menu, TPM_LEFTBUTTON | TPM_RIGHTBUTTON | TPM_RETURNCMD, pt.x, pt.y, 0, hwnd, std::ptr::null());
            DestroyMenu(menu);
            PostMessageW(hwnd, WM_NULL, 0, 0);
            if cmd != 0 {
                PostMessageW(hwnd, WM_COMMAND, cmd as usize, 0);
            }
        }
    }

    pub fn parse_hotkey(spec: &str) -> (u32, u32) {
        let low = spec.trim().to_ascii_lowercase().replace(' ', "");
        match low.as_str() {
            "off" => (0, 0),
            "f8" => (MOD_NOREPEAT, 0x77),
            "f9" => (MOD_NOREPEAT, 0x78),
            "ctrl+alt+space" => (MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x20),
            "ctrl+shift+space" => (MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, 0x20),
            _ => (MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x4D), // Ctrl+Alt+M
        }
    }

    pub struct TrayHandle {
        hwnd: usize,
    }

    impl TrayHandle {
        pub fn set_recording(&self, on: bool) {
            self.set_visual(if on { TrayVisual::Recording } else { TrayVisual::Idle });
        }

        pub fn set_visual(&self, state: TrayVisual) {
            TRAY_REC.store(state == TrayVisual::Recording, Ordering::Relaxed);
            if self.hwnd == 0 {
                return;
            }
            unsafe {
                let mut nid: NotifyIconDataW = zeroed();
                nid.cb_size = size_of::<NotifyIconDataW>() as u32;
                nid.hwnd = self.hwnd as *mut c_void;
                nid.u_id = 1;
                nid.u_flags = NIF_ICON | NIF_TIP;
                nid.h_icon = make_icon(state);
                let tip = match state {
                    TrayVisual::Recording => "مُملي — ● يستمع الآن",
                    TrayVisual::Sleeping => "مُملي — ⏸ وضع النوم (قل «اصحى»)",
                    TrayVisual::Idle => "مُملي — نقر يسار للبدء/الإيقاف · يمين للقائمة",
                };
                fill_wide(&mut nid.sz_tip, tip);
                Shell_NotifyIconW(NIM_MODIFY, &nid);
                if !nid.h_icon.is_null() {
                    DestroyIcon(nid.h_icon);
                }
            }
        }

        pub fn set_mode(&self, mode: &'static str) {
            if let Some(m) = TRAY_MODE.get()
                && let Ok(mut g) = m.lock()
            {
                *g = mode;
            }
        }

        pub fn set_start_minimized(&self, on: bool) {
            TRAY_START_MIN.store(on, Ordering::Relaxed);
        }

        pub fn notify(&self, title: &str, msg: &str) {
            if self.hwnd == 0 {
                return;
            }
            unsafe {
                let mut nid: NotifyIconDataW = zeroed();
                nid.cb_size = size_of::<NotifyIconDataW>() as u32;
                nid.hwnd = self.hwnd as *mut c_void;
                nid.u_id = 1;
                nid.u_flags = NIF_INFO;
                fill_wide(&mut nid.sz_info_title, title);
                fill_wide(&mut nid.sz_info, msg);
                nid.dw_info_flags = 1;
                Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
        }

        pub fn set_hotkey(&self, spec: &str) {
            let cell = TRAY_HOTKEY_REQ.get_or_init(|| Mutex::new(String::new()));
            if let Ok(mut g) = cell.lock() {
                *g = spec.to_string();
            }
            if self.hwnd != 0 {
                unsafe { PostMessageW(self.hwnd as *mut c_void, WM_USER_SET_HOTKEY, 0, 0) };
            }
        }

        pub fn stop(&self) {
            if self.hwnd == 0 {
                return;
            }
            unsafe {
                let mut nid: NotifyIconDataW = zeroed();
                nid.cb_size = size_of::<NotifyIconDataW>() as u32;
                nid.hwnd = self.hwnd as *mut c_void;
                nid.u_id = 1;
                Shell_NotifyIconW(NIM_DELETE, &nid);
                UnregisterHotKey(self.hwnd as *mut c_void, HOTKEY_ID);
                PostMessageW(self.hwnd as *mut c_void, WM_DESTROY, 0, 0);
            }
        }
    }

    pub fn run_tray_loop(
        tx: Sender<TrayEvent>,
        hotkey: &str,
        initial_mode: &'static str,
        on_ready: impl FnOnce(TrayHandle),
    ) {
        let _ = TRAY_TX.set(Mutex::new(Some(tx)));
        let _ = TRAY_MODE.set(Mutex::new(initial_mode));
        let cls = to_wide("MumliRsTrayClass");
        let title = to_wide("مُملي");
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let wc = WndClassW {
                style: 0,
                lpfn_wnd_proc: Some(tray_wndproc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: std::ptr::null_mut(),
                h_cursor: std::ptr::null_mut(),
                hbr_background: std::ptr::null_mut(),
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: cls.as_ptr(),
            };
            if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                eprintln!("[tray] RegisterClassW فشل");
                return;
            }
            let hwnd = CreateWindowExW(
                0,
                cls.as_ptr(),
                title.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                eprintln!("[tray] CreateWindowExW فشل");
                return;
            }
            let hicon = make_icon(TrayVisual::Idle);
            let mut nid: NotifyIconDataW = zeroed();
            nid.cb_size = size_of::<NotifyIconDataW>() as u32;
            nid.hwnd = hwnd;
            nid.u_id = 1;
            nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.u_callback_message = TRAY_CB_MSG;
            nid.h_icon = hicon;
            fill_wide(&mut nid.sz_tip, "مُملي (Rust) — نقر يسار للبدء/الإيقاف · يمين للقائمة");
            Shell_NotifyIconW(NIM_ADD, &nid);
            if !hicon.is_null() {
                DestroyIcon(hicon);
            }
            let (mods, vk) = parse_hotkey(hotkey);
            if vk != 0 {
                let ok = RegisterHotKey(hwnd, HOTKEY_ID, mods, vk) != 0;
                eprintln!("[hotkey] {}: {}", hotkey, if ok { "جاهز ✓" } else { "محجوز ✗" });
            }
            on_ready(TrayHandle { hwnd: hwnd as usize });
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

#[allow(dead_code)]
#[cfg(not(windows))]
pub fn supported() -> bool {
    false
}
#[allow(dead_code)]
#[cfg(windows)]
pub fn supported() -> bool {
    true
}

#[cfg(not(windows))]
pub fn acquire_mutex(_name: &str) -> Option<usize> {
    Some(0)
}
#[cfg(not(windows))]
pub fn release_mutex(_handle: usize) {}
#[cfg(not(windows))]
pub fn get_foreground() -> usize {
    0
}
#[cfg(not(windows))]
pub fn exists(_hwnd: usize) -> bool {
    false
}
#[cfg(not(windows))]
pub fn get_title(_hwnd: usize) -> String {
    String::new()
}
#[cfg(not(windows))]
pub fn is_own(_hwnd: usize) -> bool {
    false
}
#[cfg(not(windows))]
pub fn is_shell(_hwnd: usize) -> bool {
    false
}
#[cfg(not(windows))]
pub fn restore(_hwnd: usize) -> bool {
    false
}
#[cfg(not(windows))]
pub fn type_text(_text: &str) -> bool {
    false
}
#[cfg(not(windows))]
pub fn send_chord(_keys: &[String]) -> bool {
    false
}
#[cfg(not(windows))]
pub fn backspace_n(_count: usize) -> bool {
    false
}
#[cfg(not(windows))]
pub fn lock_screen() -> bool {
    false
}
#[cfg(not(windows))]
pub fn click(_right: bool, _double: bool) -> bool {
    false
}
#[cfg(not(windows))]
pub fn middle_click() -> bool {
    false
}
#[cfg(not(windows))]
pub fn mouse_hold(_right: bool) -> bool {
    false
}
#[cfg(not(windows))]
pub fn mouse_release(_right: bool) -> bool {
    false
}
#[cfg(not(windows))]
pub fn scroll(_lines: i32) -> bool {
    false
}
#[cfg(not(windows))]
pub fn nudge(_dx: i32, _dy: i32) -> bool {
    false
}
#[cfg(not(windows))]
pub fn set_cursor(_x: i32, _y: i32) -> bool {
    false
}
#[cfg(not(windows))]
pub fn screen_size() -> (i32, i32) {
    (1920, 1080)
}
#[cfg(not(windows))]
pub fn is_hotkey_down(_spec: &str) -> bool {
    false
}
#[cfg(not(windows))]
pub fn is_autostart_enabled() -> bool {
    false
}
#[cfg(not(windows))]
pub fn set_autostart(_enabled: bool) -> bool {
    false
}
#[cfg(not(windows))]
pub fn play_chime(_start: bool) {}
#[cfg(not(windows))]
pub fn shell_open(_target: &str) -> bool {
    false
}
#[cfg(not(windows))]
pub fn focus_existing_window(_class_name: &str) {}
#[cfg(not(windows))]
pub fn clipboard_get_text() -> Option<String> {
    None
}
#[cfg(not(windows))]
pub fn clipboard_set_text(_text: &str) -> bool {
    false
}
#[cfg(not(windows))]
pub fn process_ram_mb() -> u32 {
    0
}
#[cfg(not(windows))]
pub fn mic_device_count() -> u32 {
    0
}
#[cfg(not(windows))]
pub fn list_mic_devices() -> Vec<String> {
    Vec::new()
}
#[cfg(not(windows))]
pub enum EditDialogResult {
    Save { aliases: String, actions: String },
    ToggleDisable,
    ResetDefault,
    Cancel,
}
#[cfg(not(windows))]
pub fn edit_command_dialog(
    _title: &str,
    _initial_aliases: &str,
    _initial_actions: &str,
    _is_disabled: bool,
    _can_reset: bool,
) -> EditDialogResult {
    EditDialogResult::Cancel
}
#[cfg(not(windows))]
pub fn prompt_text_dialog(_title: &str, _prompt: &str, _initial: &str) -> Option<String> {
    None
}
