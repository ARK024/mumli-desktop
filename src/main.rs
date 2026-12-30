#![windows_subsystem = "windows"]
#![cfg_attr(not(windows), allow(dead_code))]
//! نقطة الدخول الرئيسية لـ `mumli-rs` (Rust نقي بلا أي تبعيات خارجية):
//! - `mumli --transcribe FILE [--lang ar|en] [--max-seconds N] [--models DIR] [--lib PATH]`
//! - `mumli --selftest [--models DIR] [--lib PATH]`
//! - `mumli` (على ويندوز: أيقونة tray + اختصار عام + إملاء فوري بلا WebView2!)

mod asr;
mod audio;
mod commands;
mod config;
mod formatters;
mod grammar;
mod json;
mod router;
mod spacing;
mod storage;
mod talon_rules;
mod ui;
mod user_commands;
mod win32;

#[cfg(windows)]
use std::collections::HashMap;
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
use config::{Settings, data_dir, default_low_cpu, lib_name};
#[cfg(windows)]
use router::{Router, RouterSideEffect};

struct Args {
    transcribe: Option<PathBuf>,
    selftest: bool,
    screenshot_ui: Option<PathBuf>,
    lang: String,
    max_seconds: Option<f64>,
    models: PathBuf,
    lib: Option<PathBuf>,
}

