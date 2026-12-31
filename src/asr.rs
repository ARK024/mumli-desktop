//! غلاف Rust آمن فوق واجهة tinyasr C API (`tinyasr.dll` / `libtinyasr.so`)
//! بدون أي تبعيات خارجية (`LoadLibraryW` على ويندوز، `dlopen` على لينكس/ماك).

use std::ffi::{CStr, CString, c_char, c_float, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Mutex;

use crate::json::Json;

pub const SAMPLE_RATE: u32 = 16_000;

#[repr(C)]
struct TinyAsrModels {
    _private: [u8; 0],
}

#[repr(C)]
struct TinyAsrSession {
    _private: [u8; 0],
}

#[repr(C)]
struct TinyAsrFile {
    _private: [u8; 0],
}

type FnVersion = unsafe extern "C" fn() -> u32;
type FnLoadFile =
    unsafe extern "C" fn(*const c_char, *const c_char, *mut c_char, usize) -> *mut TinyAsrModels;
type FnSetParaFile =
    unsafe extern "C" fn(*mut TinyAsrModels, *const c_char, *mut c_char, usize) -> c_int;
type FnSetThreads = unsafe extern "C" fn(*mut TinyAsrModels, u32);
type FnFree = unsafe extern "C" fn(*mut TinyAsrModels);
type FnLangCount = unsafe extern "C" fn(*const TinyAsrModels) -> u32;
type FnLang = unsafe extern "C" fn(*const TinyAsrModels, u32) -> *const c_char;
type FnSessionNew = unsafe extern "C" fn(
    *const TinyAsrModels,
    *const c_char,
    *const c_char,
    *const c_void,
    u32,
    c_int,
) -> *mut TinyAsrSession;
type FnSessionPush =
    unsafe extern "C" fn(*mut TinyAsrSession, *const c_float, usize) -> *const c_char;
type FnSessionFinish = unsafe extern "C" fn(*mut TinyAsrSession) -> *const c_char;
type FnSessionSetContext = unsafe extern "C" fn(
    *mut TinyAsrSession,
    *const c_char,
    *const c_char,
    *const c_char,
    c_float,
);
type FnSessionFree = unsafe extern "C" fn(*mut TinyAsrSession);
type FnFileNew =
    unsafe extern "C" fn(*const TinyAsrModels, *const c_char, u32) -> *mut TinyAsrFile;
type FnFileSetContext = unsafe extern "C" fn(
    *mut TinyAsrFile,
    *const c_char,
    *const c_char,
    *const c_char,
    c_float,
);
type FnFilePush = unsafe extern "C" fn(*mut TinyAsrFile, *const c_float, usize);
type FnFileFinish = unsafe extern "C" fn(*mut TinyAsrFile);
type FnFileNext = unsafe extern "C" fn(*mut TinyAsrFile) -> *const c_char;
type FnFileFree = unsafe extern "C" fn(*mut TinyAsrFile);

struct LibApi {
    _handle: *mut c_void,
    version: FnVersion,
    load_file: FnLoadFile,
    set_para_file: FnSetParaFile,
    set_threads: FnSetThreads,
    free: FnFree,
    #[allow(dead_code)]
    lang_count: FnLangCount,
    #[allow(dead_code)]
    lang: FnLang,
    session_new: FnSessionNew,
    session_push: FnSessionPush,
    session_finish: FnSessionFinish,
    session_set_context: FnSessionSetContext,
    session_free: FnSessionFree,
    file_new: FnFileNew,
    file_set_context: FnFileSetContext,
    file_push: FnFilePush,
    file_finish: FnFileFinish,
    file_next: FnFileNext,
    file_free: FnFileFree,
}

unsafe impl Send for LibApi {}
unsafe impl Sync for LibApi {}

impl Drop for LibApi {
    fn drop(&mut self) {
        if !self._handle.is_null() {
            unsafe { dynlib::close(self._handle) };
        }
    }
}

#[cfg(windows)]
mod dynlib {
    use std::ffi::{CString, c_char, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }

    pub unsafe fn open(path: &Path) -> Result<*mut c_void, String> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let h = unsafe { LoadLibraryW(wide.as_ptr()) };
        if h.is_null() {
            let code = unsafe { GetLastError() };
            Err(format!("فشل تحميل مكتبة المحرّك (خطأ {}): {}", code, path.display()))
        } else {
            Ok(h)
        }
    }

    pub unsafe fn sym(handle: *mut c_void, name: &str) -> Result<*mut c_void, String> {
        let c = CString::new(name).map_err(|_| "اسم دالة غير صالح".to_string())?;
        let p = unsafe { GetProcAddress(handle, c.as_ptr()) };
        if p.is_null() {
            Err(format!("دالة مفقودة في tinyasr: {}", name))
        } else {
            Ok(p)
        }
    }

    pub unsafe fn close(handle: *mut c_void) {
        unsafe {
            FreeLibrary(handle);
        }
    }
}

