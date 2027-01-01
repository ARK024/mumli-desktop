#![windows_subsystem = "windows"]
#![cfg_attr(not(windows), allow(dead_code))]
//! نقطة الدخول الرئيسية لـ `mumli-rs` (Rust نقي بلا أي تبعيات خارجية):
//! - `mumli --transcribe FILE [--lang ar|en] [--max-seconds N] [--models DIR] [--lib PATH]`
//! - `mumli --selftest [--models DIR] [--lib PATH]`
//! - `mumli` (على ويندوز: أيقونة tray + اختصار عام + إملاء فوري بلا WebView2!)

mod asr;
mod audio;
mod catalog;
mod commands;
mod config;
mod dsp;
mod formatters;
mod grammar;
mod json;
mod mf_audio;
mod mouse_grid;
mod router;
mod spacing;
mod storage;
mod talon_rules;
mod ui;
mod ui_hints;
mod user_commands;
mod win32;

#[cfg(windows)]
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::sync::mpsc;
#[cfg(windows)]
use std::time::Duration;
use std::time::Instant;

use asr::{Engine, effective_beam, resolve_langs};
#[cfg(windows)]
use asr::merge_hotwords;
use config::{LANG_MODELS, SAMPLE_RATE, VERSION, base_dir, default_threads};
#[cfg(windows)]
use config::{Settings, data_dir, default_low_cpu};
#[cfg(windows)]
use router::{Router, RouterSideEffect};

struct Args {
    transcribe: Option<PathBuf>,
    batch: Option<PathBuf>,
    selftest: bool,
    check_mic: bool,
    denoise: bool,
    screenshot_ui: Option<PathBuf>,
    lang: String,
    format: String,
    out: Option<PathBuf>,
    max_seconds: Option<f64>,
    models: PathBuf,
    lib: Option<PathBuf>,
}

fn parse_args() -> Args {
    let mut args = Args {
        transcribe: None,
        batch: None,
        selftest: false,
        check_mic: false,
        denoise: false,
        screenshot_ui: None,
        lang: "ar".into(),
        format: "txt".into(),
        out: None,
        max_seconds: None,
        models: base_dir().join("models"),
        lib: None,
    };
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < raw.len() {
        match raw[i].as_str() {
            "--transcribe" if i + 1 < raw.len() => {
                args.transcribe = Some(PathBuf::from(&raw[i + 1]));
                i += 2;
            }
            "--batch" if i + 1 < raw.len() => {
                args.batch = Some(PathBuf::from(&raw[i + 1]));
                i += 2;
            }
            "--screenshot-ui" if i + 1 < raw.len() => {
                args.screenshot_ui = Some(PathBuf::from(&raw[i + 1]));
                i += 2;
            }
            "--lang" if i + 1 < raw.len() => {
                args.lang = raw[i + 1].clone();
                i += 2;
            }
            "--format" if i + 1 < raw.len() => {
                args.format = raw[i + 1].to_ascii_lowercase();
                i += 2;
            }
            "--out" if i + 1 < raw.len() => {
                args.out = Some(PathBuf::from(&raw[i + 1]));
                i += 2;
            }
            "--max-seconds" if i + 1 < raw.len() => {
                args.max_seconds = raw[i + 1].parse::<f64>().ok();
                i += 2;
            }
            "--models" if i + 1 < raw.len() => {
                args.models = PathBuf::from(&raw[i + 1]);
                i += 2;
            }
            "--lib" if i + 1 < raw.len() => {
                args.lib = Some(PathBuf::from(&raw[i + 1]));
                i += 2;
            }
            "--selftest" => {
                args.selftest = true;
                i += 1;
            }
            "--check-mic" => {
                args.check_mic = true;
                i += 1;
            }
            "--denoise" => {
                args.denoise = true;
                i += 1;
            }
            "--version" | "-V" => {
                println!("mumli {}", VERSION);
                std::process::exit(0);
            }
            "--help" | "-h" => {
                println!(
                    "مُملي للكمبيوتر (Rust) v{}\n\
                     الاستخدام:\n\
                       mumli                                        تشغيل أيقونة شريط المهام والإملاء المباشر\n\
                       mumli --transcribe FILE [--format txt|srt|vtt] [--denoise] [--out FILE]  تفريغ ملف بدون واجهة\n\
                       mumli --batch DIR [--format txt|srt|vtt] [--denoise]  تفريغ كل ملفات الصوت/الفيديو في مجلد\n\
                       mumli --selftest                             فحص ذاتي للمحرّك والأوامر\n\
                       mumli --check-mic                            فحص الميكروفونات ومستوى الصوت\n\
                       mumli --version                              عرض رقم الإصدار",
                    VERSION
                );
                std::process::exit(0);
            }
            _ => i += 1,
        }
    }
    if !args.models.join("ar.tzf").is_file() {
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut candidates = vec![
            base_dir().join("..").join("models"),
            PathBuf::from("models"),
            PathBuf::from("..").join("models"),
        ];
        #[cfg(windows)]
        if let Some(base) = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA")) {
            candidates.push(PathBuf::from(base).join("Mumli").join("models"));
        }
        for alt in candidates {
            if alt.join("ar.tzf").is_file() {
                args.models = alt;
                break;
            }
        }
    }
    args
}

fn load_engine(models: &Path, lib: Option<&Path>, lang: &str) -> Result<Engine, String> {
    let model_file = LANG_MODELS
        .iter()
        .find(|(k, _)| *k == lang)
        .map(|(_, f)| *f)
        .ok_or_else(|| format!("لغة غير مدعومة: {}", lang))?;
    let para = models.join("tinypar.tpar");
    Engine::load(
        &models.join(model_file),
        &models.join("silero_vad.onnx"),
        if para.is_file() { Some(&para) } else { None },
        lib,
        default_threads(),
    )
}

fn run_cli(args: &Args, file: &Path) -> i32 {
    let threads = default_threads();
    let beam = effective_beam("fast", None);
    let langs = resolve_langs(&args.lang, None);
    println!(
        "الملف: {}\nاللغة: {} | خيوط: {} | beam={} | langs={}",
        file.display(),
        args.lang,
        threads,
        beam,
        langs.as_deref().unwrap_or("auto")
    );
    let t0 = Instant::now();
    let mut pcm = match audio::load_audio(file) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("❌ {}", e);
            return 1;
        }
    };
    if let Some(max_s) = args.max_seconds {
        let limit = (max_s.max(0.1) * SAMPLE_RATE as f64) as usize;
        pcm.truncate(limit);
    }
    if args.denoise {
        dsp::denoise_buffer(&mut pcm, SAMPLE_RATE);
    }
    let dur = pcm.len() as f64 / SAMPLE_RATE as f64;
    println!("صوت: {:.1} ثانية | فك الترميز {:.2}s", dur, t0.elapsed().as_secs_f64());

    let eng = match load_engine(&args.models, args.lib.as_deref(), &args.lang) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("❌ {}", e);
            return 1;
        }
    };
    let t1 = Instant::now();
    let (text, segs) = match eng.transcribe_timed(&pcm, langs.as_deref(), beam, None, |_| {}) {
        Ok(res) => res,
        Err(e) => {
            eprintln!("❌ {}", e);
            return 1;
        }
    };
    let took = t1.elapsed().as_secs_f64();
    let formatted = match args.format.as_str() {
        "srt" => asr::format_srt(&segs),
        "vtt" => asr::format_vtt(&segs),
        _ => text.clone(),
    };
    if let Some(ref out_path) = args.out {
        if let Err(e) = std::fs::write(out_path, &formatted) {
            eprintln!("❌ تعذّرت كتابة ملف الإخراج: {}", e);
            return 1;
        }
        println!("✓ حُفظ الناتج ({}) في: {}", args.format, out_path.display());
    }
    println!(
        "({:.2}s) | معامل السرعة {:.2}x (1.00x = الزمن الحقيقي)\n\n{}",
        took,
        took / dur.max(0.001),
        formatted
    );
    if text.trim().is_empty() { 1 } else { 0 }
}

fn run_batch(args: &Args, dir: &Path) -> i32 {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("❌ تعذّر فتح المجلد {}: {}", dir.display(), e);
            return 1;
        }
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| audio::is_media_file(p))
        .collect();
    files.sort();
    if files.is_empty() {
        eprintln!("لا توجد ملفات صوت أو فيديو في: {}", dir.display());
        return 1;
    }
    let eng = match load_engine(&args.models, args.lib.as_deref(), &args.lang) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("❌ {}", e);
            return 1;
        }
    };
    let beam = effective_beam("fast", None);
    let langs = resolve_langs(&args.lang, None);
    let mut ok = 0usize;
    let mut fail = 0usize;
    for (i, path) in files.iter().enumerate() {
        println!("[{}/{}] {}", i + 1, files.len(), path.display());
        let pcm = match audio::load_audio(path) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("  ✗ فشل فك الترميز: {}", e);
                fail += 1;
                continue;
            }
        };
        let t0 = Instant::now();
        match eng.transcribe_timed(&pcm, langs.as_deref(), beam, None, |_| {}) {
            Ok((text, segs)) => {
                let ext = match args.format.as_str() {
                    "srt" => "srt",
                    "vtt" => "vtt",
                    _ => "txt",
                };
                let content = match ext {
                    "srt" => asr::format_srt(&segs),
                    "vtt" => asr::format_vtt(&segs),
                    _ => text.clone(),
                };
                let dest = path.with_extension(ext);
                if let Err(e) = std::fs::write(&dest, &content) {
                    eprintln!("  ✗ فشل الحفظ: {}", e);
                    fail += 1;
                } else {
                    println!(
                        "  ✓ حُفظ {} ({} كلمة في {:.2}s)",
                        dest.display(),
                        text.split_whitespace().count(),
                        t0.elapsed().as_secs_f64()
                    );
                    ok += 1;
                }
            }
            Err(e) => {
                eprintln!("  ✗ فشل التفريغ: {}", e);
                fail += 1;
            }
        }
    }
    println!("النتيجة النهائية: {}✓ · {}✗", ok, fail);
    if fail == 0 { 0 } else { 1 }
}