fn parse_args() -> Args {
    let mut args = Args {
        transcribe: None,
        selftest: false,
        screenshot_ui: None,
        lang: "ar".into(),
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
            "--screenshot-ui" if i + 1 < raw.len() => {
                args.screenshot_ui = Some(PathBuf::from(&raw[i + 1]));
                i += 2;
            }
            "--lang" if i + 1 < raw.len() => {
                args.lang = raw[i + 1].clone();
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
            "--help" | "-h" => {
                println!(
                    "مُملي للكمبيوتر (Rust) v{}\n\
                     الاستخدام:\n\
                       mumli                           تشغيل أيقونة شريط المهام والإملاء المباشر\n\
                       mumli --transcribe FILE         تفريغ ملف بدون واجهة\n\
                       mumli --selftest                فحص ذاتي للمحرّك والأوامر",
                    VERSION
                );
                std::process::exit(0);
            }
            _ => i += 1,
        }
    }
    if !args.models.join("ar.tzf").is_file() {
        let alt = PathBuf::from("models");
        if alt.join("ar.tzf").is_file() {
            args.models = alt;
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
    let text = match eng.transcribe(&pcm, langs.as_deref(), beam, None, |_| {}) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("❌ {}", e);
            return 1;
        }
    };
    let took = t1.elapsed().as_secs_f64();
    println!(
        "({:.2}s) | معامل السرعة {:.2}x (1.00x = الزمن الحقيقي)\n\n{}",
        took,
        took / dur.max(0.001),
        text
    );
    if text.trim().is_empty() { 1 } else { 0 }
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

            // فحص الإملاء الحيّ المحاكى
            let t_live = Instant::now();
            let mut committed = String::new();
            if let Ok(sess) = eng.create_session(Some("ar"), 1, 2, None) {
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
    let (ev_tx, ev_rx) = mpsc::channel::<win32::TrayEvent>();
    let (ready_tx, ready_rx) = mpsc::channel::<win32::TrayHandle>();
    let (ui_tx, ui_rx) = mpsc::channel::<ui::UiAction>();
    let (eng_tx, eng_rx) = mpsc::channel::<(String, Result<Engine, String>)>();

    // 1) فتح النافذة الرسومية فورًا (< 0.05s · ~12MB RAM بلا WebView2!)
    let mut initial_ui = ui::UiState::new(settings.clone());
    initial_ui.engine_ready = false;
    initial_ui.ram_mb = win32::process_ram_mb();
    initial_ui.history = storage::load_history(&ddir);
    std::thread::Builder::new()
        .name("mumli-gui".into())
        .spawn(move || {
            ui::win_gdiplus::run_window_loop(initial_ui, ui_tx);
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
            ui::win_gdiplus::close_window();
            win32::release_mutex(mutex);
            return 1;
        }
    };

    // 3) تحميل النموذج في الخلفية حتى لا ينتظر المستخدم فتح النافذة!
    let mut engines: HashMap<String, Engine> = HashMap::new();
    {
        let m_dir = args.models.clone();
        let lib_p = args.lib.clone();
        let init_lang = settings.lang.clone();
        let tx = eng_tx.clone();
        std::thread::Builder::new()
            .name("mumli-loader".into())
            .spawn(move || {
                let res = load_engine(&m_dir, lib_p.as_deref(), &init_lang);
                let _ = tx.send((init_lang, res));
            })
            .ok();
    }

    let mut router = Router::new(&settings, ddir.clone());
    let mut active_mic: Option<win32::MicCapture> = None;
    let mut audio_rx: Option<mpsc::Receiver<Vec<f32>>> = None;
    let mut rec_started: Option<Instant> = None;
    let mut target_hwnd: usize = 0;
    let mut file_cancel: Option<Arc<AtomicBool>> = None;
    let mut last_ui_sync = Instant::now();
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
            match res {
                Ok(eng) => {
                    engines.insert(lang, eng);
                    let ram = win32::process_ram_mb();
                    ui::win_gdiplus::update_state(|u| {
                        u.engine_ready = true;
                        u.ram_mb = ram;
                        u.toast = None;
                    });
                }
                Err(e) => {
                    tray.notify("تعذّر تحميل المحرّك", &e);
                    ui::win_gdiplus::update_state(|u| {
                        u.engine_ready = false;
                        u.toast = Some(format!("تعذّر تحميل المحرّك: {}", lib_name()));
                    });
                }
            }
        }

        // جمع أحداث الـ tray والواجهة في قائمة موحّدة
        let mut actions: Vec<ui::UiAction> = Vec::new();
        while let Ok(a) = ui_rx.try_recv() {
            actions.push(a);
        }
        while let Ok(ev) = ev_rx.try_recv() {
            match ev {
                win32::TrayEvent::Toggle => actions.push(ui::UiAction::ToggleRecording),
                win32::TrayEvent::Mode(m) => actions.push(ui::UiAction::SetMode(m)),
                win32::TrayEvent::Lang(l) => actions.push(ui::UiAction::SetLang(l)),
                win32::TrayEvent::OpenWindow => ui::win_gdiplus::show_window(),
                win32::TrayEvent::OpenSettings => actions.push(ui::UiAction::OpenSettingsFile),
                win32::TrayEvent::OpenNotes => actions.push(ui::UiAction::OpenNotesFile),
                win32::TrayEvent::Quit => {
                    if let Some(mic) = active_mic.take() {
                        mic.stop();
                    }
                    running = false;
                }
            }
        }

        for act in actions {
            match act {
                ui::UiAction::SwitchTab(tab) => {
                    ui::win_gdiplus::update_state(|u| u.tab = tab);
                }
                ui::UiAction::ToggleTheme => {
                    ui::win_gdiplus::update_state(|u| u.dark = !u.dark);
                }
                ui::UiAction::ToggleRecording => {
                    if let Some(mic) = active_mic.take() {
                        mic.stop();
                        audio_rx = None;
                        rec_started = None;
                        router.cancel_pending();
                        tray.set_recording(false);
                        if settings.beep {
                            win32::play_chime(false);
                        }
                        if !router.typed_text.is_empty() {
                            storage::append_history(&ddir, &router.typed_text);
                        }
                        let hist = storage::load_history(&ddir);
                        let chars = router.typed_chars;
                        ui::win_gdiplus::update_state(|u| {
                            u.recording = false;
                            u.level = 0.0;
                            u.elapsed_secs = 0;
                            u.partial_text.clear();
                            u.history = hist;
                            u.toast = Some(format!("تم الإيقاف · كُتب {} حرف", chars));
                        });
                        tray.notify("انتهى الإملاء", &format!("كُتب {} حرف", chars));
                    } else {
                        let fg = win32::get_foreground();
                        if fg != 0 && !win32::is_own(fg) && !win32::is_shell(fg) {
                            target_hwnd = fg;
                        }
                        let tgt_title = win32::get_title(target_hwnd);
                        let prof_name = user_commands::detect_profile(&tgt_title)
                            .map(|p| p.name.to_string())
                            .unwrap_or_else(|| "عام".into());
                        router.reset_session();
                        let (tx, rx) = mpsc::channel::<Vec<f32>>();
                        match win32::MicCapture::start(tx) {
                            Ok(mic) => {
                                active_mic = Some(mic);
                                audio_rx = Some(rx);
                                rec_started = Some(Instant::now());
                                tray.set_recording(true);
                                if settings.beep {
                                    win32::play_chime(true);
                                }
                                ui::win_gdiplus::update_state(|u| {
                                    u.recording = true;
                                    u.elapsed_secs = 0;
                                    u.level = 0.0;
                                    u.committed_text.clear();
                                    u.partial_text.clear();
                                    u.target_title = tgt_title;
                                    u.app_profile = prof_name;
                                    u.toast = None;
                                });
                                tray.notify("بدأ الإملاء", "تكلّم الآن…");
                            }
                            Err(e) => {
                                tray.notify("تعذّر فتح المايك", &e);
                                ui::win_gdiplus::update_state(|u| u.toast = Some(e));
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
                        u.level = 0.0;
                        u.partial_text.clear();
                        u.toast = Some("تم إلغاء الإملاء".into());
                    });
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
                ui::UiAction::SetMode(m) => {
                    settings.mode = m.to_string();
                    settings.save_patch();
                    router.mode = m.to_string();
                    router.cancel_pending();
                    tray.set_mode(m);
                    refresh_ui_settings(&settings, Some("تم تغيير الوضع"));
                }
                ui::UiAction::SetLang(l) => {
                    settings.lang = l.to_string();
                    settings.save_patch();
                    router.lang = l.to_string();
                    if !engines.contains_key(l) {
                        let m_dir = args.models.clone();
                        let lib_p = args.lib.clone();
                        let lang_s = l.to_string();
                        let tx = eng_tx.clone();
                        ui::win_gdiplus::update_state(|u| {
                            u.toast = Some("جارٍ تحميل نموذج اللغة...".into());
                        });
                        std::thread::spawn(move || {
                            let res = load_engine(&m_dir, lib_p.as_deref(), &lang_s);
                            let _ = tx.send((lang_s, res));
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
                ui::UiAction::PickFile => {
                    if let Some(path) = win32::open_audio_file_dialog() {
                        if let Some(c) = file_cancel.take() {
                            c.store(true, Ordering::Relaxed);
                        }
                        let cancel = Arc::new(AtomicBool::new(false));
                        file_cancel = Some(cancel.clone());
                        let fname = path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("file")
                            .to_string();
                        ui::win_gdiplus::update_state(|u| {
                            u.tab = ui::Tab::File;
                            u.file_phase = "working".into();
                            u.file_name = fname;
                            u.file_progress = 0.05;
                            u.file_error.clear();
                        });
                        let models_dir = args.models.clone();
                        let lib_p = args.lib.clone();
                        let lang = settings.lang.clone();
                        let dialect = settings.dialect.clone();
                        let speed = settings.speed.clone();
                        let hw = settings.hotwords.clone();
                        std::thread::Builder::new()
                            .name("mumli-file-asr".into())
                            .spawn(move || {
                                let pcm = match audio::load_audio(&path) {
                                    Ok(p) => p,
                                    Err(e) => {
                                        ui::win_gdiplus::update_state(|u| {
                                            u.file_phase = "idle".into();
                                            u.toast = Some(e);
                                        });
                                        return;
                                    }
                                };
                                let eng = match load_engine(&models_dir, lib_p.as_deref(), &lang) {
                                    Ok(e) => e,
                                    Err(e) => {
                                        ui::win_gdiplus::update_state(|u| {
                                            u.file_phase = "idle".into();
                                            u.toast = Some(e);
                                        });
                                        return;
                                    }
                                };
                                let langs = resolve_langs(&lang, Some(&dialect));
                                let beam = effective_beam(
                                    &speed,
                                    if hw.is_empty() { None } else { Some(&hw) },
                                );
                                let res = eng.transcribe(
                                    &pcm,
                                    langs.as_deref(),
                                    beam,
                                    if hw.is_empty() { None } else { Some(&hw) },
                                    |p| {
                                        if !cancel.load(Ordering::Relaxed) {
                                            ui::win_gdiplus::update_state(|u| u.file_progress = p);
                                        }
                                    },
                                );
                                if cancel.load(Ordering::Relaxed) {
                                    return;
                                }
                                match res {
                                    Ok(text) => {
                                        ui::win_gdiplus::update_state(|u| {
                                            u.file_phase = "done".into();
                                            u.file_progress = 1.0;
                                            u.file_text = text;
                                            u.toast = Some("✓ اكتمل تفريغ الملف".into());
                                        });
                                    }
                                    Err(e) => {
                                        ui::win_gdiplus::update_state(|u| {
                                            u.file_phase = "idle".into();
                                            u.toast = Some(e);
                                        });
                                    }
                                }
                            })
                            .ok();
                    }
                }
                ui::UiAction::CancelFile => {
                    if let Some(c) = file_cancel.take() {
                        c.store(true, Ordering::Relaxed);
                    }
                    ui::win_gdiplus::update_state(|u| {
                        u.file_phase = "idle".into();
                        u.file_progress = 0.0;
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
                        ui::win_gdiplus::update_state(|u| u.toast = Some("✓ تم حفظ الملف".into()));
                    }
                }
                ui::UiAction::OpenSettingsFile => {
                    let p = ddir.join("settings.json");
                    if !p.exists() {
                        settings.save_patch();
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

        // معالجة البث الحيّ من الميكروفون
        if let Some(ref rx) = audio_rx {
            let lang = if router.mode == "code" { "en" } else { settings.lang.as_str() };
            if let Some(eng) = engines.get(lang) {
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
                if let Ok(sess) = eng.create_session(langs.as_deref(), beam, low_cpu, hw_opt.as_deref()) {
                    let mut current_mode = router.mode.clone();
                    let mut current_lang = settings.lang.clone();
                    while active_mic.is_some() {
                        if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(40)) {
                            let lvl = calc_rms_level(&chunk);
                            let mut partial_opt: Option<String> = None;
                            for ev in sess.push(&chunk) {
                                if ev.kind == "partial" {
                                    partial_opt = Some(ev.text);
                                } else if ev.kind == "commit" && !ev.text.is_empty() {
                                    let fg = win32::get_foreground();
                                    if (fg == 0 || win32::is_own(fg)) && win32::exists(target_hwnd) {
                                        win32::restore(target_hwnd);
                                    }
                                    let title = win32::get_title(win32::get_foreground());
                                    if let Some(eff) = router.handle_text(&ev.text, &title) {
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
                                                if let Some(mic) = active_mic.take() {
                                                    mic.stop();
                                                }
                                                tray.set_recording(false);
                                                if settings.beep {
                                                    win32::play_chime(false);
                                                }
                                                break;
                                            }
                                            RouterSideEffect::Notify(t, m) => tray.notify(&t, &m),
                                        }
                                    }
                                    partial_opt = Some(String::new());
                                }
                            }
                            let secs = rec_started.map(|s| s.elapsed().as_secs()).unwrap_or(0);
                            let committed = router.typed_text.clone();
                            let ram = win32::process_ram_mb();
                            ui::win_gdiplus::update_state(|u| {
                                u.level = lvl;
                                u.elapsed_secs = secs;
                                u.committed_text = committed;
                                if let Some(p) = partial_opt {
                                    u.partial_text = p;
                                }
                                u.ram_mb = ram;
                            });
                        }
                        if let Some(eff) = router.tick() {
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
                                    if let Some(mic) = active_mic.take() {
                                        mic.stop();
                                    }
                                    tray.set_recording(false);
                                    break;
                                }
                                RouterSideEffect::Notify(t, m) => tray.notify(&t, &m),
                            }
                        }
                        while let Ok(a) = ui_rx.try_recv() {
                            if matches!(a, ui::UiAction::ToggleRecording | ui::UiAction::CancelRecording) {
                                if let Some(mic) = active_mic.take() {
                                    mic.stop();
                                }
                                tray.set_recording(false);
                                if matches!(a, ui::UiAction::ToggleRecording) && settings.beep {
                                    win32::play_chime(false);
                                }
                            }
                        }
                        while let Ok(ev) = ev_rx.try_recv() {
                            match ev {
                                win32::TrayEvent::Toggle => {
                                    if let Some(mic) = active_mic.take() {
                                        mic.stop();
                                    }
                                    tray.set_recording(false);
                                    if settings.beep {
                                        win32::play_chime(false);
                                    }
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
                                    if let Some(mic) = active_mic.take() {
                                        mic.stop();
                                    }
                                    running = false;
                                }
                                _ => {}
                            }
                        }
                        if router.mode != current_mode || settings.lang != current_lang {
                            current_mode = router.mode.clone();
                            current_lang = settings.lang.clone();
                            break;
                        }
                    }
                    // تصريف آخر ما تبقّى من المحرّك قبل إغلاق الجلسة
                    for ev in sess.finish() {
                        if ev.kind == "commit" && !ev.text.is_empty() {
                            router.write_text(&ev.text);
                        }
                    }
                    if active_mic.is_none() {
                        audio_rx = None;
                        rec_started = None;
                        if !router.typed_text.is_empty() {
                            storage::append_history(&ddir, &router.typed_text);
                        }
                        let hist = storage::load_history(&ddir);
                        let committed = router.typed_text.clone();
                        let chars = router.typed_chars;
                        ui::win_gdiplus::update_state(|u| {
                            u.recording = false;
                            u.level = 0.0;
                            u.elapsed_secs = 0;
                            u.committed_text = committed;
                            u.partial_text.clear();
                            u.history = hist;
                            u.toast = Some(format!("تم الإيقاف · كُتب {} حرف", chars));
                        });
                        tray.notify("انتهى الإملاء", &format!("كُتب {} حرف", chars));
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
    0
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
}