#[cfg(unix)]
mod dynlib {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    const RTLD_NOW: c_int = 2;

    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
        fn dlerror() -> *const c_char;
    }

    pub unsafe fn open(path: &Path) -> Result<*mut c_void, String> {
        let c = CString::new(path.as_os_str().as_bytes()).map_err(|_| "مسار غير صالح")?;
        let h = unsafe { dlopen(c.as_ptr(), RTLD_NOW) };
        if h.is_null() {
            let err = unsafe {
                let e = dlerror();
                if e.is_null() {
                    "سبب غير معروف".to_string()
                } else {
                    CStr::from_ptr(e).to_string_lossy().into_owned()
                }
            };
            Err(format!("فشل تحميل {}: {}", path.display(), err))
        } else {
            Ok(h)
        }
    }

    pub unsafe fn sym(handle: *mut c_void, name: &str) -> Result<*mut c_void, String> {
        let c = CString::new(name).map_err(|_| "اسم دالة غير صالح".to_string())?;
        let p = unsafe { dlsym(handle, c.as_ptr()) };
        if p.is_null() {
            Err(format!("دالة مفقودة في tinyasr: {}", name))
        } else {
            Ok(p)
        }
    }

    pub unsafe fn close(handle: *mut c_void) {
        unsafe {
            dlclose(handle);
        }
    }
}

macro_rules! load_sym {
    ($h:expr, $name:expr, $ty:ty) => {
        unsafe { std::mem::transmute::<*mut c_void, $ty>(dynlib::sym($h, $name)?) }
    };
}

impl LibApi {
    fn open(path: &Path) -> Result<Self, String> {
        let h = unsafe { dynlib::open(path)? };
        Ok(Self {
            _handle: h,
            version: load_sym!(h, "tinyasr_version", FnVersion),
            load_file: load_sym!(h, "tinyasr_load_file", FnLoadFile),
            set_para_file: load_sym!(h, "tinyasr_set_para_file", FnSetParaFile),
            set_threads: load_sym!(h, "tinyasr_set_threads", FnSetThreads),
            free: load_sym!(h, "tinyasr_free", FnFree),
            lang_count: load_sym!(h, "tinyasr_lang_count", FnLangCount),
            lang: load_sym!(h, "tinyasr_lang", FnLang),
            session_new: load_sym!(h, "tinyasr_session_new", FnSessionNew),
            session_push: load_sym!(h, "tinyasr_session_push", FnSessionPush),
            session_finish: load_sym!(h, "tinyasr_session_finish", FnSessionFinish),
            session_set_context: load_sym!(h, "tinyasr_session_set_context", FnSessionSetContext),
            session_free: load_sym!(h, "tinyasr_session_free", FnSessionFree),
            file_new: load_sym!(h, "tinyasr_file_new", FnFileNew),
            file_set_context: load_sym!(h, "tinyasr_file_set_context", FnFileSetContext),
            file_push: load_sym!(h, "tinyasr_file_push", FnFilePush),
            file_finish: load_sym!(h, "tinyasr_file_finish", FnFileFinish),
            file_next: load_sym!(h, "tinyasr_file_next", FnFileNext),
            file_free: load_sym!(h, "tinyasr_file_free", FnFileFree),
        })
    }
}

pub fn find_library(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
        return Err(format!("مكتبة المحرّك غير موجودة: {}", p.display()));
    }
    let name = crate::config::lib_name();
    let base = crate::config::base_dir();
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let candidates = [
        base.join(name),
        base.join("engine").join(name),
        base.join("..").join("engine").join(name),
        cwd.join(name),
        cwd.join("engine").join(name),
        cwd.join("..").join("engine").join(name),
    ];
    for c in candidates {
        if c.is_file() {
            return Ok(c);
        }
    }
    Err(format!("لم يتم العثور على مكتبة المحرّك ({}) بجانب البرنامج.", name))
}

pub fn default_beam() -> u32 {
    if let Ok(env_val) = std::env::var("MUMLI_BEAM")
        && let Ok(n) = env_val.trim().parse::<u32>()
    {
        return n.clamp(0, 8);
    }
    1
}