fn run_selftest(args: &Args) -> i32 {
    let mut lines: Vec<String> = Vec::new();
    let header = format!("[selftest] === بداية الفحص الذاتي (mumli v{}) ===", VERSION);
    println!("{}", header);
    lines.push(header);
    let mut ok = 0u32;
    let mut fail = 0u32;
    let mut report = |pass: bool, name: &str, detail: &str| {
        let line = format!("{} {} — {}", if pass { "✓" } else { "✗" }, name, detail);
        println!("{}", line);
        lines.push(line);
        if pass { ok += 1; } else { fail += 1; }
    };

    let need = ["ar.tzf", "en-ru-uk.tzf", "silero_vad.onnx", "tinypar.tpar"];
    let missing: Vec<&str> = need
        .iter()
        .copied()
        .filter(|n| !args.models.join(n).is_file())
        .collect();
    report(
        missing.is_empty(),
        "الملفات",
        if missing.is_empty() {
            "كل النماذج موجودة"
        } else {
            "بعض النماذج مفقودة"
        },
    );

    let sample = [
        PathBuf::from("tests/sample_ar.wav"),
        base_dir().join("tests/sample_ar.wav"),
        PathBuf::from("tests/sample_ar.mp3"),
        base_dir().join("tests/sample_ar.mp3"),
    ]
    .into_iter()
    .find(|p| p.is_file());
    if let (Some(sample_path), Ok(eng)) = (
        sample.as_ref(),
        load_engine(&args.models, args.lib.as_deref(), "ar"),
    ) {
        match audio::load_audio(sample_path) {
            Ok(pcm) => {
            let dur = pcm.len() as f64 / SAMPLE_RATE as f64;
            let t0 = Instant::now();
            let text = eng
                .transcribe(&pcm, Some("ar"), 1, None, |_| {})
                .unwrap_or_default();
            let dt = t0.elapsed().as_secs_f64();
            let pass = text.starts_with("مرحبا");
            report(
                pass,
                "التفريغ",
                &format!("{:.1}ث في {:.2}ث (RTF {:.2}) | «{}»", dur, dt, dt / dur.max(0.001), text.chars().take(42).collect::<String>()),
            );

            // فحص الإملاء الحيّ المحاكى (مع hotwords عربية للتأكد من عدم حدوث أي deadlock في set_context!)
            let t_live = Instant::now();
            let mut committed = String::new();
            let hw = commands::context_hints("dictate");
            if let Ok(sess) = eng.create_session(Some("ar"), 1, 2, Some(hw)) {
                let step = (SAMPLE_RATE as usize) / 10;
                for chunk in pcm.chunks(step) {
                    for ev in sess.push(chunk) {
                        if ev.kind == "commit" && !ev.text.is_empty() {
                            if !committed.is_empty() { committed.push(' '); }
                            committed.push_str(&ev.text);
                        }
                    }
                }
                for ev in sess.finish() {
                    if ev.kind == "commit" && !ev.text.is_empty() {
                        if !committed.is_empty() { committed.push(' '); }
                        committed.push_str(&ev.text);
                    }
                }
            }
            report(
                committed.contains("مرحبا") && committed.chars().count() >= 40,
                "الإملاء الحي",
                &format!("{:.2}ث | {} حرف | «{}»", t_live.elapsed().as_secs_f64(), committed.chars().count(), committed.chars().take(36).collect::<String>()),
            );

            // فحص فك ترميز MP3 الأصلي على ويندوز عبر Windows Media Foundation (بدون ffmpeg)
            #[cfg(windows)]
            {
                let mp3_opt = [
                    PathBuf::from("tests/sample_ar.mp3"),
                    base_dir().join("tests/sample_ar.mp3"),
                ]
                .into_iter()
                .find(|p| p.is_file());
                if let Some(mp3_path) = mp3_opt {
                    let t_mp3 = Instant::now();
                    match audio::load_audio(&mp3_path) {
                        Ok(mp3_pcm) => {
                            let dur_m = mp3_pcm.len() as f64 / SAMPLE_RATE as f64;
                            report(
                                dur_m > 5.0,
                                "MP3 (Media Foundation)",
                                &format!("{:.1}ث صوت في {:.2}ث بدون ffmpeg", dur_m, t_mp3.elapsed().as_secs_f64()),
                            );
                        }
                        Err(e) => report(false, "MP3 (Media Foundation)", &e),
                    }
                }
            }
            }
            Err(e) => {
                report(false, "التفريغ", &format!("تعذّر فك ترميز العيّنة: {}", e));
            }
        }
    } else {
        report(false, "التفريغ", "تعذّر تحميل المحرّك أو العيّنة");
    }

    let checks = [
        commands::match_cmd("تمام انسخ", "command").is_some(),
        commands::match_cmd("حدد", "command").is_none(),
        commands::match_symbol("يساوي").map(|(_, a)| a) == Some(&["="][..]),
        commands::match_symbol("المبلغ يساوي مئة").is_none(),
        commands::match_meta("إيقاف.", "dictate").map(|m| m.kind) == Some("stop"),
        commands::match_cmd("save", "code").is_some(),
        commands::match_cmd("x = run save", "code").is_none(),
        grammar::match_grammar("حرف باء").map(|g| g.text) == Some("ب".into()),
        formatters::match_inline_fmt("snake, get user id")
            == Some(("snake_case", "get_user_id".into())),
        spacing::reformat_text("مرحبا   بكم ،كيف   حالك ؟", "clean") == "مرحبا بكم، كيف حالك؟",
    ];
    let passed = checks.iter().filter(|&&b| b).count();
    report(
        passed == checks.len(),
        "الأوامر والقواعد",
        &format!("{}/{} مطابقات (شاملة «حرف باء» والتنسيق)", passed, checks.len()),
    );

    let sum = format!("النتيجة: {}✓ · {}✗", ok, fail);
    let verdict = if fail == 0 { "✅ الفحص الذاتي سليم" } else { "❌ الفحص الذاتي فيه فشل" };
    println!("{}", sum);
    println!("{}", verdict);
    lines.push(sum);
    lines.push(verdict.into());
    let report_path = base_dir().join("selftest-report.txt");
    let _ = std::fs::write(&report_path, lines.join("\n") + "\n");
    if fail == 0 { 0 } else { 1 }
}

#[cfg(windows)]
fn calc_rms_level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    ((sum_sq / samples.len() as f32).sqrt() * 8.0).min(1.0)
}

#[cfg(windows)]
fn apply_router_effect(
    eff: RouterSideEffect,
    settings: &mut Settings,
    router: &mut Router,
    tray: &win32::TrayHandle,
    active_mic: &mut Option<win32::MicCapture>,
    overlay_flash_until: &mut Option<Instant>,
) -> bool {
    match eff {
        RouterSideEffect::SetMode(m) => {
            settings.mode = m.into();
            router.mode = m.into();
            tray.set_mode(m);
        }
        RouterSideEffect::SetLang(l) => {
            settings.lang = l.into();
            router.lang = l.into();
        }
        RouterSideEffect::StopDictation => {
            win32::mouse_release(false);
            win32::mouse_release(true);
            if let Some(mic) = active_mic.take() {
                mic.stop();
            }
            tray.set_recording(false);
            if settings.beep {
                win32::play_chime(false);
            }
            return true;
        }
        RouterSideEffect::ShowWindow => ui::win_gdiplus::show_window(),
        RouterSideEffect::HideWindow => ui::win_gdiplus::hide_window(),
        RouterSideEffect::ReloadConfig => {
            *settings = Settings::load();
            router.reload_config(settings);
            let cat = catalog::build_catalog(&router.overrides, &router.user_cmds);
            ui::win_gdiplus::update_state(|u| u.guide_items = cat);
            tray.set_start_minimized(settings.start_minimized);
            tray.notify("مُملي", "✓ أُعيد تحميل الأوامر والإعدادات");
        }
        RouterSideEffect::GridUpdate(gs) => {
            let show = gs.active;
            ui::win_gdiplus::update_state(|u| {
                if show {
                    u.hints.close();
                }
                u.grid = gs;
            });
            ui::win_gdiplus::set_grid_visible(show);
        }
        RouterSideEffect::HintsUpdate(hs) => {
            let show = hs.active;
            ui::win_gdiplus::update_state(|u| {
                if show {
                    u.grid.close();
                }
                u.hints = hs;
            });
            ui::win_gdiplus::set_grid_visible(show);
        }
        RouterSideEffect::Notify(t, m) => {
            let sleeping = router.sleeping;
            tray.set_visual(if sleeping {
                win32::TrayVisual::Sleeping
            } else {
                win32::TrayVisual::Recording
            });
            let flash = if !m.is_empty() {
                format!("{} — {}", t, m)
            } else {
                t.clone()
            };
            if !flash.is_empty() {
                *overlay_flash_until = Some(Instant::now() + Duration::from_secs(2));
                ui::win_gdiplus::update_state(|u| {
                    u.sleeping = sleeping;
                    u.overlay_flash = flash;
                });
            }
            if !t.is_empty() {
                tray.notify(&t, &m);
            }
        }
    }
    false
}

