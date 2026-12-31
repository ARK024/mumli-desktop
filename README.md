<p align="center">
  <img src="assets/mumli.png" width="112" alt="Mumli Desktop Logo" />
</p>

<h1 align="center">مُملي للكمبيوتر — Mumli Desktop (Rust v2.7.0)</h1>

تطبيق مكتبي **محمول** (portable) لتفريغ الصوت إلى نص والإملاء المباشر بالعربية والإنجليزية،
يعمل **بدون إنترنت** تمامًا — مبني بالكامل بلغة **Rust النقية (صفر تبعيات خارجية)** مع واجهة
رسومية أصلية خفيفة (`GDI+` على ويندوز مع **أيقونة مدمجة + DPI Aware + Mini Overlay HUD**، و`PangoCairo` للتصميم ولقطات الشاشة على لينكس) ومحرّك
[tinyasr](https://github.com/dkaraush/tinyasr) نفسه (`AVX2/SSE2`).

> **نسخة بايثون القديمة (`v1.1.0`) محفوظة في تاريخ Git** على الـ tag `v1.1.0` — من هنا ورايح المشروع **Rust بالكامل**.

---

## ⚡ مقارنة بالأرقام: قبل (Python) vs بعد (Rust v2.0.0)

| العنصر | Python (`v1.1.0`) | **Rust (`v2.0.0`)** |
| --- | --- | --- |
| حجم البرنامج التنفيذي | `Mumli.exe` + `_internal/` | **`Mumli.exe` ≈ `883 KB`** (ملف واحد!) |
| حجم حزمة التحديث (`-app.zip`) | ≈ **53 MB** | **`1.36 MB`** (وفّر 97.4% من الباقة!) |
| تبعيات خارجية / `crates.io` | PySide6 / WebView2 / PyAV / NumPy | **`0` تبعيات خارجية** |
| فتح النافذة الرسومية | `1.5–2.1s` (+ `12–41s` مع WebView2) | **< `0.05s` فوري** |
| ذاكرة الواجهة (بدون النموذج) | ≈ `105–109 MB` | **≈ `10–15 MB`** |
| التفريغ (`9.7s` عربي) | `0.54–0.64s` | **`0.29s` (`RTF 0.03x` على ويندوز)** |
| خطر `Lock` Deadlock | كان ممكنًا في الخيوط | **مستحيل بالتصميم** (حلقة حدث موحّدة) |

---

## 📸 مقارنة الواجهة الرسومية (قبل وبعد)

### الإملاء المباشر (داكن)
| قبل (Python + WebView2) | بعد (Rust + Native Canvas) |
| :---: | :---: |
| ![before live](docs/screenshots/before_live.png) | ![after live](docs/screenshots/after_live.png) |

### أثناء التسجيل (موجة صوتية حيّة + زر إلغاء) · الوضع الفاتح
| أثناء التسجيل | الوضع الفاتح |
| :---: | :---: |
| ![after recording](docs/screenshots/after_live_recording.png) | ![after light](docs/screenshots/after_live_light.png) |

### تفريغ الملفات والنتيجة (`TXT + SRT`) وكبسولة الـ Overlay
| النتيجة (`TXT + SRT`) | أثناء التفريغ | كبسولة الـ Overlay العائمة |
| :---: | :---: | :---: |
| ![after file done](docs/screenshots/after_file_done.png) | ![after file working](docs/screenshots/after_file_working.png) | ![after overlay](docs/screenshots/after_overlay.png) |

### الإعدادات والدليل
| قبل (الإعدادات) | بعد (الإعدادات) | بعد (الدليل) |
| :---: | :---: | :---: |
| ![before settings](docs/screenshots/before_settings.png) | ![after settings](docs/screenshots/after_settings.png) | ![after guide](docs/screenshots/after_guide.png) |

---

## ✨ أبرز المزايا

- **شبكة الماوس التفاعلية 3×3 (`Mouse Grid`) + مساعدة صوتية سياقية:** قل `شبكة` / `grid` ثم رقم `1–9` للتقريب داخل الشاشة حتى تصل لأي زر ثم `اضغط` بدون لمس الماوس (و`ارجع`/`رجوع` أو `خروج`). وقل `مساعدة` / `help` لعرض أهم أوامر البرنامج المفتوح حاليًا!
- **تشغيل تلقائي مع ويندوز:** زر واحد في الإعدادات (`مع ويندوز` عبر `HKCU\...\Run` بدون صلاحيات أدمن).
- **تحسينات يومية ذكية:** حفظ الثيم الداكن/الفاتح تلقائيًا، خيار `start_minimized` في `settings.json` للبدء مخفيًا في شريط المهام مع ويندوز، تمرير تلقائي لمتابعة أحدث الكلمات في الإملاء الحي، تحذير فوري لو المايك مكتوم (`peak ≈ 0`)، زر **«مسح السجل»**، وشريط إحصائيات تفريغ الملف (`42 كلمة · 182.4 ثانية · 0.03x`).
- **قائمة `Tray` غنية + وضع الدفعات من سطر الأوامر (`--batch DIR`):** افتح `custom.mumli` أو `mumli.log` أو أعد تحميل الأوامر (`حدث الأوامر` / `reload commands`) أو فعّل البدء مخفيًا مباشرة من أيقونة الساعة، وفرّغ مجلد كامل من سطر الأوامر (`mumli --batch DIR --format srt`).
- **دعم `{clipboard}` الحقيقي + حفظ الإملاء الحي `.txt` + `--version`:** تفعيل قراءة الحافظة الأصلية (`GetClipboardData` بـ UTF-16 وحد أمان `1 MB`) داخل الـ snippets وقواعد `.mumli`/`.talon` والأفعال المخصّصة لحظة التنفيذ، وزر **`حفظ .txt`** مباشرة في تبويب الإملاء المباشر، وخيار `--version` / `-V` من سطر الأوامر.
- **هوية بصرية كاملة:** أيقونة مدمجة متعدّدة الأحجام (`16–256px`) داخل `Mumli.exe` + معلومات الإصدار (`VERSIONINFO`) + دعم شاشات `DPI` + أيقونة `Tray` بـ 3 حالات (🔵 جاهز · 🔴 يستمع · 🟡 نائم).
- **كبسولة Overlay عائمة غير سارقة للتركيز (`Mini HUD`):** تظهر أثناء الإملاء وتعرض حالة المايك ووميض آخر أمر نُفّذ بدون ما تاخد التركيز من برنامجك.
- **تجربة استخدام يومية سلسة:** اختيار الميكروفون من الإعدادات، سحب وإفلات ملفات الصوت/الفيديو على النافذة لتفريغها فورًا، تصدير **`.txt` + `.srt`** بتوقيتات دقيقة، تمرير النصوص الطويلة بعجلة الماوس، ونسخ سريع لأي سطر من «آخر الإملاءات» بنقرة واحدة.
- **3 أوضاع صوتية + تبديل سريع بالصوت:** `إملاء` · `أوامر` · `كود` (مع صيغ `camel` / `snake` / `constant` / `kebab`… الفورية).
- **قواعد أوامر ذكية بالعربية والإنجليزية:** أرقام وتكرار وسلاسل («امسح 3 كلمات ثم سطر جديد») + تهجئة كل الحروف العربية (`حرف باء`… بعد إصلاح التطبيع من الجذر) وNATO.
- **أوامر حسب البرنامج النشط + ملفات مرنة `.mumli`/`.talon`/`.list`** مع إعادة تحميل فورية ودعم الأوقات (`10:30`) والفواصل المهرَّبة (`\,`).
- **تفريغ ملفات صوت/فيديو + طابور دفعات:** قارئ `WAV` نقي بـ Rust (`PCM8/16/24/32`/`Float32`/`0xFFFE`) + **فك ترميز مدمج بـ Windows Media Foundation (`MP3/M4A/AAC/MP4/WMA/MOV`) بدون `ffmpeg`** على ويندوز + سحب وإفلات عدة ملفات مع حفظ تلقائي لـ `.txt` و`.srt` + تصدير **`.txt` · `.srt` · `.vtt`** (ومن سطر الأوامر عبر `--format txt|srt|vtt --out FILE`).
- **وضع اضغط-وتكلّم (`Push-to-Talk`) + زر «أوامري» (`custom.mumli`):** بدّل بضغطة واحدة بين التبديل والتثبيت أثناء الضغط على الاختصار، وافتح/أنشئ ملف `commands/custom.mumli` الجاهز مباشرة من الإعدادات.
- **أوامر صوتية ثنائية اللغة (عربي مصري/فصحى + English Talon-style):** أكثر من 100 أمر تغطي التحرير، إدارة نوافذ ويندوز، الماوس (مع سحب وإفلات آمن)، الميديا، الأقواس الذكية، الاختصارات الحرة (`كنترول شيفت تي`)، تعديل آخر جملة، السلاسل، و8 حزم ذكية للبرامج — انظر المرجع الكامل في [COMMANDS.md](COMMANDS.md).
- **أمان وخصوصية 100%:** حارس نسخة واحدة (`Mutex`)، كتابة ذرّية للإعدادات والسجل، تمييز نوافذ البرنامج بالـ `PID`، وتقييد `app:` لقائمة برامج آمنة افتراضيًا (`MUMLI_ALLOW_CUSTOM_APPS=1` لتفعيل مسارات مخصّصة).

---

## 📦 التحميل والتشغيل (ويندوز)

1. حمّل الحزمة الكاملة `mumli-desktop-<نسخة>-windows.zip` (`65.67 MB` شاملة النماذج) مرة واحدة فقط من [الإصدارات](https://github.com/ARK024/mumli-desktop/releases/latest).
2. استخرج المجلد وشغّل `Mumli.exe`.
3. في أي تحديث قادم، حمّل **حزمة التحديث فقط** `mumli-desktop-<نسخة>-windows-app.zip` (**`1.36 MB` فقط**!) واستبدل `Mumli.exe` و`engine\tinyasr.dll` مع إبقاء مجلد `models\`.

---

## 🛠️ البناء والاختبار من المصدر

```bash
# النماذج (مرة واحدة — أو انسخها من إصدار سابق)
python scripts/fetch_models.py

# الاختبارات (Rust نقي بلا تحميل من crates.io)
cargo test --offline

# بناء لينكس + فحص ذاتي + توليد لقطات الشاشة
cargo build --release --offline
./target/release/mumli --selftest --models models --lib engine/libtinyasr.so
./target/release/mumli --screenshot-ui docs/screenshots

# بناء ويندوز (cross-compile من لينكس)
cargo build --release --offline --target x86_64-pc-windows-gnu
# الناتج: target/x86_64-pc-windows-gnu/release/mumli.exe (~992 KB cross / ~883 KB Windows CI)
```

---

## 🧩 بنية المشروع

```text
mumli-desktop/
├── Cargo.toml              إعدادات مشروع Rust (صفر تبعيات خارجية)
├── src/
│   ├── main.rs             نقطة الدخول، CLI، الفحص الذاتي، حلقة الأحداث الموحّدة
│   ├── ui/
│   │   ├── mod.rs          محرّك الواجهة الموحّد (4 شاشات RTL + داكن/فاتح + أيقونات متّجهة)
│   │   ├── win_gdiplus.rs  خلفية ويندوز الأصلية (GDI+ · تشكيل عربي RTL · Double-buffered)
│   │   └── cairo_backend.rs خلفية لينكس (PangoCairo · HarfBuzz · تصدير PNG)
│   ├── win32.rs            Win32 FFI: Mutex، SendInput، Focus PID، Tray، Hotkey، waveInOpen، حوارات الملفات، الحافظة
│   ├── asr.rs              محمّل ديناميكي لـ tinyasr.dll / libtinyasr.so
│   ├── audio.rs            قارئ WAV نقي بـ Rust + احتياطي ffmpeg
│   ├── commands.rs         أوامر عربية وإنجليزية مغلقة + تلميحات السياق
│   ├── grammar.rs          قواعد الأرقام والتكرار والسلاسل والتهجئة
│   ├── formatters.rs       محوّلات صيغ الكود
│   ├── spacing.rs          تنسيق ذكي للمسافات والترقيم مع حماية الروابط
│   ├── talon_rules.rs      قواعد .mumli / .talon / .list
│   ├── user_commands.rs    حزم البرامج النشطة وأوامر المستخدم الآمنة
│   ├── router.rs           موجّه الأوامر (بدون أقفال متداخلة)
│   ├── storage.rs          كتابة ذرّية، السجل، الاختصارات، التصحيح التلقائي
│   ├── config.rs           الإعدادات والمسارات وإعدادات الأداء
│   └── json.rs             محلّل ومُرمّز JSON خفيف بلا تبعيات
├── engine/                 tinyasr.dll لويندوز + BUILD_INFO.txt
├── patches/                tinyasr-local.patch
├── models/                 النماذج (gitignored)
├── scripts/                fetch_models.py
├── docs/screenshots/       مقارنة لقطات الشاشة قبل وبعد
└── ci/windows.yml          خط بناء ويندوز (GitHub Actions)
```

---

## 📄 الرخصة

GPL-3.0-or-later — انظر [LICENSE](LICENSE). مبني على محرّك [`tinyasr`](https://github.com/dkaraush/tinyasr).