/// اختيار عرض الحزمة الذكي:
/// - `beam=1` في وضع السرعة القصوى `fast` على الأجهزة ≤ 2 نواة بلا قاموس كلمات خاصة
/// - `beam=4` عند الحاجة للدقة أو وجود `hotwords`
pub fn effective_beam(speed: &str, hotwords: Option<&str>) -> u32 {
    if std::env::var("MUMLI_BEAM")
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
    {
        return default_beam();
    }
    let has_hw = normalize_hotwords(hotwords).is_some();
    if has_hw {
        return 4;
    }
    let cores = std::thread::available_parallelism()
        .map(|p| p.get())
        .unwrap_or(2);
    if speed == "fast" && cores <= 2 {
        1
    } else {
        4
    }
}

pub fn resolve_langs(lang: &str, dialect: Option<&str>) -> Option<String> {
    if let Ok(env_val) = std::env::var("MUMLI_LANGS") {
        let e = env_val.trim();
        if !e.is_empty() {
            if matches!(e.to_ascii_lowercase().as_str(), "auto" | "all" | "*") {
                return None;
            }
            return Some(e.to_string());
        }
    }
    if lang == "ar"
        && let Some(d) = dialect
        && d.starts_with("ar")
    {
        return Some(d.to_string());
    }
    Some(lang.to_string())
}

pub fn normalize_hotwords(text: Option<&str>) -> Option<String> {
    let raw = text?;
    let owned: Vec<String> = raw
        .replace('،', "\n")
        .replace(',', "\n")
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if owned.is_empty() {
        None
    } else {
        Some(owned.join("\n"))
    }
}

pub fn merge_hotwords(groups: &[Option<&str>], limit: usize) -> Option<String> {
    let mut seen = Vec::<String>::new();
    let mut out = Vec::<String>::new();
    for g in groups {
        let Some(norm) = normalize_hotwords(*g) else {
            continue;
        };
        for line in norm.lines() {
            let key = line.to_lowercase();
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            out.push(line.to_string());
            if out.len() >= limit {
                return Some(out.join("\n"));
            }
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out.join("\n"))
    }
}

pub struct AsrEvent {
    pub kind: String,
    #[allow(dead_code)]
    pub words: Vec<String>,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct TimedSegment {
    pub start_s: f64,
    pub end_s: f64,
    pub text: String,
}

pub fn format_srt_time(secs: f64) -> String {
    let total_ms = (secs.max(0.0) * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let s = (total_ms / 1000) % 60;
    let m = (total_ms / 60_000) % 60;
    let h = total_ms / 3_600_000;
    format!("{:02}:{:02}:{:02},{:03}", h, m, s, ms)
}

pub fn format_srt(segments: &[TimedSegment]) -> String {
    let mut out = String::new();
    for (idx, seg) in segments.iter().enumerate() {
        let clean = seg.text.trim();
        if clean.is_empty() {
            continue;
        }
        let end = seg.end_s.max(seg.start_s + 0.3);
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            idx + 1,
            format_srt_time(seg.start_s),
            format_srt_time(end),
            clean
        ));
    }
    out
}

pub fn format_vtt(segments: &[TimedSegment]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for seg in segments {
        let clean = seg.text.trim();
        if clean.is_empty() {
            continue;
        }
        let end = seg.end_s.max(seg.start_s + 0.3);
        out.push_str(&format!(
            "{} --> {}\n{}\n\n",
            format_srt_time(seg.start_s).replace(',', "."),
            format_srt_time(end).replace(',', "."),
            clean
        ));
    }
    out
}

fn group_timed_words(words: &[(f64, f64, String)]) -> Vec<TimedSegment> {
    let mut segs: Vec<TimedSegment> = Vec::new();
    let mut cur_words: Vec<String> = Vec::new();
    let mut cur_start = 0.0f64;
    let mut cur_end = 0.0f64;
    for (st, en, txt) in words {
        if txt.is_empty() {
            continue;
        }
        if cur_words.is_empty() {
            cur_start = *st;
            cur_end = *en;
            cur_words.push(txt.clone());
            continue;
        }
        let gap = (*st - cur_end).max(0.0);
        let dur = *en - cur_start;
        let ends_sent = cur_words
            .last()
            .is_some_and(|w| w.ends_with(['.', '؟', '!', '?']));
        if gap >= 0.85 || dur >= 6.5 || cur_words.len() >= 14 || (ends_sent && dur >= 2.0) {
            segs.push(TimedSegment {
                start_s: cur_start,
                end_s: cur_end.max(cur_start + 0.3),
                text: join_words(&cur_words),
            });
            cur_words.clear();
            cur_start = *st;
        }
        cur_end = *en;
        cur_words.push(txt.clone());
    }
    if !cur_words.is_empty() {
        segs.push(TimedSegment {
            start_s: cur_start,
            end_s: cur_end.max(cur_start + 0.3),
            text: join_words(&cur_words),
        });
    }
    segs
}