#[cfg(windows)]
fn run_windows_tray(args: Args) -> i32 {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    let Some(mutex) = win32::acquire_mutex("Local\\MumliRsSingleInstance") else {
        win32::focus_existing_window("MumliRsGuiClass");
        return 0;
    };

    let mut settings = Settings::load();
    let ddir = data_dir();
    let log_path = storage::init_log(&ddir);
    storage::log_line(&format!(
        "=== بدء تشغيل مُملي v{} === base={} | data={} | models={} | lib_arg={:?} | mode={} | lang={} | dialect={} | speed={} | hotkey={} | threads={} | mic_devs={}",
        VERSION,
        base_dir().display(),
        ddir.display(),
        args.models.display(),
        args.lib,
        settings.mode,
        settings.lang,
        settings.dialect,
        settings.speed,
        settings.hotkey,
        default_threads(),
        win32::mic_device_count()
    ));
    for name in ["ar.tzf", "en-ru-uk.tzf", "silero_vad.onnx", "tinypar.tpar"] {
        let p = args.models.join(name);
        let sz = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        storage::log_line(&format!("[models] {} exists={} size={}B", name, p.is_file(), sz));
    }
    win32::log_mic_devices();
    storage::log_line(&format!("[log] {}", log_path.display()));

    let (ev_tx, ev_rx) = mpsc::channel::<win32::TrayEvent>();
    let (ready_tx, ready_rx) = mpsc::channel::<win32::TrayHandle>();
    let (ui_tx, ui_rx) = mpsc::channel::<ui::UiAction>();
    let (drop_tx, drop_rx) = mpsc::channel::<PathBuf>();
    let (eng_tx, eng_rx) = mpsc::channel::<(String, Result<Engine, String>)>();

    // 1) فتح النافذة الرسومية فورًا (< 0.05s · ~12MB RAM بلا WebView2!)
    let mut initial_ui = ui::UiState::new(settings.clone());
    initial_ui.engine_ready = false;
    initial_ui.ram_mb = win32::process_ram_mb();
    initial_ui.mics = win32::list_mic_devices();
    initial_ui.autostart = win32::is_autostart_enabled();
    initial_ui.history = storage::load_history(&ddir);
    let init_ov = catalog::CommandOverrides::load(&ddir);
    let init_ucmds = user_commands::parse_user_commands(&settings.user_commands);
    initial_ui.guide_items = catalog::build_catalog(&init_ov, &init_ucmds);
    let start_min = settings.start_minimized;
    std::thread::Builder::new()
        .name("mumli-gui".into())
        .spawn(move || {
            ui::win_gdiplus::run_window_loop(initial_ui, ui_tx, drop_tx, start_min);
        })
        .expect("gui thread");

    // 2) أيقونة شريط المهام + الاختصار العام
    let hotkey = settings.hotkey.clone();
    let initial_mode: &'static str = match settings.mode.as_str() {
        "command" => "command",
        "code" => "code",
        _ => "dictate",
    };
    std::thread::Builder::new()
        .name("mumli-tray".into())
        .spawn(move || {
            win32::run_tray_loop(ev_tx, &hotkey, initial_mode, |h| {
                let _ = ready_tx.send(h);
            });
        })
        .expect("tray thread");

    let tray = match ready_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(t) => t,
        Err(_) => {
            storage::log_line("[tray] انتهت مهلة إنشاء أيقونة شريط المهام");
            ui::win_gdiplus::close_window();
            win32::release_mutex(mutex);
            return 1;
        }
    };

    // 3) تحميل النموذج الفعلي للوضع الحالي في الخلفية حتى لا ينتظر المستخدم فتح النافذة!
    let mut engines: HashMap<String, Arc<Engine>> = HashMap::new();
    let mut loading_langs: HashSet<String> = HashSet::new();
    let mut engine_errors: HashMap<String, String> = HashMap::new();
    let spawn_engine_load = |lang: &str,
                             m_dir: &Path,
                             lib_p: Option<&Path>,
                             tx: &mpsc::Sender<(String, Result<Engine, String>)>,
                             loading: &mut HashSet<String>,
                             errors: &mut HashMap<String, String>| {
        if !loading.insert(lang.to_string()) {
            return;
        }
        errors.remove(lang);
        let m_dir = m_dir.to_path_buf();
        let lib_p = lib_p.map(|p| p.to_path_buf());
        let lang_s = lang.to_string();
        let tx = tx.clone();
        storage::log_line(&format!("[engine] بدء تحميل نموذج '{}'", lang_s));
        std::thread::Builder::new()
            .name(format!("mumli-load-{}", lang_s))
            .spawn(move || {
                let t0 = Instant::now();
                let res = load_engine(&m_dir, lib_p.as_deref(), &lang_s);
                match &res {
                    Ok(_) => storage::log_line(&format!(
                        "[engine] تم تحميل '{}' خلال {:.2}s",
                        lang_s,
                        t0.elapsed().as_secs_f64()
                    )),
                    Err(e) => storage::log_line(&format!(
                        "[engine] فشل تحميل '{}': {}",
                        lang_s, e
                    )),
                }
                let _ = tx.send((lang_s, res));
            })
            .ok();
    };
    let startup_lang = if settings.mode == "code" {
        "en".to_string()
    } else {
        settings.lang.clone()
    };
    spawn_engine_load(
        &startup_lang,
        &args.models,
        args.lib.as_deref(),
        &eng_tx,
        &mut loading_langs,
        &mut engine_errors,
    );

    let mut router = Router::new(&settings, ddir.clone());
    let mut active_mic: Option<win32::MicCapture> = None;
    let mut audio_rx: Option<mpsc::Receiver<Vec<f32>>> = None;
    let mut rec_started: Option<Instant> = None;
    let mut last_stop_at: Option<Instant> = None;
    let mut sleep_paused_secs: u64 = 0;
    let mut sleep_since: Option<Instant> = None;
    let mut target_hwnd: usize = 0;
    let mut file_cancel: Option<Arc<AtomicBool>> = None;
    let mut file_job_seq: u64 = 0;
    let active_file_job = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let mut pending_actions: Vec<ui::UiAction> = Vec::new();
    let mut pending_tray_events: Vec<win32::TrayEvent> = Vec::new();
    let mut dropped_files: Vec<PathBuf> = Vec::new();
    let mut in_batch_queue = false;
    let mut started_via_ptt = false;
    let mut last_ui_sync = Instant::now();
    let mut overlay_flash_until: Option<Instant> = None;
    let mut running = true;

    let refresh_ui_settings = |s: &Settings, toast: Option<&str>| {
        let s_clone = s.clone();
        let t_msg = toast.map(|x| x.to_string());
        ui::win_gdiplus::update_state(move |u| {
            u.settings = s_clone;
            if t_msg.is_some() {
                u.toast = t_msg;
            }
        });
    };

    tray.set_start_minimized(settings.start_minimized);
    if !settings.seen {
        settings.seen = true;
        settings.save_patch();
        tray.notify(
            "مُملي (Rust) جاهز",
            &format!("نقر يسار أو {} لبدء الإملاء", settings.hotkey),
        );
    }

    // حلقة حدث موحّدة (Single-threaded event loop ⇒ يستحيل حدوث Deadlock!)
    while running {
        // استلام أي نموذج اكتمل تحميله في الخلفية
        while let Ok((lang, res)) = eng_rx.try_recv() {
            loading_langs.remove(&lang);
            let live_need = if router.mode == "code" { "en" } else { settings.lang.as_str() };
            match res {
                Ok(eng) => {
                    engine_errors.remove(&lang);
                    engines.insert(lang.clone(), Arc::new(eng));
                    let ram = win32::process_ram_mb();
                    let ready_now = engines.contains_key(live_need);
                    storage::log_line(&format!(
                        "[engine] '{}' جاهز في الذاكرة (RAM={}MB, ready_for_live={})",
                        lang, ram, ready_now
                    ));
                    ui::win_gdiplus::update_state(|u| {
                        u.engine_ready = ready_now;
                        if ready_now {
                            u.engine_error.clear();
                        }
                        u.ram_mb = ram;
                        u.toast = None;
                    });
                }
                Err(e) => {
                    storage::log_line(&format!("[engine] عرض خطأ '{}': {}", lang, e));
                    engine_errors.insert(lang.clone(), e.clone());
                    tray.notify("تعذّر تحميل المحرّك", &e);
                    if lang == live_need || engines.is_empty() {
                        let e_ui = e.clone();
                        ui::win_gdiplus::update_state(|u| {
                            u.engine_ready = false;
                            u.engine_error = e_ui.clone();
                            u.toast = Some(e_ui);
                        });
                    }
                }
            }
        }

        // جمع أحداث الـ tray والواجهة في قائمة موحّدة (شاملة أي أحداث مؤجّلة)
        let mut actions: Vec<ui::UiAction> = std::mem::take(&mut pending_actions);
        while let Ok(a) = ui_rx.try_recv() {
            actions.push(a);
        }
        while let Ok(p) = drop_rx.try_recv() {
            dropped_files.push(p);
        }
        let mut tray_evs: Vec<win32::TrayEvent> = std::mem::take(&mut pending_tray_events);
        while let Ok(ev) = ev_rx.try_recv() {
            tray_evs.push(ev);
        }
        for ev in tray_evs {
            match ev {
                win32::TrayEvent::Toggle => actions.push(ui::UiAction::ToggleRecording),
                win32::TrayEvent::Start => actions.push(ui::UiAction::StartRecording),
                win32::TrayEvent::Stop => actions.push(ui::UiAction::StopRecording),
                win32::TrayEvent::Mode(m) => actions.push(ui::UiAction::SetMode(m)),
                win32::TrayEvent::Lang(l) => actions.push(ui::UiAction::SetLang(l)),
                win32::TrayEvent::OpenWindow => ui::win_gdiplus::show_window(),
                win32::TrayEvent::OpenCommands => actions.push(ui::UiAction::OpenCommandsFile),
                win32::TrayEvent::OpenSettings => actions.push(ui::UiAction::OpenSettingsFile),
                win32::TrayEvent::OpenNotes => actions.push(ui::UiAction::OpenNotesFile),
                win32::TrayEvent::OpenLog => {
                    let p = ddir.join(storage::LOG_FILENAME);
                    win32::shell_open(&p.to_string_lossy());
                }
                win32::TrayEvent::ReloadConfig => {
                    settings = Settings::load();
                    router.reload_config(&settings);
                    tray.set_start_minimized(settings.start_minimized);
                    refresh_ui_settings(&settings, Some("✓ أُعيد تحميل الإعدادات والأوامر"));
                    tray.notify("مُملي", "أُعيد تحميل الإعدادات والأوامر المخصّصة");
                }
                win32::TrayEvent::ToggleStartMinimized => {
                    settings.start_minimized = !settings.start_minimized;
                    settings.save_patch();
                    tray.set_start_minimized(settings.start_minimized);
                    let msg = if settings.start_minimized {
                        "سيبدأ مُملي مخفيًا في شريط المهام"
                    } else {
                        "ستُفتح نافذة مُملي عند التشغيل"
                    };
                    refresh_ui_settings(&settings, Some(msg));
                }
                win32::TrayEvent::Quit => {
                    if let Some(mic) = active_mic.take() {
                        mic.stop();
                    }
                    running = false;
                }
            }
        }

        let mut rec_action_handled = false;
        for act in actions {
            match act {
                ui::UiAction::SwitchTab(tab) => {
                    ui::win_gdiplus::update_state(|u| u.tab = tab);
                }
                ui::UiAction::ToggleTheme => {
                    settings.dark = !settings.dark;
                    settings.save_patch();
                    let d = settings.dark;
                    ui::win_gdiplus::update_state(|u| u.dark = d);
                }
                ui::UiAction::ToggleRecording
                | ui::UiAction::StartRecording
                | ui::UiAction::StopRecording => {
                    if rec_action_handled {
                        storage::log_line("[live] تجاهل أمر بدء/إيقاف مكرّر في نفس الدورة");
                        continue;
                    }
                    rec_action_handled = true;
                    let is_rec = active_mic.is_some();
                    let want_stop = match act {
                        ui::UiAction::StopRecording => true,
                        ui::UiAction::StartRecording => false,
                        _ => is_rec,
                    };
                    if want_stop {
                        if let Some(mic) = active_mic.take() {
                            last_stop_at = Some(Instant::now());
                            audio_rx = None;
                            rec_started = None;
                            router.cancel_pending();
                            tray.set_recording(false);
                            ui::win_gdiplus::set_overlay_visible(false);
                            ui::win_gdiplus::set_grid_visible(false);
                            mic.stop();
                            if settings.beep {
                                win32::play_chime(false);
                            }
                            if !router.typed_text.is_empty() {
                                storage::append_history(&ddir, &router.typed_text);
                            }
                            let hist = storage::load_history(&ddir);
                            let chars = router.typed_chars;
                            storage::log_line(&format!("[live] إيقاف صريح · كُتب {} حرف", chars));
                            ui::win_gdiplus::update_state(|u| {
                                u.recording = false;
                                u.sleeping = false;
                                u.mic_silent_warn = false;
                                u.level = 0.0;
                                u.elapsed_secs = 0;
                                u.partial_text.clear();
                                u.overlay_flash.clear();
                                u.history = hist;
                                u.toast = Some(format!("تم الإيقاف · كُتب {} حرف", chars));
                            });
                            tray.notify("انتهى الإملاء", &format!("كُتب {} حرف", chars));
                        }
                    } else if !is_rec {
                        if last_stop_at.is_some_and(|t| t.elapsed() < Duration::from_millis(650)) {
                            storage::log_line("[live] تجاهل إعادة تشغيل فورية خلال 650ms من الإيقاف");
                            continue;
                        }
                        let need_lang = if router.mode == "code" { "en" } else { settings.lang.as_str() };
                        if !engines.contains_key(need_lang) {
                            let msg = if let Some(err) = engine_errors.get(need_lang) {
                                format!("لا يمكن بدء الإملاء: {}", err)
                            } else {
                                spawn_engine_load(
                                    need_lang,
                                    &args.models,
                                    args.lib.as_deref(),
                                    &eng_tx,
                                    &mut loading_langs,
                                    &mut engine_errors,
                                );
                                format!("جارٍ تحميل نموذج ({}) — انتظر ثوانٍ ثم حاول مرة أخرى", need_lang)
                            };
                            storage::log_line(&format!("[live] رفض البدء: {}", msg));
                            let err_state = engine_errors.contains_key(need_lang);
                            ui::win_gdiplus::update_state(|u| {
                                u.engine_ready = false;
                                if err_state {
                                    u.engine_error = msg.clone();
                                }
                                u.toast = Some(msg.clone());
                            });
                            tray.notify("الإملاء غير جاهز", &msg);
                            continue;
                        }
                        let fg = win32::get_foreground();
                        if fg != 0 && !win32::is_own(fg) && !win32::is_shell(fg) {
                            target_hwnd = fg;
                        }
                        let tgt_title = win32::get_title(target_hwnd);
                        let prof_name = user_commands::detect_profile(&tgt_title)
                            .map(|p| p.name.to_string())
                            .unwrap_or_else(|| "عام".into());
                        router.reset_session();
                        storage::log_line(&format!(
                            "[live] بدء تسجيل: lang={} mode={} target='{}' hwnd={}",
                            need_lang, router.mode, tgt_title, target_hwnd
                        ));
                        let (tx, rx) = mpsc::channel::<Vec<f32>>();
                        match win32::MicCapture::start(tx, &settings.mic) {
                            Ok(mic) => {
                                active_mic = Some(mic);
                                audio_rx = Some(rx);
                                rec_started = Some(Instant::now());
                                sleep_paused_secs = 0;
                                sleep_since = None;
                                started_via_ptt = settings.ptt && win32::is_hotkey_down(&settings.hotkey);
                                tray.set_recording(true);
                                ui::win_gdiplus::set_overlay_visible(true);
                                if settings.beep {
                                    win32::play_chime(true);
                                }
                                ui::win_gdiplus::update_state(|u| {
                                    u.recording = true;
                                    u.sleeping = false;
                                    u.mic_silent_warn = false;
                                    u.engine_error.clear();
                                    u.elapsed_secs = 0;
                                    u.level = 0.0;
                                    u.live_scroll = 0;
                                    u.committed_text.clear();
                                    u.partial_text.clear();
                                    u.overlay_flash.clear();
                                    u.target_title = tgt_title;
                                    u.app_profile = prof_name;
                                    u.toast = None;
                                });
                                tray.notify("بدأ الإملاء", "تكلّم الآن…");
                            }
                            Err(e) => {
                                storage::log_line(&format!("[live] فشل المايك: {}", e));
                                tray.notify("تعذّر فتح المايك", &e);
                                let e_ui = e.clone();
                                ui::win_gdiplus::update_state(|u| {
                                    u.engine_error = e_ui.clone();
                                    u.toast = Some(e_ui);
                                });
                            }
                        }
                    }
                }
                ui::UiAction::CancelRecording => {
                    if let Some(mic) = active_mic.take() {
                        mic.stop();
                    }
                    audio_rx = None;
                    rec_started = None;
                    router.cancel_pending();
                    tray.set_recording(false);
                    ui::win_gdiplus::update_state(|u| {
                        u.recording = false;
                        u.sleeping = false;
                        u.mic_silent_warn = false;
                        u.level = 0.0;
                        u.partial_text.clear();
                        u.overlay_flash.clear();
                        u.toast = Some("تم إلغاء الإملاء".into());
                    });
                    ui::win_gdiplus::set_overlay_visible(false);
                    ui::win_gdiplus::set_grid_visible(false);
                }
                ui::UiAction::CopyLive => {
                    let txt = router.typed_text.clone();
                    if !txt.is_empty() && win32::clipboard_set_text(&txt) {
                        ui::win_gdiplus::update_state(|u| u.toast = Some("✓ تم نسخ النص".into()));
                    }
                }
                ui::UiAction::ReformatLive => {
                    let out = spacing::reformat_text(&router.typed_text, "clean");
                    if !out.is_empty() && win32::clipboard_set_text(&out) {
                        ui::win_gdiplus::update_state(|u| {
                            u.committed_text = out;
                            u.partial_text.clear();
                            u.toast = Some("✓ تم التنسيق والنسخ".into());
                        });
                    }
                }
                ui::UiAction::ClearLive => {
                    router.typed_text.clear();
                    router.typed_chars = 0;
                    ui::win_gdiplus::update_state(|u| {
                        u.committed_text.clear();
                        u.partial_text.clear();
                    });
                }
                ui::UiAction::SaveLiveTxt => {
                    let txt = router.typed_text.clone();
                    if txt.trim().is_empty() {
                        ui::win_gdiplus::update_state(|u| u.toast = Some("لا يوجد نص لحفظه بعد".into()));
                    } else if let Some(dest) = win32::save_text_file_dialog("مُملي-إملاء.txt")
                        && std::fs::write(&dest, &txt).is_ok()
                    {
                        ui::win_gdiplus::update_state(|u| u.toast = Some("✓ تم حفظ الإملاء .txt".into()));
                    }
                }
                ui::UiAction::SetMode(m) => {
                    settings.mode = m.to_string();
                    settings.save_patch();
                    router.mode = m.to_string();
                    router.cancel_pending();
                    tray.set_mode(m);
                    let need = if m == "code" { "en" } else { settings.lang.as_str() };
                    let ready = engines.contains_key(need);
                    if !ready {
                        spawn_engine_load(
                            need,
                            &args.models,
                            args.lib.as_deref(),
                            &eng_tx,
                            &mut loading_langs,
                            &mut engine_errors,
                        );
                    }
                    let err_msg = engine_errors.get(need).cloned().unwrap_or_default();
                    ui::win_gdiplus::update_state(|u| {
                        u.engine_ready = ready;
                        u.engine_error = err_msg;
                    });
                    refresh_ui_settings(
                        &settings,
                        Some(if ready {
                            "تم تغيير الوضع"
                        } else {
                            "جارٍ تحميل نموذج اللغة للوضع الجديد..."
                        }),
                    );
                }
                ui::UiAction::SetLang(l) => {
                    settings.lang = l.to_string();
                    settings.save_patch();
                    router.lang = l.to_string();
                    let ready = engines.contains_key(l);
                    if !ready {
                        spawn_engine_load(
                            l,
                            &args.models,
                            args.lib.as_deref(),
                            &eng_tx,
                            &mut loading_langs,
                            &mut engine_errors,
                        );
                        ui::win_gdiplus::update_state(|u| {
                            u.engine_ready = false;
                            u.engine_error.clear();
                            u.toast = Some("جارٍ تحميل نموذج اللغة...".into());
                        });
                    } else {
                        ui::win_gdiplus::update_state(|u| {
                            u.engine_ready = true;
                            u.engine_error.clear();
                        });
                    }
                    refresh_ui_settings(&settings, None);
                }
                ui::UiAction::SetDialect(d) => {
                    settings.dialect = d.to_string();
                    settings.save_patch();
                    refresh_ui_settings(&settings, Some("تم تحديث اللهجة"));
                }
                ui::UiAction::SetSpeed(sp) => {
                    settings.speed = sp.to_string();
                    settings.save_patch();
                    refresh_ui_settings(&settings, Some("تم تحديث وضع السرعة"));
                }
                ui::UiAction::SetHotkey(hk) => {
                    settings.hotkey = hk.to_string();
                    settings.save_patch();
                    tray.set_hotkey(hk);
                    refresh_ui_settings(&settings, Some("تم تحديث الاختصار العام"));
                }
                ui::UiAction::ToggleBeep => {
                    settings.beep = !settings.beep;
                    settings.save_patch();
                    if settings.beep {
                        win32::play_chime(true);
                    }
                    refresh_ui_settings(&settings, None);
                }
                ui::UiAction::TogglePtt => {
                    settings.ptt = !settings.ptt;
                    settings.save_patch();
                    let msg = if settings.ptt {
                        "وضع الاختصار: اضغط وتكلّم (PTT)"
                    } else {
                        "وضع الاختصار: اضغط للتبديل (بدء/إيقاف)"
                    };
                    refresh_ui_settings(&settings, Some(msg));
                }
                ui::UiAction::ToggleNoiseSuppress => {
                    settings.noise_suppress = !settings.noise_suppress;
                    settings.save_patch();
                    let msg = if settings.noise_suppress {
                        "✓ تم تفعيل إلغاء الضوضاء بالزمن الحقيقي"
                    } else {
                        "تم إيقاف إلغاء الضوضاء"
                    };
                    refresh_ui_settings(&settings, Some(msg));
                }
                ui::UiAction::ToggleAutoCopyFile => {
                    settings.auto_copy_file = !settings.auto_copy_file;
                    settings.save_patch();
                    let msg = if settings.auto_copy_file {
                        "✓ سيتم نسخ نص الملف تلقائيًا بعد التفريغ"
                    } else {
                        "تم إيقاف النسخ التلقائي بعد تفريغ الملف"
                    };
                    refresh_ui_settings(&settings, Some(msg));
                }
                ui::UiAction::ToggleStartMinimized => {
                    settings.start_minimized = !settings.start_minimized;
                    settings.save_patch();
                    tray.set_start_minimized(settings.start_minimized);
                    let msg = if settings.start_minimized {
                        "✓ سيبدأ البرنامج مخفيًا في شريط المهام"
                    } else {
                        "سيبدأ البرنامج بنافذة ظاهرة"
                    };
                    refresh_ui_settings(&settings, Some(msg));
                }
                ui::UiAction::ToggleAutostart => {
                    let want = !win32::is_autostart_enabled();
                    let ok = win32::set_autostart(want);
                    let now = win32::is_autostart_enabled();
                    let msg = if ok && now {
                        "✓ تم تفعيل التشغيل التلقائي مع ويندوز"
                    } else if ok {
                        "تم إلغاء التشغيل التلقائي مع ويندوز"
                    } else {
                        "⚠ تعذّر تعديل إعداد التشغيل التلقائي"
                    };
                    ui::win_gdiplus::update_state(|u| {
                        u.autostart = now;
                        u.toast = Some(msg.into());
                    });
                }
                ui::UiAction::CycleMic => {
                    let mics = win32::list_mic_devices();
                    let next_mic = if mics.is_empty() {
                        String::new()
                    } else if settings.mic.trim().is_empty() {
                        mics[0].clone()
                    } else if let Some(idx) = mics.iter().position(|m| m == &settings.mic) {
                        if idx + 1 < mics.len() {
                            mics[idx + 1].clone()
                        } else {
                            String::new()
                        }
                    } else {
                        String::new()
                    };
                    settings.mic = next_mic.clone();
                    settings.save_patch();
                    let label = if next_mic.is_empty() {
                        "الميكروفون: الافتراضي للنظام".to_string()
                    } else {
                        format!("الميكروفون: {}", next_mic)
                    };
                    ui::win_gdiplus::update_state(move |u| u.mics = mics);
                    refresh_ui_settings(&settings, Some(&label));
                }
                ui::UiAction::CopyHistory(idx) => {
                    let mut picked = String::new();
                    ui::win_gdiplus::update_state(|u| {
                        if let Some((_, txt)) = u.history.get(idx) {
                            picked = txt.clone();
                        }
                    });
                    if !picked.is_empty() && win32::clipboard_set_text(&picked) {
                        ui::win_gdiplus::update_state(|u| u.toast = Some("✓ تم نسخ الإملاء من السجل".into()));
                    }
                }
                ui::UiAction::ClearHistory => {
                    storage::clear_history(&ddir);
                    ui::win_gdiplus::update_state(|u| {
                        u.history.clear();
                        u.history_scroll = 0;
                        u.toast = Some("✓ تم مسح سجل الإملاءات".into());
                    });
                }
                ui::UiAction::ScrollHistory(delta) => {
                    ui::win_gdiplus::update_state(|u| {
                        let max_hs = u.history.len().saturating_sub(2) as i32;
                        u.history_scroll = ((u.history_scroll as i32) + delta).clamp(0, max_hs) as usize;
                    });
                }
                ui::UiAction::OverlayMoved(ox, oy) => {
                    settings.overlay_x = ox;
                    settings.overlay_y = oy;
                    settings.save_patch();
                }
                ui::UiAction::ScrollLive(delta) => {
                    ui::win_gdiplus::update_state(|u| {
                        u.live_scroll = (u.live_scroll + delta).max(0);
                    });
                }
                ui::UiAction::ScrollFile(delta) => {
                    ui::win_gdiplus::update_state(|u| {
                        u.file_scroll = (u.file_scroll + delta).max(0);
                    });
                }
                ui::UiAction::ScrollGuide(delta) => {
                    ui::win_gdiplus::update_state(|u| {
                        u.guide_scroll = (u.guide_scroll + delta).max(0);
                    });
                }
                ui::UiAction::SetGuideCategory(cat) => {
                    ui::win_gdiplus::update_state(|u| {
                        u.guide_category = cat;
                        u.guide_scroll = 0;
                    });
                }
                ui::UiAction::PromptGuideSearch => {
                    let mut cur = String::new();
                    ui::win_gdiplus::update_state(|u| cur = u.guide_query.clone());
                    if let Some(q) = win32::prompt_text_dialog(
                        "بحث في دليل الأوامر",
                        "اكتب كلمة للبحث في اسم الأمر أو عبارته أو اختصاره:",
                        &cur,
                    ) {
                        ui::win_gdiplus::update_state(|u| {
                            u.guide_query = q;
                            u.guide_scroll = 0;
                        });
                    }
                }
                ui::UiAction::ClearGuideSearch => {
                    ui::win_gdiplus::update_state(|u| {
                        u.guide_query.clear();
                        u.guide_scroll = 0;
                    });
                }
                ui::UiAction::AddCustomCommand => {
                    match win32::edit_command_dialog(
                        "إضافة أمر صوتي جديد",
                        "",
                        "@ctrl+c",
                        false,
                        false,
                    ) {
                        win32::EditDialogResult::Save { aliases, actions } => {
                            let al = catalog::parse_alias_list(&aliases);
                            let ac = catalog::parse_action_list(&actions);
                            if !al.is_empty() && !ac.is_empty() {
                                let id = format!("custom:{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0));
                                router.overrides.upsert(catalog::CommandOverride {
                                    id,
                                    label: Some(al[0].clone()),
                                    aliases: al,
                                    actions: ac,
                                    disabled: false,
                                });
                                let _ = router.overrides.save(&ddir);
                                let cat = catalog::build_catalog(&router.overrides, &router.user_cmds);
                                ui::win_gdiplus::update_state(|u| {
                                    u.guide_items = cat;
                                    u.guide_category = "مخصّصة";
                                    u.guide_scroll = 0;
                                    u.toast = Some("✓ أُضيف الأمر الصوتي الجديد وفُعّل فورًا".into());
                                });
                            }
                        }
                        _ => {}
                    }
                }
                ui::UiAction::EditCommandIndex(idx) => {
                    let item_opt = {
                        let mut got = None;
                        ui::win_gdiplus::update_state(|u| {
                            got = u.guide_items.get(idx).cloned();
                        });
                        got
                    };
                    if let Some(it) = item_opt {
                        let init_al = it.aliases.join("، ");
                        let init_ac = it.actions.join(" | ");
                        let can_reset = it.overridden;
                        let title = format!("تعديل أمر: {}", it.label);
                        match win32::edit_command_dialog(
                            &title,
                            &init_al,
                            &init_ac,
                            it.disabled,
                            can_reset,
                        ) {
                            win32::EditDialogResult::Save { aliases, actions } => {
                                let al = catalog::parse_alias_list(&aliases);
                                let ac = catalog::parse_action_list(&actions);
                                if !al.is_empty() && !ac.is_empty() {
                                    router.overrides.upsert(catalog::CommandOverride {
                                        id: it.id.clone(),
                                        label: Some(it.label.clone()),
                                        aliases: al,
                                        actions: ac,
                                        disabled: false,
                                    });
                                    let _ = router.overrides.save(&ddir);
                                    let cat = catalog::build_catalog(&router.overrides, &router.user_cmds);
                                    ui::win_gdiplus::update_state(|u| {
                                        u.guide_items = cat;
                                        u.toast = Some("✓ حُفظ تعديل الأمر وفُعّل فورًا".into());
                                    });
                                }
                            }
                            win32::EditDialogResult::ToggleDisable => {
                                let new_dis = !it.disabled;
                                router.overrides.upsert(catalog::CommandOverride {
                                    id: it.id.clone(),
                                    label: Some(it.label.clone()),
                                    aliases: it.aliases.clone(),
                                    actions: it.actions.clone(),
                                    disabled: new_dis,
                                });
                                let _ = router.overrides.save(&ddir);
                                let cat = catalog::build_catalog(&router.overrides, &router.user_cmds);
                                let msg = if new_dis {
                                    "تم تعطيل الأمر"
                                } else {
                                    "✓ تم تفعيل الأمر"
                                };
                                ui::win_gdiplus::update_state(|u| {
                                    u.guide_items = cat;
                                    u.toast = Some(msg.into());
                                });
                            }
                            win32::EditDialogResult::ResetDefault => {
                                router.overrides.remove(&it.id);
                                let _ = router.overrides.save(&ddir);
                                let cat = catalog::build_catalog(&router.overrides, &router.user_cmds);
                                ui::win_gdiplus::update_state(|u| {
                                    u.guide_items = cat;
                                    u.toast = Some("✓ تمت استعادة الأمر للوضع الافتراضي".into());
                                });
                            }
                            win32::EditDialogResult::Cancel => {}
                        }
                    }
                }
                ui::UiAction::PickFile => {
                    storage::log_line("[file] تم الضغط على اختيار ملف");
                    if let Some(path) = win32::open_audio_file_dialog() {
                        dropped_files.push(path);
                    } else {
                        storage::log_line("[file] أُلغي حوار اختيار الملف");
                    }
                }
                ui::UiAction::CancelFile => {
                    active_file_job.fetch_add(1, Ordering::SeqCst);
                    dropped_files.clear();
                    in_batch_queue = false;
                    if let Some(c) = file_cancel.take() {
                        c.store(true, Ordering::Relaxed);
                    }
                    ui::win_gdiplus::update_state(|u| {
                        u.file_phase = "idle".into();
                        u.file_progress = 0.0;
                        u.file_queue_count = 0;
                        u.file_error.clear();
                        u.toast = Some("تم إلغاء التفريغ".into());
                    });
                }
                ui::UiAction::CopyFile => {
                    let mut txt = String::new();
                    ui::win_gdiplus::update_state(|u| txt = u.file_text.clone());
                    if !txt.is_empty() && win32::clipboard_set_text(&txt) {
                        ui::win_gdiplus::update_state(|u| u.toast = Some("✓ تم نسخ النص".into()));
                    }
                }
                ui::UiAction::ReformatFile => {
                    ui::win_gdiplus::update_state(|u| {
                        u.file_text = spacing::reformat_text(&u.file_text, "clean");
                        u.toast = Some("✓ تم إعادة التنسيق".into());
                    });
                }
                ui::UiAction::SaveFileTxt => {
                    let mut txt = String::new();
                    ui::win_gdiplus::update_state(|u| txt = u.file_text.clone());
                    if !txt.is_empty()
                        && let Some(dest) = win32::save_text_file_dialog("مُملي-نص.txt")
                        && std::fs::write(&dest, &txt).is_ok()
                    {
                        ui::win_gdiplus::update_state(|u| u.toast = Some("✓ تم حفظ الملف .txt".into()));
                    }
                }
                ui::UiAction::SaveFileSrt => {
                    let mut srt = String::new();
                    ui::win_gdiplus::update_state(|u| srt = u.file_srt.clone());
                    if !srt.is_empty()
                        && let Some(dest) = win32::save_text_file_dialog("مُملي-ترجمة.srt")
                        && std::fs::write(&dest, &srt).is_ok()
                    {
                        ui::win_gdiplus::update_state(|u| u.toast = Some("✓ تم حفظ ملف الترجمة .srt".into()));
                    }
                }
                ui::UiAction::SaveFileVtt => {
                    let mut vtt = String::new();
                    ui::win_gdiplus::update_state(|u| vtt = u.file_vtt.clone());
                    if !vtt.is_empty()
                        && let Some(dest) = win32::save_text_file_dialog("مُملي-ترجمة.vtt")
                        && std::fs::write(&dest, &vtt).is_ok()
                    {
                        ui::win_gdiplus::update_state(|u| u.toast = Some("✓ تم حفظ ملف الترجمة .vtt".into()));
                    }
                }
                ui::UiAction::OpenSettingsFile => {
                    let p = ddir.join("settings.json");
                    if !p.exists() {
                        settings.save_patch();
                    }
                    win32::shell_open(&p.to_string_lossy());
                }
                ui::UiAction::OpenCommandsFile => {
                    let cdir = ddir.join("commands");
                    let _ = std::fs::create_dir_all(&cdir);
                    let p = cdir.join("custom.mumli");
                    if !p.exists() {
                        let tpl = "# أوامر مُملي المخصّصة (تُعاد تحميلها تلقائيًا)\n\
                                   # صيغة عامة: العبارة = النص أو @اختصار أو url:... أو app:... أو note:...\n\
                                   # تحيتي = السلام عليكم ورحمة الله وبركاته\n\
                                   # بريدي = name@example.com\n\
                                   # (افتح|شغل) الموقع = url:https://example.com\n\
                                   # [chrome]\n\
                                   # المطور = @ctrl+shift+i\n";
                        let _ = std::fs::write(&p, tpl);
                    }
                    win32::shell_open(&p.to_string_lossy());
                }
                ui::UiAction::OpenNotesFile => {
                    let p = ddir.join(storage::NOTES_FILENAME);
                    if !p.exists() {
                        let _ = std::fs::write(&p, "# ملاحظات مُملي\n");
                    }
                    win32::shell_open(&p.to_string_lossy());
                }
                ui::UiAction::OpenAppFolder => {
                    win32::shell_open(&ddir.to_string_lossy());
                }
                ui::UiAction::RunSelftest => {
                    let code = run_selftest(&args);
                    let msg = if code == 0 {
                        "✓ الفحص الذاتي سليم"
                    } else {
                        "⚠ يوجد خطأ في الفحص الذاتي"
                    };
                    ui::win_gdiplus::update_state(|u| u.toast = Some(msg.into()));
                }
            }
        }

        // تشغيل مهام التفريغ بالتتابع (يدعم طابور سحب وإفلات عدة ملفات دفعة واحدة!)
        let file_busy = file_cancel.is_some();
        if !dropped_files.is_empty() && (!file_busy || dropped_files.len() == 1 && active_file_job.load(Ordering::SeqCst) == 0) {
            if dropped_files.len() > 1 {
                in_batch_queue = true;
            }
            let path = dropped_files.remove(0);
            let remaining = dropped_files.len();
            let batch_mode = in_batch_queue;
            if remaining == 0 {
                in_batch_queue = false;
            }
            if let Some(c) = file_cancel.take() {
                c.store(true, Ordering::Relaxed);
            }
            file_job_seq += 1;
            let my_job = file_job_seq;
            active_file_job.store(my_job, Ordering::SeqCst);
            let job_tracker = active_file_job.clone();
            let cancel = Arc::new(AtomicBool::new(false));
            file_cancel = Some(cancel.clone());
            let fname = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("file")
                .to_string();
            let fsize = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            storage::log_line(&format!(
                "[file] بدء مهمة #{}: path='{}' size={}B lang={} dialect={} speed={} queue={}",
                my_job,
                path.display(),
                fsize,
                settings.lang,
                settings.dialect,
                settings.speed,
                remaining
            ));
            ui::win_gdiplus::update_state(|u| {
                u.tab = ui::Tab::File;
                u.file_phase = "working".into();
                u.file_name = format!("{} (فك الترميز...)", fname);
                u.file_progress = 0.05;
                u.file_queue_count = remaining;
                u.file_scroll = 0;
                u.file_srt.clear();
                u.file_vtt.clear();
                u.file_meta.clear();
                u.file_error.clear();
                u.toast = None;
            });
            let models_dir = args.models.clone();
            let lib_p = args.lib.clone();
            let lang = settings.lang.clone();
            let dialect = settings.dialect.clone();
            let speed = settings.speed.clone();
            let hw = settings.hotwords.clone();
            let auto_copy_file = settings.auto_copy_file;
            let denoise_file = settings.noise_suppress;
            let reused_eng = if active_mic.is_none() {
                engines.get(&lang).cloned()
            } else {
                None
            };
            let path_bg = path.clone();
            std::thread::Builder::new()
                .name("mumli-file-asr".into())
                .spawn(move || {
                    let is_stale = || {
                        cancel.load(Ordering::Relaxed)
                            || job_tracker.load(Ordering::SeqCst) != my_job
                    };
                    let fail_file = |err: String| {
                        storage::log_line(&format!("[file] فشل #{}: {}", my_job, err));
                        if !is_stale() {
                            let e_ui = err.clone();
                            ui::win_gdiplus::update_state(|u| {
                                u.file_phase = "error".into();
                                u.file_progress = 0.0;
                                u.file_error = e_ui.clone();
                                u.toast = Some(e_ui);
                            });
                        }
                    };
                    let t_dec = Instant::now();
                    let mut pcm = match audio::load_audio(&path_bg) {
                        Ok(p) => {
                            storage::log_line(&format!(
                                "[file] فك الترميز نجح #{}: {:.1}s صوت ({} عيّنة) في {:.2}s",
                                my_job,
                                p.len() as f64 / SAMPLE_RATE as f64,
                                p.len(),
                                t_dec.elapsed().as_secs_f64()
                            ));
                            p
                        }
                        Err(e) => {
                            fail_file(e);
                            return;
                        }
                    };
                    if denoise_file {
                        dsp::denoise_buffer(&mut pcm, SAMPLE_RATE);
                    }
                    if is_stale() {
                        return;
                    }
                    let eng_arc = if let Some(e) = reused_eng {
                        e
                    } else {
                        let fn_load = fname.clone();
                        ui::win_gdiplus::update_state(|u| {
                            u.file_name = format!("{} (تحميل النموذج...)", fn_load);
                            u.file_progress = 0.1;
                        });
                        match load_engine(&models_dir, lib_p.as_deref(), &lang) {
                            Ok(e) => Arc::new(e),
                            Err(e) => {
                                fail_file(e);
                                return;
                            }
                        }
                    };
                    if is_stale() {
                        return;
                    }
                    let fn_run = fname.clone();
                    ui::win_gdiplus::update_state(|u| {
                        u.file_name = fn_run;
                        u.file_progress = 0.15;
                    });
                    let langs = resolve_langs(&lang, Some(&dialect));
                    let beam = effective_beam(
                        &speed,
                        if hw.is_empty() { None } else { Some(&hw) },
                    );
                    let t_asr = Instant::now();
                    let res = eng_arc.transcribe_timed(
                        &pcm,
                        langs.as_deref(),
                        beam,
                        if hw.is_empty() { None } else { Some(&hw) },
                        |p| {
                            if !is_stale() {
                                let prog = 0.15 + p * 0.85;
                                ui::win_gdiplus::update_state(|u| u.file_progress = prog);
                            }
                        },
                    );
                    if is_stale() {
                        return;
                    }
                    match res {
                        Ok((text, segs)) => {
                            let srt = asr::format_srt(&segs);
                            let vtt = asr::format_vtt(&segs);
                            let took_s = t_asr.elapsed().as_secs_f64();
                            let dur_s = pcm.len() as f64 / SAMPLE_RATE as f64;
                            let rtf = took_s / dur_s.max(0.001);
                            let wc = text.split_whitespace().count();
                            let meta = format!("{} كلمة · {:.1} ثانية · {:.2}x", wc, dur_s, rtf);
                            if batch_mode && !text.trim().is_empty() {
                                let _ = std::fs::write(path_bg.with_extension("txt"), &text);
                                if !srt.is_empty() {
                                    let _ = std::fs::write(path_bg.with_extension("srt"), &srt);
                                }
                            }
                            storage::log_line(&format!(
                                "[file] اكتمل #{}: {} حرف · {} مقطع في {:.2}s (RTF {:.2}x)",
                                my_job,
                                text.chars().count(),
                                segs.len(),
                                took_s,
                                rtf
                            ));
                            if text.trim().is_empty() {
                                fail_file("لم يُلتقط كلام واضح في الملف — تحقّق من اللغة المختارة ومستوى الصوت.".into());
                            } else {
                                let copied = !batch_mode
                                    && auto_copy_file
                                    && win32::clipboard_set_text(&text);
                                let toast_msg = if batch_mode && remaining > 0 {
                                    "✓ حُفظ TXT+SRT بجانب الملف — جارٍ التالي"
                                } else if batch_mode {
                                    "✓ اكتملت الدفعة وحُفظ TXT+SRT بجانب كل ملف"
                                } else if copied {
                                    "✓ اكتمل التفريغ ونُسخ النص للحافظة"
                                } else {
                                    "✓ اكتمل تفريغ الملف (TXT + SRT + VTT)"
                                };
                                ui::win_gdiplus::update_state(|u| {
                                    u.file_phase = "done".into();
                                    u.file_progress = 1.0;
                                    u.file_error.clear();
                                    u.file_meta = meta;
                                    u.file_text = text;
                                    u.file_srt = srt;
                                    u.file_vtt = vtt;
                                    u.toast = Some(toast_msg.into());
                                });
                            }
                        }
                        Err(e) => fail_file(e),
                    }
                })
                .ok();
        }
        if file_cancel.is_some() {
            let mut finished = false;
            ui::win_gdiplus::update_state(|u| {
                if u.file_phase == "done" || u.file_phase == "error" {
                    finished = true;
                }
            });
            if finished {
                file_cancel = None;
            }
        }

        // معالجة البث الحيّ من الميكروفون
        if let Some(ref rx) = audio_rx {
            let lang = if router.mode == "code" { "en" } else { settings.lang.as_str() };
            let Some(eng) = engines.get(lang).cloned() else {
                let msg = if let Some(err) = engine_errors.get(lang) {
                    err.clone()
                } else {
                    spawn_engine_load(
                        lang,
                        &args.models,
                        args.lib.as_deref(),
                        &eng_tx,
                        &mut loading_langs,
                        &mut engine_errors,
                    );
                    format!("جارٍ تحميل نموذج ({})...", lang)
                };
                if let Some(mic) = active_mic.take() {
                    mic.stop();
                }
                audio_rx = None;
                rec_started = None;
                tray.set_recording(false);
                storage::log_line(&format!("[live] توقف مؤقت لعدم جاهزية '{}': {}", lang, msg));
                ui::win_gdiplus::update_state(|u| {
                    u.recording = false;
                    u.level = 0.0;
                    u.engine_ready = false;
                    u.toast = Some(msg);
                });
                continue;
            };
            {
                let hw_opt = merge_hotwords(
                    &[Some(settings.hotwords.as_str()), Some(commands::context_hints(&router.mode))],
                    128,
                );
                let langs = resolve_langs(lang, Some(&settings.dialect));
                let beam = effective_beam(
                    &settings.speed,
                    if settings.hotwords.is_empty() { None } else { Some(&settings.hotwords) },
                );
                let low_cpu = default_low_cpu(&settings.speed);
                storage::log_line(&format!(
                    "[live] إنشاء جلسة: lang={} langs={:?} beam={} low_cpu={} hw_len={}",
                    lang,
                    langs,
                    beam,
                    low_cpu,
                    hw_opt.as_ref().map(|s| s.len()).unwrap_or(0)
                ));
                match eng.create_session(langs.as_deref(), beam, low_cpu, hw_opt.as_deref()) {
                    Err(e) => {
                        storage::log_line(&format!("[live] فشل إنشاء جلسة البث: {}", e));
                        if let Some(mic) = active_mic.take() {
                            mic.stop();
                        }
                        audio_rx = None;
                        rec_started = None;
                        tray.set_recording(false);
                        let e_ui = e.clone();
                        ui::win_gdiplus::update_state(|u| {
                            u.recording = false;
                            u.level = 0.0;
                            u.engine_error = e_ui.clone();
                            u.toast = Some(e_ui);
                        });
                    }
                    Ok(sess) => {
                        let mut current_mode = router.mode.clone();
                        let mut current_lang = settings.lang.clone();
                        let mut logged_chunk = false;
                        let mut logged_ev = false;
                        let mut heard_any_audio = false;
                        let mut cancelled_live = false;
                        let mut noise_sup = dsp::NoiseSuppressor::new(SAMPLE_RATE);
                        while active_mic.is_some() {
                            if let Ok(mut chunk) = rx.recv_timeout(Duration::from_millis(40)) {
                                if settings.noise_suppress {
                                    noise_sup.process(&mut chunk);
                                }
                                let lvl = calc_rms_level(&chunk);
                                let peak = chunk.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
                                if peak > 0.008 {
                                    heard_any_audio = true;
                                }
                                if !logged_chunk {
                                    logged_chunk = true;
                                    storage::log_line(&format!(
                                        "[live] استُلمت أول حزمة: {} عيّنة rms_level={:.3} peak={:.4}",
                                        chunk.len(),
                                        lvl,
                                        peak
                                    ));
                                }
                                let mut partial_opt: Option<String> = None;
                                for ev in sess.push(&chunk) {
                                    if !logged_ev && !ev.text.is_empty() {
                                        logged_ev = true;
                                        storage::log_line(&format!(
                                            "[live] أول حدث ({}): len={} text='{}'",
                                            ev.kind,
                                            ev.text.chars().count(),
                                            ev.text.chars().take(40).collect::<String>()
                                        ));
                                    }
                                    if ev.kind == "partial" {
                                        partial_opt = Some(ev.text);
                                    } else if ev.kind == "commit" && !ev.text.is_empty() {
                                        let fg = win32::get_foreground();
                                        if target_hwnd != 0
                                            && (fg == 0 || win32::is_own(fg))
                                            && win32::exists(target_hwnd)
                                        {
                                            win32::restore(target_hwnd);
                                        }
                                        let title = win32::get_title(win32::get_foreground());
                                        storage::log_line(&format!(
                                            "[live] commit: len={} target='{}'",
                                            ev.text.chars().count(),
                                            title
                                        ));
                                        if let Some(eff) = router.handle_text(&ev.text, &title)
                                            && apply_router_effect(
                                                eff,
                                                &mut settings,
                                                &mut router,
                                                &tray,
                                                &mut active_mic,
                                                &mut overlay_flash_until,
                                            )
                                        {
                                            break;
                                        }
                                        partial_opt = Some(String::new());
                                    }
                                }
                                let is_sleeping = router.sleeping;
                                if is_sleeping {
                                    if sleep_since.is_none() {
                                        sleep_since = Some(Instant::now());
                                    }
                                } else if let Some(ss) = sleep_since.take() {
                                    sleep_paused_secs += ss.elapsed().as_secs();
                                }
                                let active_pause = sleep_paused_secs
                                    + sleep_since.map(|ss| ss.elapsed().as_secs()).unwrap_or(0);
                                let secs = rec_started
                                    .map(|s| s.elapsed().as_secs().saturating_sub(active_pause))
                                    .unwrap_or(0);
                                let silent_warn = !is_sleeping && secs >= 3 && !heard_any_audio;
                                let committed = router.typed_text.clone();
                                let ram = win32::process_ram_mb();
                                ui::win_gdiplus::update_state(|u| {
                                    u.level = lvl;
                                    u.sleeping = is_sleeping;
                                    u.mic_silent_warn = silent_warn;
                                    u.elapsed_secs = secs;
                                    u.committed_text = committed;
                                    if let Some(p) = partial_opt {
                                        u.partial_text = p;
                                    }
                                    u.ram_mb = ram;
                                    if overlay_flash_until.is_some_and(|t| Instant::now() >= t) {
                                        u.overlay_flash.clear();
                                    }
                                });
                                if overlay_flash_until.is_some_and(|t| Instant::now() >= t) {
                                    overlay_flash_until = None;
                                }
                            }
                            if let Some(eff) = router.tick()
                                && apply_router_effect(
                                    eff,
                                    &mut settings,
                                    &mut router,
                                    &tray,
                                    &mut active_mic,
                                    &mut overlay_flash_until,
                                )
                            {
                                break;
                            }
                            while let Ok(a) = ui_rx.try_recv() {
                                match a {
                                    ui::UiAction::ToggleRecording
                                    | ui::UiAction::StopRecording
                                    | ui::UiAction::CancelRecording => {
                                        let is_cancel = matches!(a, ui::UiAction::CancelRecording);
                                        if is_cancel {
                                            cancelled_live = true;
                                        }
                                        // تحديث فوري للحالة البصرية قبل إغلاق المايك وتصريف المحرّك
                                        last_stop_at = Some(Instant::now());
                                        tray.set_recording(false);
                                        ui::win_gdiplus::set_overlay_visible(false);
                                        ui::win_gdiplus::set_grid_visible(false);
                                        ui::win_gdiplus::update_state(|u| {
                                            u.recording = false;
                                            u.sleeping = false;
                                            u.level = 0.0;
                                        });
                                        if let Some(mic) = active_mic.take() {
                                            mic.stop();
                                        }
                                        if !is_cancel && settings.beep {
                                            win32::play_chime(false);
                                        }
                                        storage::log_line("[live] إيقاف من واجهة البرنامج");
                                        break;
                                    }
                                    ui::UiAction::StartRecording => {
                                        // يعمل بالفعل — تجاهل أمر البدء المكرّر
                                    }
                                    // معالجة فورية للتنقّل والتمرير والثيم أثناء الإملاء المباشر بلا تجميد!
                                    ui::UiAction::SwitchTab(tab) => {
                                        ui::win_gdiplus::update_state(|u| u.tab = tab);
                                    }
                                    ui::UiAction::ToggleTheme => {
                                        settings.dark = !settings.dark;
                                        settings.save_patch();
                                        let dark = settings.dark;
                                        ui::win_gdiplus::update_state(|u| {
                                            u.dark = dark;
                                            u.settings.dark = dark;
                                        });
                                    }
                                    ui::UiAction::ScrollGuide(delta) => {
                                        ui::win_gdiplus::update_state(|u| {
                                            u.guide_scroll = (u.guide_scroll + delta).max(0);
                                        });
                                    }
                                    ui::UiAction::ScrollHistory(delta) => {
                                        ui::win_gdiplus::update_state(|u| {
                                            let max_hs = u.history.len().saturating_sub(2) as i32;
                                            u.history_scroll = ((u.history_scroll as i32) + delta).clamp(0, max_hs) as usize;
                                        });
                                    }
                                    ui::UiAction::ScrollLive(delta) => {
                                        ui::win_gdiplus::update_state(|u| {
                                            u.live_scroll = (u.live_scroll + delta).max(0);
                                        });
                                    }
                                    ui::UiAction::ScrollFile(delta) => {
                                        ui::win_gdiplus::update_state(|u| {
                                            u.file_scroll = (u.file_scroll + delta).max(0);
                                        });
                                    }
                                    ui::UiAction::SetGuideCategory(cat) => {
                                        ui::win_gdiplus::update_state(|u| {
                                            u.guide_category = cat;
                                            u.guide_scroll = 0;
                                        });
                                    }
                                    ui::UiAction::ClearGuideSearch => {
                                        ui::win_gdiplus::update_state(|u| {
                                            u.guide_query.clear();
                                            u.guide_scroll = 0;
                                        });
                                    }
                                    ui::UiAction::OverlayMoved(ox, oy) => {
                                        settings.overlay_x = ox;
                                        settings.overlay_y = oy;
                                        settings.save_patch();
                                    }
                                    ui::UiAction::ToggleNoiseSuppress => {
                                        settings.noise_suppress = !settings.noise_suppress;
                                        settings.save_patch();
                                        let ns = settings.noise_suppress;
                                        ui::win_gdiplus::update_state(|u| {
                                            u.settings.noise_suppress = ns;
                                            u.toast = Some(if ns {
                                                "✓ تم تفعيل إلغاء الضوضاء".into()
                                            } else {
                                                "تم إيقاف إلغاء الضوضاء".into()
                                            });
                                        });
                                    }
                                    ui::UiAction::ToggleBeep => {
                                        settings.beep = !settings.beep;
                                        settings.save_patch();
                                        let bp = settings.beep;
                                        ui::win_gdiplus::update_state(|u| u.settings.beep = bp);
                                    }
                                    ui::UiAction::CopyLive => {
                                        let txt = router.typed_text.clone();
                                        if !txt.is_empty() && win32::clipboard_set_text(&txt) {
                                            ui::win_gdiplus::update_state(|u| u.toast = Some("✓ تم نسخ النص".into()));
                                        }
                                    }
                                    ui::UiAction::ClearLive => {
                                        router.typed_text.clear();
                                        router.typed_chars = 0;
                                        ui::win_gdiplus::update_state(|u| {
                                            u.committed_text.clear();
                                            u.partial_text.clear();
                                        });
                                    }
                                    ui::UiAction::CopyHistory(idx) => {
                                        let mut picked = String::new();
                                        ui::win_gdiplus::update_state(|u| {
                                            if let Some((_, t)) = u.history.get(idx) {
                                                picked = t.clone();
                                            }
                                        });
                                        if !picked.is_empty() && win32::clipboard_set_text(&picked) {
                                            ui::win_gdiplus::update_state(|u| u.toast = Some("✓ تم نسخ الإملاء من السجل".into()));
                                        }
                                    }
                                    ui::UiAction::ClearHistory => {
                                        storage::clear_history(&ddir);
                                        ui::win_gdiplus::update_state(|u| {
                                            u.history.clear();
                                            u.history_scroll = 0;
                                            u.toast = Some("✓ تم مسح سجل الإملاءات".into());
                                        });
                                    }
                                    other => {
                                        pending_actions.push(other);
                                    }
                                }
                            }
                            while let Ok(ev) = ev_rx.try_recv() {
                                match ev {
                                    win32::TrayEvent::Toggle | win32::TrayEvent::Stop => {
                                        last_stop_at = Some(Instant::now());
                                        tray.set_recording(false);
                                        ui::win_gdiplus::set_overlay_visible(false);
                                        ui::win_gdiplus::set_grid_visible(false);
                                        ui::win_gdiplus::update_state(|u| {
                                            u.recording = false;
                                            u.sleeping = false;
                                            u.level = 0.0;
                                        });
                                        if let Some(mic) = active_mic.take() {
                                            mic.stop();
                                        }
                                        if settings.beep {
                                            win32::play_chime(false);
                                        }
                                        storage::log_line("[live] إيقاف من أيقونة شريط المهام/الاختصار");
                                        break;
                                    }
                                    win32::TrayEvent::Start => {
                                        // يعمل بالفعل — تجاهل أمر البدء المكرّر
                                    }
                                    win32::TrayEvent::Mode(m) => {
                                        settings.mode = m.into();
                                        settings.save_patch();
                                        router.mode = m.into();
                                        tray.set_mode(m);
                                    }
                                    win32::TrayEvent::Lang(l) => {
                                        settings.lang = l.into();
                                        settings.save_patch();
                                        router.lang = l.into();
                                    }
                                    win32::TrayEvent::OpenWindow => ui::win_gdiplus::show_window(),
                                    win32::TrayEvent::Quit => {
                                        cancelled_live = true;
                                        if let Some(mic) = active_mic.take() {
                                            mic.stop();
                                        }
                                        running = false;
                                    }
                                    other => {
                                        // عدم تجاهل أحداث القائمة الأخرى أثناء التسجيل الحيّ
                                        pending_tray_events.push(other);
                                    }
                                }
                            }
                            if router.mode != current_mode || settings.lang != current_lang {
                                current_mode = router.mode.clone();
                                current_lang = settings.lang.clone();
                                break;
                            }
                            if started_via_ptt && settings.ptt && !win32::is_hotkey_down(&settings.hotkey) {
                                // في وضع اضغط-وتكلّم (PTT): إيقاف فوري عند رفع اليد عن الاختصار
                                started_via_ptt = false;
                                if let Some(mic) = active_mic.take() {
                                    mic.stop();
                                }
                                tray.set_recording(false);
                                if settings.beep {
                                    win32::play_chime(false);
                                }
                                break;
                            }
                        }
                        // تصريف آخر ما تبقّى من المحرّك قبل إغلاق الجلسة (ما عدا عند الإلغاء أو الإغلاق)
                        let tail = sess.finish();
                        if !cancelled_live {
                            for ev in tail {
                                if ev.kind == "commit" && !ev.text.is_empty() {
                                    router.write_text(&ev.text);
                                }
                            }
                        }
                        if active_mic.is_none() {
                            last_stop_at = Some(Instant::now());
                            win32::mouse_release(false);
                            win32::mouse_release(true);
                            ui::win_gdiplus::set_overlay_visible(false);
                            ui::win_gdiplus::set_grid_visible(false);
                            audio_rx = None;
                            rec_started = None;
                            // تنظيف أي ضغطات مكرّرة أو متأخّرة وصلت أثناء إنهاء الجلسة
                            while let Ok(a) = ui_rx.try_recv() {
                                if !matches!(
                                    a,
                                    ui::UiAction::ToggleRecording
                                        | ui::UiAction::StartRecording
                                        | ui::UiAction::StopRecording
                                ) {
                                    pending_actions.push(a);
                                }
                            }
                            while let Ok(ev) = ev_rx.try_recv() {
                                if !matches!(
                                    ev,
                                    win32::TrayEvent::Toggle
                                        | win32::TrayEvent::Start
                                        | win32::TrayEvent::Stop
                                ) {
                                    pending_tray_events.push(ev);
                                }
                            }
                            if !router.typed_text.is_empty() {
                                storage::append_history(&ddir, &router.typed_text);
                            }
                            let hist = storage::load_history(&ddir);
                            let committed = router.typed_text.clone();
                            let chars = router.typed_chars;
                            storage::log_line(&format!("[live] انتهى الإملاء · كُتب {} حرف", chars));
                            ui::win_gdiplus::update_state(|u| {
                                u.recording = false;
                                u.sleeping = false;
                                u.mic_silent_warn = false;
                                u.level = 0.0;
                                u.elapsed_secs = 0;
                                u.committed_text = committed;
                                u.partial_text.clear();
                                u.overlay_flash.clear();
                                u.history = hist;
                                u.toast = Some(format!("تم الإيقاف · كُتب {} حرف", chars));
                            });
                            tray.notify("انتهى الإملاء", &format!("كُتب {} حرف", chars));
                        }
                    }
                }
            }
        }

        if let Some(eff) = router.tick()
            && let RouterSideEffect::Notify(t, m) = eff
        {
            tray.notify(&t, &m);
        }
        if last_ui_sync.elapsed() >= Duration::from_secs(2) {
            last_ui_sync = Instant::now();
            let ram = win32::process_ram_mb();
            ui::win_gdiplus::update_state(|u| u.ram_mb = ram);
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    if let Some(c) = file_cancel.take() {
        c.store(true, Ordering::Relaxed);
    }
    ui::win_gdiplus::close_window();
    tray.stop();
    win32::release_mutex(mutex);
    0
}

#[cfg(unix)]
fn run_screenshots(out_dir: &Path) -> i32 {
    if let Err(e) = std::fs::create_dir_all(out_dir) {
        eprintln!("❌ {}", e);
        return 1;
    }
    let s = config::Settings::load();
    let mut st = ui::UiState::new(s);
    st.engine_ready = true;
    st.ram_mb = 14;
    st.history = vec![
        ("14:32".into(), "مرحبا بكم في برنامج مُملي للكمبيوتر بنسخة Rust الجديدة".into()),
        ("14:28".into(), "تحديد الكل ثم نسخ ثم لصق في الملف الجديد".into()),
        ("14:20".into(), "ارقام — تم الضغط على زر إرسال في المتصفح".into()),
        ("14:11".into(), "ملاحظة: مراجعة تقرير المشروع صباح الغد".into()),
    ];

    let shots: Vec<(&str, Box<dyn FnOnce(&mut ui::UiState)>)> = vec![
        ("after_live.png", Box::new(|u| { u.tab = ui::Tab::Live; u.dark = true; u.recording = false; })),
        ("after_live_recording.png", Box::new(|u| {
            u.tab = ui::Tab::Live;
            u.dark = true;
            u.recording = true;
            u.elapsed_secs = 27;
            u.level = 0.78;
            u.target_title = "document.docx - Word".into();
            u.app_profile = "مستندات".into();
            u.committed_text = "مرحبا بكم في برنامج مُملي للكمبيوتر. ".into();
            u.partial_text = "النسخة الجديدة مكتوبة بالكامل بلغة Rust، سريعة جدًا وخفيفة على الجهاز.".into();
            u.ram_mb = 98;
        })),
        ("after_live_light.png", Box::new(|u| { u.tab = ui::Tab::Live; u.dark = false; u.recording = false; })),
        ("after_file.png", Box::new(|u| { u.tab = ui::Tab::File; u.dark = true; u.file_phase = "idle".into(); })),
        ("after_file_working.png", Box::new(|u| {
            u.tab = ui::Tab::File;
            u.dark = true;
            u.file_phase = "working".into();
            u.file_name = "meeting_2026.mp3".into();
            u.file_progress = 0.64;
        })),
        ("after_file_error.png", Box::new(|u| {
            u.tab = ui::Tab::File;
            u.dark = true;
            u.file_phase = "error".into();
            u.file_error = "لا يمكن تفريغ ملف .mp3 لأن ffmpeg غير مثبّت. حوّل الملف إلى WAV أو ضع ffmpeg.exe بجانب البرنامج.".into();
        })),
        ("after_file_done.png", Box::new(|u| {
            u.tab = ui::Tab::File;
            u.dark = true;
            u.file_phase = "done".into();
            u.file_name = "lecture_04.mp3".into();
            u.file_meta = "42 كلمة · 182.4 ثانية · 0.03x".into();
            u.file_text = "مرحبا بكم في برنامج مُملي للكمبيوتر بنسخة Rust الجديدة. تم تفريغ هذا الملف مباشرة عبر Windows Media Foundation بدون الحاجة إلى ffmpeg، ويمكنك الآن حفظ النتيجة كملف نصي TXT أو كملف ترجمة SRT بتوقيتات دقيقة.".into();
            u.file_srt = "1\n00:00:00,000 --> 00:00:04,200\nمرحبا بكم في برنامج مُملي".into();
            u.file_vtt = "WEBVTT\n\n00:00:00.000 --> 00:00:04.200\nمرحبا بكم في برنامج مُملي".into();
        })),
        ("after_settings.png", Box::new(|u| { u.tab = ui::Tab::Settings; u.dark = true; })),
        ("after_guide.png", Box::new(|u| { u.tab = ui::Tab::Guide; u.dark = true; })),
    ];

    for (name, setup) in shots {
        setup(&mut st);
        let p = out_dir.join(name);
        if let Err(e) = ui::cairo_backend::render_to_png(&mut st, &p) {
            eprintln!("❌ {}: {}", name, e);
            return 1;
        }
        println!("SAVED {}", p.display());
    }
    // لقطة كبسولة الـ Overlay العائمة (Mini HUD)
    st.recording = true;
    st.sleeping = false;
    st.level = 0.72;
    st.elapsed_secs = 14;
    st.overlay_flash = "✓ تم تنفيذ: نافذة يمين".into();
    let ov_p = out_dir.join("after_overlay.png");
    if let Err(e) = ui::cairo_backend::render_overlay_to_png(&st, &ov_p) {
        eprintln!("❌ after_overlay.png: {}", e);
        return 1;
    }
    println!("SAVED {}", ov_p.display());

    // لقطة شبكة الماوس التفاعلية 3×3 (مُقرّبة على المربع 5)
    st.grid.open(960, 540);
    let _ = st.grid.narrow(5);
    let gr_p = out_dir.join("after_grid.png");
    if let Err(e) = ui::cairo_backend::render_grid_to_png(&st, &gr_p) {
        eprintln!("❌ after_grid.png: {}", e);
        return 1;
    }
    println!("SAVED {}", gr_p.display());

    // لقطة شارات أرقام الأزرار والروابط فوق متصفح/برنامج (UI Hints)
    st.grid.close();
    st.hints.open(1, vec![
        ui_hints::UiHint { num: 1, name: "تبويب جديد".into(), x: 760, y: 16, w: 120, h: 32, kind: "tab" },
        ui_hints::UiHint { num: 2, name: "بحث".into(), x: 220, y: 14, w: 460, h: 34, kind: "edit" },
        ui_hints::UiHint { num: 3, name: "رجوع".into(), x: 896, y: 16, w: 48, h: 32, kind: "btn" },
        ui_hints::UiHint { num: 4, name: "تسجيل الدخول".into(), x: 40, y: 120, w: 150, h: 40, kind: "btn" },
        ui_hints::UiHint { num: 5, name: "المقالات التقنية".into(), x: 580, y: 160, w: 220, h: 36, kind: "link" },
        ui_hints::UiHint { num: 6, name: "إرسال".into(), x: 340, y: 260, w: 120, h: 40, kind: "btn" },
    ]);
    let hi_p = out_dir.join("after_hints.png");
    if let Err(e) = ui::cairo_backend::render_hints_to_png(&st, &hi_p) {
        eprintln!("❌ after_hints.png: {}", e);
        return 1;
    }
    println!("SAVED {}", hi_p.display());
    0
}

fn classify_mic_peak(peak: f32) -> &'static str {
    if peak < 0.008 {
        "مكتوم أو صامت تمامًا"
    } else if peak < 0.05 {
        "ضعيف جدًا — قرّب الميكروفون أو ارفع مستوى الكسب"
    } else if peak > 0.95 {
        "مرتفع جدًا (تشبّع محتمل)"
    } else {
        "سليم ومناسب للإملاء"
    }
}

fn run_check_mic() -> i32 {
    println!("[check-mic] === فحص الميكروفونات (mumli v{}) ===", VERSION);
    #[cfg(not(windows))]
    {
        println!("فحص التقاط الميكروفون المباشر متاح على ويندوز عبر winmm.");
        println!("الأجهزة المكتشفة: {}", win32::mic_device_count());
        0
    }
    #[cfg(windows)]
    {
        let settings = Settings::load();
        let mics = win32::list_mic_devices();
        println!("عدد أجهزة الإدخال: {}", mics.len());
        for (i, m) in mics.iter().enumerate() {
            println!("  [{}] {}", i, m);
        }
        if mics.is_empty() {
            eprintln!("❌ لم يُكتشف أي ميكروفون.");
            return 1;
        }
        let target = if settings.mic.trim().is_empty() {
            "الافتراضي للنظام"
        } else {
            settings.mic.trim()
        };
        println!("جارٍ اختبار الالتقاط من «{}» لمدة ثانيتين — تحدّث الآن...", target);
        let (tx, rx) = mpsc::channel::<Vec<f32>>();
        let mic = match win32::MicCapture::start(tx, &settings.mic) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("❌ تعذّر فتح الميكروفون: {}", e);
                return 1;
            }
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut total_samples: usize = 0;
        let mut peak: f32 = 0.0;
        let mut sum_sq: f64 = 0.0;
        while Instant::now() < deadline {
            if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(80)) {
                total_samples += chunk.len();
                for &x in &chunk {
                    let a = x.abs();
                    if a > peak {
                        peak = a;
                    }
                    sum_sq += (x as f64) * (x as f64);
                }
            }
        }
        mic.stop();
        let rms = if total_samples > 0 {
            (sum_sq / total_samples as f64).sqrt() as f32
        } else {
            0.0
        };
        println!(
            "العيّنات: {} | الذروة (peak): {:.4} | المتوسط (RMS): {:.4} | التقييم: {}",
            total_samples,
            peak,
            rms,
            classify_mic_peak(peak)
        );
        if total_samples == 0 || peak < 0.008 { 2 } else { 0 }
    }
}