pub struct Engine {
    api: LibApi,
    handle: *mut TinyAsrModels,
    lock: Mutex<()>,
}

unsafe impl Send for Engine {}
unsafe impl Sync for Engine {}

impl Engine {
    pub fn load(
        asr_path: &Path,
        vad_path: &Path,
        para_path: Option<&Path>,
        lib_path: Option<&Path>,
        threads: u32,
    ) -> Result<Self, String> {
        let lib = find_library(lib_path)?;
        let api = LibApi::open(&lib)?;
        let ver = unsafe { (api.version)() };
        if ver < 8 {
            return Err(format!("إصدار المحرّك قديم ({} < 8).", ver));
        }
        let c_asr = CString::new(asr_path.to_string_lossy().as_bytes())
            .map_err(|_| "مسار نموذج غير صالح")?;
        let c_vad = CString::new(vad_path.to_string_lossy().as_bytes())
            .map_err(|_| "مسار VAD غير صالح")?;
        let mut err = vec![0u8; 1024];
        let handle = unsafe {
            (api.load_file)(
                c_asr.as_ptr(),
                c_vad.as_ptr(),
                err.as_mut_ptr() as *mut c_char,
                err.len(),
            )
        };
        if handle.is_null() {
            let msg = unsafe { CStr::from_ptr(err.as_ptr() as *const c_char) }
                .to_string_lossy()
                .into_owned();
            return Err(format!("فشل تحميل النموذج: {}", msg));
        }
        if let Some(p) = para_path
            && p.is_file()
            && let Ok(c_para) = CString::new(p.to_string_lossy().as_bytes())
        {
            unsafe {
                (api.set_para_file)(
                    handle,
                    c_para.as_ptr(),
                    err.as_mut_ptr() as *mut c_char,
                    err.len(),
                );
            }
        }
        if threads > 0 {
            unsafe { (api.set_threads)(handle, threads) };
        }
        Ok(Self {
            api,
            handle,
            lock: Mutex::new(()),
        })
    }

    #[allow(dead_code)]
    pub fn languages(&self) -> Vec<String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let n = unsafe { (self.api.lang_count)(self.handle) };
        let mut out = Vec::with_capacity(n as usize);
        for i in 0..n {
            let p = unsafe { (self.api.lang)(self.handle, i) };
            if !p.is_null() {
                out.push(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned());
            }
        }
        out
    }

    pub fn transcribe(
        &self,
        pcm: &[f32],
        langs: Option<&str>,
        beam: u32,
        hotwords: Option<&str>,
        on_progress: impl FnMut(f32),
    ) -> Result<String, String> {
        let (text, _segs) = self.transcribe_timed(pcm, langs, beam, hotwords, on_progress)?;
        Ok(text)
    }

    pub fn transcribe_timed(
        &self,
        pcm: &[f32],
        langs: Option<&str>,
        beam: u32,
        hotwords: Option<&str>,
        mut on_progress: impl FnMut(f32),
    ) -> Result<(String, Vec<TimedSegment>), String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let c_langs = langs.and_then(|s| CString::new(s).ok());
        let f = unsafe {
            (self.api.file_new)(
                self.handle,
                c_langs.as_ref().map_or(ptr::null(), |c| c.as_ptr()),
                beam,
            )
        };
        if f.is_null() {
            return Err("فشل إنشاء جلسة تفريغ الملف.".into());
        }
        if let Some(hw) = normalize_hotwords(hotwords)
            && let Ok(c_hw) = CString::new(hw)
        {
            unsafe {
                (self.api.file_set_context)(f, c_hw.as_ptr(), ptr::null(), ptr::null(), 0.0);
            }
        }
        let step = (SAMPLE_RATE as usize) * 5;
        let mut timed_words = Vec::<(f64, f64, String)>::new();
        let total = pcm.len().max(1);
        for i in (0..pcm.len()).step_by(step) {
            let end = (i + step).min(pcm.len());
            unsafe { (self.api.file_push)(f, pcm[i..end].as_ptr(), end - i) };
            self.drain_file_timed(f, &mut timed_words);
            on_progress((end as f32 / total as f32).min(1.0));
        }
        unsafe { (self.api.file_finish)(f) };
        self.drain_file_timed(f, &mut timed_words);
        unsafe { (self.api.file_free)(f) };
        on_progress(1.0);
        let plain: Vec<String> = timed_words.iter().map(|(_, _, w)| w.clone()).collect();
        let segs = group_timed_words(&timed_words);
        Ok((join_words(&plain), segs))
    }

    fn drain_file_timed(&self, f: *mut TinyAsrFile, out: &mut Vec<(f64, f64, String)>) {
        loop {
            let p = unsafe { (self.api.file_next)(f) };
            if p.is_null() {
                return;
            }
            let raw = unsafe { CStr::from_ptr(p) }.to_string_lossy();
            if let Ok(Json::Arr(items)) = Json::parse(&raw) {
                for item in items {
                    if let Some(t) = item.get("text").and_then(Json::as_str) {
                        let st = item.get("start").and_then(Json::as_f64).unwrap_or(0.0);
                        let en = item.get("end").and_then(Json::as_f64).unwrap_or(st);
                        out.push((st, en, t.to_string()));
                    }
                }
            }
        }
    }

    pub fn create_session(
        &self,
        langs: Option<&str>,
        beam: u32,
        low_cpu: i32,
        hotwords: Option<&str>,
    ) -> Result<Session<'_>, String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let c_langs = langs.and_then(|s| CString::new(s).ok());
        let h = unsafe {
            (self.api.session_new)(
                self.handle,
                c_langs.as_ref().map_or(ptr::null(), |c| c.as_ptr()),
                ptr::null(),
                ptr::null(),
                beam,
                low_cpu,
            )
        };
        if h.is_null() {
            return Err("فشل إنشاء جلسة البث.".into());
        }
        let s = Session {
            engine: self,
            handle: h,
        };
        // فكّ القفل قبل استدعاء set_context حتى لا يحدث Self-Deadlock على نفس الخيط!
        drop(_g);
        if let Some(hw) = normalize_hotwords(hotwords) {
            s.set_context(&hw, 0.0);
        }
        Ok(s)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { (self.api.free)(self.handle) };
        }
    }
}

pub struct Session<'a> {
    engine: &'a Engine,
    handle: *mut TinyAsrSession,
}

unsafe impl Send for Session<'_> {}

impl<'a> Session<'a> {
    pub fn set_context(&self, text: &str, score: f32) {
        let _g = self.engine.lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(hw) = normalize_hotwords(Some(text))
            && let Ok(c) = CString::new(hw)
        {
            unsafe {
                (self.engine.api.session_set_context)(
                    self.handle,
                    c.as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    score,
                );
            }
        } else {
            unsafe {
                (self.engine.api.session_set_context)(
                    self.handle,
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    score,
                );
            }
        }
    }

    pub fn push(&self, pcm: &[f32]) -> Vec<AsrEvent> {
        let _g = self.engine.lock.lock().unwrap_or_else(|e| e.into_inner());
        let p = unsafe { (self.engine.api.session_push)(self.handle, pcm.as_ptr(), pcm.len()) };
        parse_events(p)
    }

    pub fn finish(&self) -> Vec<AsrEvent> {
        let _g = self.engine.lock.lock().unwrap_or_else(|e| e.into_inner());
        let p = unsafe { (self.engine.api.session_finish)(self.handle) };
        parse_events(p)
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            let _g = self.engine.lock.lock().unwrap_or_else(|e| e.into_inner());
            unsafe { (self.engine.api.session_free)(self.handle) };
        }
    }
}

fn parse_events(ptr: *const c_char) -> Vec<AsrEvent> {
    if ptr.is_null() {
        return Vec::new();
    }
    let raw = unsafe { CStr::from_ptr(ptr) }.to_string_lossy();
    let Ok(Json::Arr(items)) = Json::parse(&raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ev in items {
        let kind = ev
            .get("type")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string();
        let mut words = Vec::new();
        for field in ["words", "open", "tail"] {
            if let Some(arr) = ev.get(field).and_then(Json::as_arr) {
                for w in arr {
                    if let Some(t) = w.get("text").and_then(Json::as_str) {
                        words.push(t.to_string());
                    }
                }
            }
        }
        let text = join_words(&words);
        out.push(AsrEvent { kind, words, text });
    }
    out
}

pub fn join_words(words: &[String]) -> String {
    const NO_SPACE_BEFORE: &str = "،.؟!؛:…)]}»\"'%-ـ٫,";
    let mut out = String::new();
    for w in words {
        if w.is_empty() {
            continue;
        }
        if out.is_empty() {
            out.push_str(w);
            continue;
        }
        let last = out.chars().last().unwrap_or(' ');
        let first = w.chars().next().unwrap_or(' ');
        if last.is_whitespace() || first.is_whitespace() || NO_SPACE_BEFORE.contains(first) {
            out.push_str(w);
        } else {
            out.push(' ');
            out.push_str(w);
        }
    }
    out
}