fn main() {
    let args = parse_args();
    let code = if let Some(ref dir) = args.screenshot_ui {
        #[cfg(unix)]
        {
            run_screenshots(dir)
        }
        #[cfg(not(unix))]
        {
            let _ = dir;
            eprintln!("--screenshot-ui مدعوم على لينكس عبر PangoCairo.");
            1
        }
    } else if args.selftest {
        run_selftest(&args)
    } else if args.check_mic {
        run_check_mic()
    } else if let Some(ref dir) = args.batch {
        run_batch(&args, dir)
    } else if let Some(ref file) = args.transcribe {
        run_cli(&args, file)
    } else {
        #[cfg(windows)]
        {
            run_windows_tray(args)
        }
        #[cfg(not(windows))]
        {
            eprintln!("واجهة شريط المهام تعمل على ويندوز فقط — استخدم --selftest أو --transcribe FILE أو --screenshot-ui DIR على لينكس.");
            0
        }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_arabic_commands_and_letters() {
        assert_eq!(commands::normalize("أُحبُّ التّفّاحَ!"), "احب التفاح");
        assert!(commands::match_cmd("تمام انسخ", "command").is_some());
        assert!(commands::match_cmd("حدد", "command").is_none());
        assert_eq!(commands::match_cmd("pound", "code").map(|(_, a)| a), Some(&["£"][..]));
        assert_eq!(commands::match_cmd("hash", "code").map(|(_, a)| a), Some(&["#"][..]));
        assert_eq!(commands::match_symbol("آت").map(|(_, a)| a), Some(&["@"][..]));
        for letter in [
            "باء", "تاء", "ثاء", "حاء", "خاء", "راء", "طاء", "ظاء", "فاء", "هاء", "ياء", "ميم",
        ] {
            assert!(
                grammar::match_grammar(&format!("حرف {}", letter)).is_some(),
                "failed for {}",
                letter
            );
        }
    }

    #[test]
    fn test_grammar_chains_and_formatters() {
        let ch = grammar::resolve_chain("امسح كلمتين ثم انزل 3 سطور").unwrap();
        assert_eq!(ch.len(), 2);
        assert_eq!(ch[0].count, 2);
        assert_eq!(ch[1].count, 3);
        assert!(grammar::resolve_chain("ذهبت إلى البيت ثم رجعت").is_none());
        assert_eq!(
            formatters::match_inline_fmt("snake, get user id"),
            Some(("snake_case", "get_user_id".into()))
        );
        assert_eq!(
            formatters::apply("CONSTANT_CASE", "api base url"),
            "API_BASE_URL"
        );
    }

    #[test]
    fn test_spacing_and_rules() {
        let mut sp = spacing::SmartSpacer::default();
        assert_eq!(sp.format_chunk("مرحبا"), "مرحبا");
        assert_eq!(sp.format_chunk("بكم"), " بكم");
        assert_eq!(sp.format_chunk("."), ".");
        assert_eq!(
            spacing::reformat_text("مرحبا   بكم ،كيف   حالك ؟", "clean"),
            "مرحبا بكم، كيف حالك؟"
        );
        assert_eq!(
            spacing::reformat_text("راجع https://example.com/a.b و main.py و v1.2.3", "clean"),
            "راجع https://example.com/a.b و main.py و v1.2.3"
        );
        let rules = talon_rules::parse_rule_text(
            "موقعي = الساعه 10:30\nتحية = Hello\\, world!, @enter",
            "test.mumli",
            &std::collections::HashMap::new(),
        );
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].actions, vec!["الساعه 10:30"]);
        assert_eq!(rules[1].actions, vec!["Hello, world!", "@enter"]);
        assert!(user_commands::detect_profile("Barcode Scanner").is_none());
        assert_eq!(
            user_commands::detect_profile("main.py - Visual Studio Code").map(|p| p.name),
            Some("برمجة")
        );
    }

    #[test]
    fn test_bilingual_talon_commands_and_profiles() {
        assert_eq!(commands::match_cmd("slap", "command").map(|(_, a)| a), Some(&["@enter"][..]));
        assert_eq!(commands::match_cmd("chuck word", "command").map(|(_, a)| a), Some(&["@ctrl+backspace"][..]));
        assert_eq!(commands::match_cmd("snap right", "command").map(|(_, a)| a), Some(&["@win+right"][..]));
        assert_eq!(commands::match_cmd("نافذة يسار", "command").map(|(_, a)| a), Some(&["@win+left"][..]));
        assert_eq!(commands::match_cmd("كبر النافذة", "command").map(|(_, a)| a), Some(&["@win+up"][..]));
        assert_eq!(commands::match_cmd("مدير المهام", "command").map(|(_, a)| a), Some(&["@ctrl+shift+esc"][..]));
        assert_eq!(commands::match_cmd("بين قوسين", "command").map(|(_, a)| a), Some(&["()", "@left"][..]));
        assert_eq!(commands::match_cmd("dubstring", "code").map(|(_, a)| a), Some(&["\"\"", "@left"][..]));
        assert_eq!(commands::match_cmd("command palette", "code").map(|(_, a)| a), Some(&["@ctrl+shift+p"][..]));
        assert_eq!(commands::match_symbol("بين تنصيص عربي").map(|(_, a)| a), Some(&["«»", "@left"][..]));
        assert_eq!(commands::match_symbol("دولار").map(|(_, a)| a), Some(&["$"][..]));

        assert!(commands::match_symbol("copy").is_none());
        assert!(commands::match_symbol("open").is_none());
        assert!(commands::match_symbol("close").is_none());

        let c1 = grammar::parse_free_chord("كنترول شيفت تي").unwrap();
        assert_eq!(c1.keys, vec!["ctrl", "shift", "t"]);
        let c2 = grammar::parse_free_chord("control shift t").unwrap();
        assert_eq!(c2.keys, vec!["ctrl", "shift", "t"]);
        let c3 = grammar::parse_free_chord("آلت إف 4").unwrap();
        assert_eq!(c3.keys, vec!["alt", "f4"]);
        assert!(grammar::parse_free_chord("ذهبت اليوم إلى العمل").is_none());

        let ch = grammar::resolve_chain("حدد الكل ثم انسخ ثم تاب ثم الصق").unwrap();
        assert_eq!(ch.len(), 4);
        let ch_en = grammar::resolve_chain("select all then copy and then slap").unwrap();
        assert_eq!(ch_en.len(), 3);

        let sel = grammar::match_grammar("حدد 3 كلمات").unwrap();
        assert_eq!(sel.count, 3);
        assert_eq!(sel.keys, vec!["ctrl", "shift", "left"]);
        let dl = grammar::match_grammar("delete 2 lines").unwrap();
        assert_eq!(dl.count, 2);
        assert_eq!(dl.keys, vec!["ctrl", "shift", "k"]);

        assert_eq!(user_commands::detect_profile("WhatsApp").map(|p| p.name), Some("محادثة"));
        assert_eq!(user_commands::detect_profile("File Explorer").map(|p| p.name), Some("ملفات"));
        assert_eq!(user_commands::detect_profile("report.pdf - Acrobat").map(|p| p.name), Some("PDF"));
        assert!(user_commands::match_app_command("تبويب خفي", "Google Chrome", false).is_some());
        assert!(user_commands::match_app_command("new folder", "File Explorer", false).is_some());
        assert!(user_commands::match_app_command("next page", "book.pdf - SumatraPDF", false).is_some());
    }

    #[test]
    fn test_mouse_grid_state() {
        let mut g = mouse_grid::MouseGridState::default();
        g.open(900, 600);
        assert!(g.active);
        let c5 = g.narrow(5).unwrap();
        assert_eq!(c5, (450, 300));
        assert_eq!(g.rect.w, 300);
        assert_eq!(g.rect.h, 200);
        let _ = g.narrow(1).unwrap();
        assert_eq!(g.rect.x, 300);
        assert_eq!(g.rect.y, 200);
        let back = g.step_back().unwrap();
        assert_eq!(back, (450, 300));
        assert_eq!(mouse_grid::MouseGridState::parse_digit("خمسة"), Some(5));
        assert_eq!(mouse_grid::MouseGridState::parse_digit("nine"), Some(9));
        g.close();
        assert!(!g.active);
    }

    #[test]
    fn test_srt_and_scroll_helpers() {
        assert_eq!(asr::format_srt_time(0.0), "00:00:00,000");
        assert_eq!(asr::format_srt_time(65.345), "00:01:05,345");
        let segs = vec![asr::TimedSegment {
            start_s: 1.2,
            end_s: 4.5,
            text: "مرحبا بكم في مُملي".into(),
        }];
        let srt = asr::format_srt(&segs);
        assert!(srt.contains("00:00:01,200 --> 00:00:04,500"));
        assert!(srt.contains("مرحبا بكم في مُملي"));

        let vtt = asr::format_vtt(&segs);
        assert!(vtt.starts_with("WEBVTT\n\n"));
        assert!(vtt.contains("00:00:01.200 --> 00:00:04.500"));
        assert!(vtt.contains("مرحبا بكم في مُملي"));

        let long = "كلمة ".repeat(200);
        let scrolled = ui::slice_scrolled_text(&long, 3, 200);
        assert!(scrolled.starts_with('…'));
        assert!(scrolled.chars().count() <= 205);

        let tail_src = format!("{}النهاية هنا", "بداية ".repeat(100));
        let tail = ui::slice_scrolled_tail(&tail_src, 0, 120);
        assert!(tail.starts_with('…'));
        assert!(tail.ends_with("النهاية هنا"));
        let tail_back = ui::slice_scrolled_tail(&tail_src, 3, 120);
        assert!(!tail_back.ends_with("النهاية هنا"));
    }

    #[test]
    fn test_media_extension_detection() {
        assert!(audio::is_media_file(Path::new("tests/sample_ar.wav")));
        assert!(audio::is_media_file(Path::new("tests/sample_ar.mp3")));
        assert!(!audio::is_media_file(Path::new("README.md")));
        assert!(!audio::is_media_file(Path::new("Cargo.toml")));
    }

    #[test]
    fn test_clipboard_placeholder_expansion() {
        let out = storage::expand_placeholders("بحث: {clipboard} ({year})", Some("مُملي"));
        assert!(out.starts_with("بحث: مُملي ("));
        assert!(out.ends_with(')'));
        let empty = storage::expand_placeholders("قيمة:{clipboard}", None);
        assert_eq!(empty, "قيمة:");
    }

    #[test]
    fn test_mic_peak_classification() {
        assert_eq!(classify_mic_peak(0.0), "مكتوم أو صامت تمامًا");
        assert_eq!(classify_mic_peak(0.02), "ضعيف جدًا — قرّب الميكروفون أو ارفع مستوى الكسب");
        assert_eq!(classify_mic_peak(0.45), "سليم ومناسب للإملاء");
        assert_eq!(classify_mic_peak(0.99), "مرتفع جدًا (تشبّع محتمل)");
    }

    #[test]
    fn test_wav_decoder_formats() {
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36u32 + 6).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&16000u32.to_le_bytes());
        wav.extend_from_slice(&48000u32.to_le_bytes());
        wav.extend_from_slice(&3u16.to_le_bytes());
        wav.extend_from_slice(&24u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&6u32.to_le_bytes());
        wav.extend_from_slice(&[0x00, 0x00, 0x40, 0x00, 0x00, 0xC0]);
        let pcm = audio::decode_wav_bytes(&wav).unwrap();
        assert_eq!(pcm.len(), 2);
        assert!((pcm[0] - 0.5).abs() < 0.01);
        assert!((pcm[1] + 0.5).abs() < 0.01);

        let mut ext = Vec::new();
        ext.extend_from_slice(b"RIFF");
        ext.extend_from_slice(&(60u32 + 4).to_le_bytes());
        ext.extend_from_slice(b"WAVEfmt ");
        ext.extend_from_slice(&40u32.to_le_bytes());
        ext.extend_from_slice(&0xFFFEu16.to_le_bytes());
        ext.extend_from_slice(&1u16.to_le_bytes());
        ext.extend_from_slice(&16000u32.to_le_bytes());
        ext.extend_from_slice(&32000u32.to_le_bytes());
        ext.extend_from_slice(&2u16.to_le_bytes());
        ext.extend_from_slice(&16u16.to_le_bytes());
        ext.extend_from_slice(&22u16.to_le_bytes());
        ext.extend_from_slice(&16u16.to_le_bytes());
        ext.extend_from_slice(&4u32.to_le_bytes());
        ext.extend_from_slice(&[
            0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38,
            0x9B, 0x71,
        ]);
        ext.extend_from_slice(b"data");
        ext.extend_from_slice(&4u32.to_le_bytes());
        ext.extend_from_slice(&16384i16.to_le_bytes());
        ext.extend_from_slice(&(-16384i16).to_le_bytes());
        let pcm2 = audio::decode_wav_bytes(&ext).unwrap();
        assert_eq!(pcm2.len(), 2);
        assert!((pcm2[0] - 0.5).abs() < 0.01);
        assert!((pcm2[1] + 0.5).abs() < 0.01);
    }
}
