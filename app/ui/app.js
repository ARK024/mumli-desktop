/* مُملي للكمبيوتر — منطق الواجهة */

"use strict";

const $ = (id) => document.getElementById(id);

/* ------------------------- جسر pywebview ------------------------- */
function api() {
  return window.pywebview.api;
}

function whenReady(cb) {
  if (window.pywebview && window.pywebview.api) cb();
  else window.addEventListener("pywebviewready", cb, { once: true });
}

/* وضع المعاينة داخل المتصفح (بدون pywebview) — لاختبار الشكل فقط */
if (!window.pywebview) {
  let phase = "idle";
  window.pywebview = {
    api: {
      info: async () => ({
        languages: [{ code: "ar", label: "العربية" }, { code: "en", label: "English" }],
        lang: "ar", dialect: "ar", mode: "dictate", speed: "fast",
        hotkey: "ctrl+alt+m", hotkey_label: "Ctrl+Alt+M", beep: true,
        hotwords: "", snippets: "", user_commands: "", command_entries: [],
        autofix: "", rules_stats: { files: 0, lists: 0, rules: 0, errors: 0 },
        autostart: false, mic: "", microphones: [],
      }),
      set_lang: async () => true,
      set_mode: async (m) => ({ active: false, mode: m, committed: "", partial: "" }),
      vk_cancel: async () => ({ active: false, committed: "", partial: "", seconds: 0 }),
      stop_speak: async () => true,
      pick_file: async () => "/music/sample.mp3",
      transcribe: async () => {
        phase = "transcribing";
        setTimeout(() => { phase = "done"; }, 1800);
        return { ok: true };
      },
      state: async () => {
        if (phase === "transcribing") return { phase, progress: Math.min(0.95, Date.now() % 2000 / 2000), text: "", error: null, file: "sample.mp3" };
        if (phase === "done") return { phase, progress: 1, text: "مرحبا بكم في برنامج مملي للكمبيوتر، هذا اختبار للتفريغ الصوتي باللغة العربية.", error: null, file: "sample.mp3" };
        return { phase: "idle", progress: 0, text: "", error: null };
      },
      cancel: async () => true,
      copy_text: async () => true,
      reformat_text: async (t) => (t || "").replace(/[ \t]{2,}/g, " ").trim(),
      save_text: async () => "/home/user/مُملي-نص.txt",
      save_srt: async () => "/home/user/مُملي-ترجمة.srt",
      save_vtt: async () => "/home/user/مُملي-ترجمة.vtt",
      test_beep: async () => true,
      open_app_folder: async () => true,
      set_speed: async () => true,
      set_dialect: async () => true,
      set_hotkey: async (k) => ({ ok: true, hotkey: k, label: k }),
      set_beep: async (v) => v,
      set_hotwords: async () => true,
      set_snippets: async () => true,
      set_user_commands: async () => true,
      add_quick_command: async () => ({ ok: true, user_commands: "", entries: [] }),
      remove_quick_command: async () => ({ ok: true, user_commands: "", entries: [] }),
      set_autofix: async () => true,
      set_autostart: async (v) => v,
      speak: async () => true,
      backup_settings: async () => "/home/user/mumli-backup.json",
      restore_settings: async () => ({ ok: false, error: "" }),
      open_commands_folder: async () => ({ ok: true, stats: { files: 1, rules: 0 } }),
      reload_rules: async () => ({ files: 1, rules: 0 }),
      set_mic: async () => true,
      export_history: async () => "/home/user/history.txt",
      get_history: async () => [],
      clear_history: async () => true,
      live_start: async () => ({ active: true, committed: "", partial: "", seconds: 0 }),
      live_state: async () => ({ active: true, committed: "مرحبا بكم في برنامج مملي ", partial: "للكمبيوتر", seconds: 5, error: null }),
      live_stop: async () => ({ active: false, committed: "مرحبا بكم في برنامج مملي للكمبيوتر", partial: "", seconds: 0, error: null }),
      live_clear: async () => true,
      vk_first_run: async () => false,
      vk_reset_first_run: async () => true,
      vk_state: async () => ({
        active: false, committed: "", partial: "", seconds: 0, typed: 0,
        mode: "dictate", cmd: "", warn: "", target_title: "", has_target: false, error: null,
      }),
      vk_toggle: async () => ({
        active: true, committed: "مرحبا بكم في ", partial: "التجربة", seconds: 3,
        typed: 12, mode: "dictate", cmd: "", warn: "", target_title: "مفكرة", error: null,
      }),
      quit: async () => {},
    },
  };
}

/* ------------------------------ الثيم ------------------------------ */
const themeBtn = $("theme");
function applyTheme(t) {
  const light = t === "light";
  document.body.classList.toggle("light", light);
  const use = $("theme-use");
  if (use) use.setAttribute("href", light ? "#i-sun" : "#i-moon");
  themeBtn.setAttribute("aria-label", light ? "الانتقال للوضع الداكن" : "الانتقال لوضع فاتح");
  localStorage.setItem("mumli-theme", t);
  /* مزامنة أزرار المظهر في الإعدادات */
  const dk = $("set-dark"), lt = $("set-light");
  if (dk && lt) {
    dk.classList.toggle("on", !light); dk.setAttribute("aria-checked", String(!light));
    lt.classList.toggle("on", light); lt.setAttribute("aria-checked", String(light));
  }
}
applyTheme(localStorage.getItem("mumli-theme") || "dark");
themeBtn.onclick = () => applyTheme(document.body.classList.contains("light") ? "dark" : "light");
$("set-dark").onclick = () => applyTheme("dark");
$("set-light").onclick = () => applyTheme("light");

/* ---------------------------- التبويبات ---------------------------- */
const tabBtns = Array.from(document.querySelectorAll(".tabs button"));
function selectTab(btn) {
  tabBtns.forEach((b) => {
    const on = b === btn;
    b.classList.toggle("active", on);
    b.setAttribute("aria-selected", String(on));
    $("tab-" + b.dataset.tab).hidden = !on;
  });
}
tabBtns.forEach((btn) => { btn.onclick = () => selectTab(btn); });

/* تنقّل التبويبات بالأسهم (RTL: اليسار = التالي) */
document.querySelector(".tabs").addEventListener("keydown", (e) => {
  const keys = ["ArrowLeft", "ArrowRight", "Home", "End"];
  if (!keys.includes(e.key)) return;
  const i = tabBtns.indexOf(document.activeElement);
  if (i < 0) return;
  e.preventDefault();
  let n;
  if (e.key === "Home") n = 0;
  else if (e.key === "End") n = tabBtns.length - 1;
  else n = (i + (e.key === "ArrowLeft" ? 1 : -1) + tabBtns.length) % tabBtns.length;
  selectTab(tabBtns[n]);
  tabBtns[n].focus();
});

function showError(el, msg) {
  const box = $(el);
  if (!msg) { box.hidden = true; box.textContent = ""; return; }
  box.hidden = false;
  box.textContent = msg;
}

function flash(btn, label) {
  const span = btn.querySelector(".t") || btn;
  const old = span.textContent;
  span.textContent = label;
  setTimeout(() => { span.textContent = old; }, 1500);
}

function currentLang() {
  return $("lang").value || "ar";
}

$("lang").onchange = () => {
  try { api().set_lang(currentLang()); } catch {}
};

if ($("dialect")) {
  $("dialect").onchange = () => {
    try { api().set_dialect($("dialect").value); } catch {}
  };
}

/* ============================ تفريغ ملف ============================ */
let pollTimer = null;

$("pick").onclick = (e) => { e.stopPropagation(); chooseFile(); };
$("drop").onclick = chooseFile;
$("drop").addEventListener("keydown", (e) => {
  if (e.key === "Enter" || e.key === " ") { e.preventDefault(); chooseFile(); }
});
$("drop").ondragover = (e) => { e.preventDefault(); $("drop").classList.add("dragover"); };
$("drop").ondragleave = () => $("drop").classList.remove("dragover");
$("drop").ondrop = async (e) => {
  e.preventDefault();
  $("drop").classList.remove("dragover");
  const f = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
  if (f && f.path) startTranscription(f.path);
};

async function chooseFile() {
  try {
    const path = await api().pick_file();
    if (path) startTranscription(path);
  } catch (err) {
    showError("error", "تعذّر فتح نافذة اختيار الملف: " + err);
  }
}

async function startTranscription(path) {
  showError("error", null);
  $("drop").hidden = true;
  $("result").hidden = true;
  $("job").hidden = false;
  $("job-name").textContent = path.split(/[\\/]/).pop();
  $("job-name").title = path;
  $("job-pct").textContent = "…";
  $("bar-fill").style.width = "0%";
  $("job-status").textContent = "جارٍ تحميل النموذج وفك الترميز…";

  try {
    const res = await api().transcribe(path, currentLang());
    if (!res.ok) throw new Error(res.error || "تعذّر بدء التفريغ");
  } catch (err) {
    $("job").hidden = true;
    $("drop").hidden = false;
    showError("error", String(err.message || err));
    return;
  }
  startPolling();
}

function startPolling() {
  clearInterval(pollTimer);
  pollTimer = setInterval(async () => {
    let st;
    try { st = await api().state(); } catch { return; }

    if (st.phase === "decoding") {
      $("job-status").textContent = "جارٍ فك ترميز الملف الصوتي…";
      $("job-pct").textContent = "…";
    } else if (st.phase === "transcribing") {
      const pct = Math.round((st.progress || 0) * 100);
      $("job-status").textContent = `جارٍ التفريغ${st.duration ? " — مدة الصوت " + st.duration + " ث" : ""}…`;
      $("job-pct").textContent = pct + "%";
      $("bar-fill").style.width = pct + "%";
    } else if (st.phase === "done") {
      clearInterval(pollTimer);
      $("job").hidden = true;
      $("result").hidden = false;
      $("text").value = st.text || "";
      $("text").scrollTop = 0;
      const srtBtn = $("save-srt");
      if (srtBtn) srtBtn.hidden = !st.has_srt;
      const vttBtn = $("save-vtt");
      if (vttBtn) vttBtn.hidden = !st.has_srt;
      updateStats("file-stats", st.text || "");
      if (!st.text) showError("error", "لم يُعثر على كلام في هذا الملف.");
    } else if (st.phase === "error") {
      clearInterval(pollTimer);
      $("job").hidden = true;
      $("drop").hidden = false;
      showError("error", st.error || "حدث خطأ غير معروف أثناء التفريغ.");
    }
  }, 220);
}

$("cancel").onclick = async () => {
  try { await api().cancel(); } catch {}
  clearInterval(pollTimer);
  $("job").hidden = true;
  $("drop").hidden = false;
};

$("again").onclick = () => {
  $("result").hidden = true;
  $("drop").hidden = false;
  showError("error", null);
};

$("copy").onclick = async () => {
  const ok = await api().copy_text($("text").value);
  flash($("copy"), ok ? "✓ تم النسخ" : "تعذّر النسخ");
};

$("reformat-file").onclick = async () => {
  const cur = $("text").value;
  if (!cur) return;
  const style = $("reformat-style") ? $("reformat-style").value : "clean";
  try {
    const out = await api().reformat_text(cur, style);
    if (typeof out === "string") {
      $("text").value = out;
      updateStats("file-stats", out);
      flash($("reformat-file"), "✓ نُسِّق");
    }
  } catch (e) {
    showError("error", "تعذّر التنسيق: " + e);
  }
};

$("speak-file").onclick = async () => {
  const txt = $("text").value;
  if (!txt) return;
  const ok = await api().speak(txt);
  flash($("speak-file"), ok ? "🗣 جارٍ" : "غير مدعوم");
};

$("save").onclick = async () => {
  const res = await api().save_text($("text").value);
  if (!res) return;
  if (res.startsWith("خطأ")) showError("error", res);
  else { showError("error", null); flash($("save"), "✓ حُفظ"); }
};

$("save-srt").onclick = async () => {
  const res = await api().save_srt();
  if (!res) return;
  if (res.startsWith("خطأ")) showError("error", res);
  else { showError("error", null); flash($("save-srt"), "✓ حُفظت"); }
};

$("save-vtt").onclick = async () => {
  const res = await api().save_vtt();
  if (!res) return;
  if (res.startsWith("خطأ")) showError("error", res);
  else { showError("error", null); flash($("save-vtt"), "✓ حُفظت"); }
};

function updateStats(elId, text) {
  const el = $(elId);
  if (!el) return;
  const clean = (text || "").trim();
  if (!clean) { el.hidden = true; return; }
  const words = clean.split(/\s+/).filter(Boolean).length;
  el.hidden = false;
  el.textContent = `${words} كلمة · ${clean.length} حرف`;
}

/* =========================== الإملاء المباشر =========================== */
/* نفس جلسة أيقونة الـ tray: زر واحد يبدأ/يوقف — وهذا التبويب مرآتها وتحكّمها.
   الحالة تُقرأ من vk_state فلا يهم أيُّ الزرَّين بدأ الجلسة. */
let micBusy = false;
let lastCommitted = "";
let lastPartial = "";
let prevActive = false;
let livePollTimer = null;
let livePollMs = 1200;

const _SPEED_HINTS = {
  fast: "يظهر بعد التوقف (سريع)",
  balanced: "متوازن",
  accurate: "لحظي كامل",
};

async function toggleLive() {
  if (micBusy) return;
  micBusy = true;
  showError("live-error", null);
  try {
    const st = await api().vk_toggle();
    if (st && st.error) showError("live-error", st.error);
  } catch (e) {
    showError("live-error", "تعذّر التبديل: " + e);
  }
  setTimeout(() => { micBusy = false; }, 450);
}

function fmtClock(sec) {
  const s = Math.floor(sec || 0);
  return String(Math.floor(s / 60)).padStart(2, "0") + ":" + String(s % 60).padStart(2, "0");
}

function renderLive(st) {
  const active = !!st.active;
  const btn = $("mic");
  btn.classList.toggle("recording", active);
  btn.setAttribute("aria-pressed", String(active));
  const micUse = $("mic-use");
  if (micUse) micUse.setAttribute("href", active ? "#i-stop" : "#i-mic");
  $("mic-label").textContent = active ? "إيقاف" : "ابدأ الإملاء";
  const cancelBtn = $("mic-cancel");
  if (cancelBtn) cancelBtn.hidden = !(active || st.pending);
  $("live-timer").hidden = !active;
  if (active) $("live-timer").textContent = fmtClock(st.seconds);

  /* مؤشر مستوى صوت الميكروفون */
  const meter = $("live-meter");
  const meterFill = $("live-meter-fill");
  if (meter && meterFill) {
    meter.hidden = !active;
    const pct = Math.max(0, Math.min(100, Math.round((st.level || 0) * 100)));
    meterFill.style.width = pct + "%";
  }

  /* شارة توضح أسلوب إظهار النص حسب وضع السرعة */
  const sh = $("live-speed-hint");
  if (sh) {
    const lbl = _SPEED_HINTS[st.speed || ""];
    sh.hidden = !active || !lbl;
    if (lbl) sh.textContent = lbl;
  }

  /* الهدف والعدّاد — يظهران سواء بدأنا من هنا أو من أيقونة الـ tray */
  const tgt = $("live-target");
  const tspan = tgt.querySelector(".t");
  const prof = $("live-profile");
  const cmdEl = $("live-cmd");
  if (prof) {
    prof.hidden = !active || !st.app_profile;
    prof.textContent = st.app_profile || "";
  }
  if (cmdEl) {
    cmdEl.hidden = !st.cmd;
    cmdEl.textContent = st.cmd || "";
  }
  if (active) {
    let line = st.sleeping
      ? "🌙 وضع النوم — قل «اصحى»"
      : (st.target_title
          ? "يُكتب في: " + st.target_title
          : "سيُكتب في أول تطبيق تركّز عليه");
    if (st.typed) line += " · " + st.typed + " حرف";
    if (st.warn) line += " · ⚠ " + st.warn;
    tspan.textContent = " " + line;
    tgt.classList.toggle("warn", !!st.warn || !!st.sleeping);
  } else {
    tspan.textContent = " نفس أيقونة الـ tray — يكتب في التطبيق المركّز";
    tgt.classList.remove("warn");
  }
  renderSettingsMode(st.mode);

  const committed = st.committed || "";
  const partial = st.partial || "";
  if (committed !== lastCommitted) {
    $("live-committed").textContent = committed;
    lastCommitted = committed;
  }
  if (partial !== lastPartial) {
    $("live-partial").textContent = partial;
    lastPartial = partial;
  }
  $("live-placeholder").hidden = !!(committed || partial);
  updateStats("live-stats", committed + partial);
  if (st.error) showError("live-error", st.error);
  if (prevActive && !active) refreshHistory();
  prevActive = active;
}

$("mic").onclick = toggleLive;
if ($("mic-cancel")) {
  $("mic-cancel").onclick = async () => {
    try {
      await api().vk_cancel();
    } catch (e) {
      showError("live-error", "تعذّر الإلغاء: " + e);
    }
  };
}

function scheduleLivePoll(active) {
  if (document.hidden) {
    clearTimeout(livePollTimer);
    livePollTimer = null;
    return;
  }
  livePollMs = active ? 250 : 1200;
  clearTimeout(livePollTimer);
  livePollTimer = setTimeout(pollLiveOnce, livePollMs);
}

async function pollLiveOnce() {
  let active = false;
  try {
    const st = await api().vk_state();
    if (st) {
      active = !!st.active || !!st.pending;
      renderLive(st);
    }
  } catch {}
  scheduleLivePoll(active);
}

/* استماع تكيّفي للحالة — أسرع أثناء الكلام، أبطأ في الخمول، متوقف عند الإخفاء */
whenReady(() => {
  pollLiveOnce();
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) pollLiveOnce();
    else {
      clearTimeout(livePollTimer);
      livePollTimer = null;
    }
  });
});

$("live-copy").onclick = async () => {
  const txt = $("live-committed").textContent + $("live-partial").textContent;
  if (!txt) return;
  const ok = await api().copy_text(txt);
  flash($("live-copy"), ok ? "✓ تم النسخ" : "تعذّر النسخ");
};

$("live-reformat").onclick = async () => {
  const txt = $("live-committed").textContent + $("live-partial").textContent;
  if (!txt) return;
  try {
    const out = await api().reformat_text(txt, "clean");
    const ok = await api().copy_text(out);
    flash($("live-reformat"), ok ? "✓ نُسِّق ونُسخ" : "تعذّر النسخ");
  } catch (e) {
    showError("live-error", "تعذّر التنسيق: " + e);
  }
};

$("live-speak").onclick = async () => {
  const txt = $("live-committed").textContent + $("live-partial").textContent;
  if (!txt) return;
  const ok = await api().speak(txt);
  flash($("live-speak"), ok ? "🗣" : "غير مدعوم");
};

$("live-clear").onclick = async () => {
  await api().live_clear();
  lastCommitted = "";
  lastPartial = "";
  $("live-committed").textContent = "";
  $("live-partial").textContent = "";
  $("live-placeholder").hidden = false;
  updateStats("live-stats", "");
};

whenReady(async () => {
  try {
    const info = await api().info();
    if (info.languages && info.languages.length) {
      const sel = $("lang");
      sel.innerHTML = "";
      info.languages.forEach((l) => {
        const o = document.createElement("option");
        o.value = l.code;
        o.textContent = l.label;
        sel.appendChild(o);
      });
    }
    /* اللغة والسرعة والإضافات المحفوظة من التشغيل السابق */
    if (info.lang) $("lang").value = info.lang;
    if (info.dialect && $("dialect")) $("dialect").value = info.dialect;
    if (info.speed) renderSettingsSpeed(info.speed);
    if (info.hotkey) {
      $("hotkey").value = info.hotkey;
      updateHotkeyHint(info.hotkey_label || info.hotkey);
    }
    if (typeof info.beep === "boolean") renderSettingsBeep(info.beep);
    if (typeof info.hotwords === "string") $("hotwords").value = info.hotwords;
    if (typeof info.snippets === "string") $("snippets").value = info.snippets;
    if (typeof info.user_commands === "string") {
      $("user-commands").value = info.user_commands;
      renderQuickCommands(info.user_commands, info.command_entries);
    }
    if (typeof info.autofix === "string") $("autofix").value = info.autofix;
    if (info.rules_stats) renderRulesStats(info.rules_stats);
    if (typeof info.autostart === "boolean") renderSettingsAuto(info.autostart);
    if (Array.isArray(info.microphones)) {
      const sel = $("mic-select");
      if (sel) {
        sel.innerHTML = '<option value="">الافتراضي للنظام</option>';
        info.microphones.forEach((m) => {
          const o = document.createElement("option");
          o.value = m;
          o.textContent = m;
          sel.appendChild(o);
        });
        sel.value = info.mic || "";
      }
    }
    if (info.commands_help) renderGuide(info.commands_help);
    if (info.models_dir) $("set-models").textContent = info.models_dir;
    refreshHistory();
  } catch {}
});

/* ============================== إعدادات ============================== */
function renderSettingsMode(mode) {
  document.querySelectorAll(".seg-btn[data-mode]").forEach((b) => {
    const on = b.dataset.mode === mode;
    b.classList.toggle("on", on);
    b.setAttribute("aria-checked", String(on));
  });
}

function renderSettingsAuto(on) {
  const bOn = $("auto-on"), bOff = $("auto-off");
  if (!bOn || !bOff) return;
  bOn.classList.toggle("on", !!on); bOn.setAttribute("aria-checked", String(!!on));
  bOff.classList.toggle("on", !on); bOff.setAttribute("aria-checked", String(!on));
}

function updateHotkeyHint(label) {
  const el = $("hk-hint");
  if (!el) return;
  el.textContent = !label || label === "معطّل" ? "بلا اختصار" : label;
}

function renderSettingsBeep(on) {
  const bOn = $("beep-on"), bOff = $("beep-off");
  if (!bOn || !bOff) return;
  bOn.classList.toggle("on", !!on); bOn.setAttribute("aria-checked", String(!!on));
  bOff.classList.toggle("on", !on); bOff.setAttribute("aria-checked", String(!on));
}

$("hotkey").onchange = async () => {
  try {
    const res = await api().set_hotkey($("hotkey").value);
    if (res && res.label) updateHotkeyHint(res.label);
  } catch {}
};

$("beep-on").onclick = async () => {
  try { renderSettingsBeep(await api().set_beep(true)); } catch {}
};
$("beep-off").onclick = async () => {
  try { renderSettingsBeep(await api().set_beep(false)); } catch {}
};
$("beep-test").onclick = async () => {
  try { await api().test_beep(); flash($("beep-test"), "♪"); } catch {}
};
$("open-folder").onclick = async () => {
  try {
    const ok = await api().open_app_folder();
    if (ok) flash($("open-folder"), "✓ فُتح");
  } catch {}
};

$("save-hotwords").onclick = async () => {
  try {
    const ok = await api().set_hotwords($("hotwords").value);
    if (ok) flash($("save-hotwords"), "✓ حُفظت");
  } catch {}
};

$("save-snippets").onclick = async () => {
  try {
    const ok = await api().set_snippets($("snippets").value);
    if (ok) flash($("save-snippets"), "✓ حُفظت");
  } catch {}
};

$("mic-select").onchange = async () => {
  try { await api().set_mic($("mic-select").value); } catch {}
};

const _QC_SCOPE_LABELS = {
  "": "كل البرامج",
  chrome: "كروم",
  word: "وورد",
  notepad: "المفكرة",
  code: "برمجة",
};
const _QC_PLACEHOLDERS = {
  text: "اكتب الجملة اللي عايز البرنامج يكتبها…",
  url: "مثال: youtube.com أو https://google.com",
  app: "مثال: notepad أو calc أو المفكرة",
  keys: "مثال: ctrl+s أو alt+f4",
  note: "نص الملاحظة اللي هتتحفظ…",
};

function _parseQuickCmds(raw) {
  const out = [];
  let scope = "";
  (raw || "").split(/\r?\n/).forEach((line, idx) => {
    const st = line.trim();
    if (!st || st.startsWith("#")) return;
    if (st.startsWith("[") && st.endsWith("]")) {
      scope = st.slice(1, -1).trim().toLowerCase();
      return;
    }
    const sep = st.includes("=") ? "=" : (st.includes(":") ? ":" : "");
    if (!sep) return;
    const i = st.indexOf(sep);
    const phrase = st.slice(0, i).trim();
    const action = st.slice(i + 1).trim();
    if (phrase && action) out.push({ line: idx, phrase, action, scope });
  });
  return out;
}

function renderQuickCommands(raw, preParsed) {
  const list = $("qc-list");
  if (!list) return;
  const text = typeof raw === "string" ? raw : ($("user-commands") ? $("user-commands").value : "");
  const entries = Array.isArray(preParsed) ? preParsed : _parseQuickCmds(text);
  list.innerHTML = "";
  if (!entries.length) {
    const empty = document.createElement("p");
    empty.className = "hint";
    empty.textContent = "مفيش أوامر مضافة لسه — جرّب تضيف أول أمر فوق.";
    list.appendChild(empty);
    return;
  }
  entries.forEach((it) => {
    const row = document.createElement("div");
    row.className = "qc-item";
    const main = document.createElement("div");
    main.className = "qc-item-main";
    const b = document.createElement("b");
    b.textContent = it.phrase;
    const arrow = document.createElement("span");
    arrow.textContent = "←";
    const act = document.createElement("span");
    act.textContent = it.action;
    act.dir = "ltr";
    const badge = document.createElement("span");
    badge.className = "badge";
    badge.textContent = _QC_SCOPE_LABELS[it.scope] || it.scope || "كل البرامج";
    main.append(b, arrow, act, badge);
    const del = document.createElement("button");
    del.className = "ghost qc-del";
    del.textContent = "حذف";
    del.onclick = async () => {
      try {
        const res = await api().remove_quick_command(Number(it.line));
        if (res && res.ok) {
          $("user-commands").value = res.user_commands || "";
          renderQuickCommands(res.user_commands || "");
        }
      } catch {}
    };
    row.append(main, del);
    list.appendChild(row);
  });
}

if ($("qc-kind")) {
  $("qc-kind").onchange = () => {
    const v = $("qc-value");
    if (v) v.placeholder = _QC_PLACEHOLDERS[$("qc-kind").value] || "";
  };
}

if ($("qc-add-btn")) {
  $("qc-add-btn").onclick = async () => {
    const msg = $("qc-msg");
    const phrase = ($("qc-phrase") && $("qc-phrase").value) || "";
    const kind = ($("qc-kind") && $("qc-kind").value) || "text";
    const val = ($("qc-value") && $("qc-value").value) || "";
    const scope = ($("qc-scope") && $("qc-scope").value) || "";
    try {
      const res = await api().add_quick_command(phrase, kind, val, scope);
      if (!res || !res.ok) {
        if (msg) {
          msg.hidden = false;
          msg.textContent = (res && res.error) || "تعذّر إضافة الأمر.";
        }
        return;
      }
      $("user-commands").value = res.user_commands || "";
      renderQuickCommands(res.user_commands || "");
      if ($("qc-phrase")) $("qc-phrase").value = "";
      if ($("qc-value")) $("qc-value").value = "";
      if (msg) {
        msg.hidden = false;
        msg.textContent = "✓ تم إضافة الأمر وحفظه فورًا.";
      }
      flash($("qc-add-btn"), "✓ أُضيف");
    } catch {}
  };
}

$("save-user-commands").onclick = async () => {
  try {
    const ok = await api().set_user_commands($("user-commands").value);
    if (ok) {
      renderQuickCommands($("user-commands").value);
      flash($("save-user-commands"), "✓ حُفظت");
    }
  } catch {}
};

$("save-autofix").onclick = async () => {
  try {
    const ok = await api().set_autofix($("autofix").value);
    if (ok) flash($("save-autofix"), "✓ حُفظت");
  } catch {}
};

$("auto-on").onclick = async () => {
  try { renderSettingsAuto(await api().set_autostart(true)); } catch {}
};
$("auto-off").onclick = async () => {
  try { renderSettingsAuto(await api().set_autostart(false)); } catch {}
};

function renderRulesStats(st) {
  const el = $("rules-stats");
  if (!el || !st) return;
  let txt = `${st.files || 0} ملف · ${st.lists || 0} قائمة · ${st.rules || 0} قاعدة`;
  if (st.errors) txt += ` · ⚠ ${st.errors} تنبيه`;
  el.textContent = txt;
  el.title = (st.error_details || []).join("\n");
}

$("open-rules-btn").onclick = async () => {
  try {
    const res = await api().open_commands_folder();
    if (res && res.stats) renderRulesStats(res.stats);
    flash($("open-rules-btn"), "✓ جاهز");
  } catch {}
};

$("reload-rules-btn").onclick = async () => {
  try {
    const st = await api().reload_rules();
    renderRulesStats(st);
    flash($("reload-rules-btn"), "✓ حُمِّلت");
  } catch {}
};

$("backup-btn").onclick = async () => {
  try {
    const res = await api().backup_settings();
    if (res && !res.startsWith("خطأ")) flash($("backup-btn"), "✓ حُفظت");
  } catch {}
};

$("restore-btn").onclick = async () => {
  try {
    const res = await api().restore_settings();
    if (res && res.ok && res.info) {
      const info = res.info;
      if (info.lang) $("lang").value = info.lang;
      if (info.dialect && $("dialect")) $("dialect").value = info.dialect;
      if (info.speed) renderSettingsSpeed(info.speed);
      if (info.mode) renderSettingsMode(info.mode);
      if (info.hotkey) {
        $("hotkey").value = info.hotkey;
        updateHotkeyHint(info.hotkey_label || info.hotkey);
      }
      if (typeof info.beep === "boolean") renderSettingsBeep(info.beep);
      if (typeof info.hotwords === "string") $("hotwords").value = info.hotwords;
      if (typeof info.snippets === "string") $("snippets").value = info.snippets;
      if (typeof info.user_commands === "string") {
        $("user-commands").value = info.user_commands;
        renderQuickCommands(info.user_commands, info.command_entries);
      }
      if (typeof info.autofix === "string") $("autofix").value = info.autofix;
      if (info.rules_stats) renderRulesStats(info.rules_stats);
      if (typeof info.autostart === "boolean") renderSettingsAuto(info.autostart);
      if ($("mic-select")) $("mic-select").value = info.mic || "";
      if (Array.isArray(res.app_risks) && res.app_risks.length) {
        alert("تنبيه أمان: النسخة الاحتياطية تحتوي أوامر app: غير مفعّلة تلقائيًا:\n" + res.app_risks.join("\n"));
      }
      flash($("restore-btn"), "✓ استُرجعت");
    } else if (res && res.error) {
      flash($("restore-btn"), "⚠ خطأ");
    }
  } catch {
    flash($("restore-btn"), "⚠ فشل");
  }
};

function renderGuide(groups) {
  const box = $("cmd-guide-body");
  const card = $("guide-dynamic-card");
  if (!box || !Array.isArray(groups)) return;
  box.innerHTML = "";
  groups.forEach((g) => {
    const row = document.createElement("div");
    row.className = "guide-row";
    const title = document.createElement("b");
    title.textContent = g.group || "";
    const text = document.createElement("span");
    text.textContent = g.items || "";
    row.append(title, text);
    box.appendChild(row);
  });
  if (card) card.hidden = groups.length === 0;
}

if ($("guide-search")) {
  $("guide-search").oninput = () => {
    const q = $("guide-search").value.trim().toLowerCase();
    let shown = 0;
    document.querySelectorAll("#guide-sections .guide-card").forEach((card) => {
      if (card.id === "guide-dynamic-card" && !q) {
        card.hidden = !($("cmd-guide-body") && $("cmd-guide-body").children.length);
        return;
      }
      const match = !q || card.textContent.toLowerCase().includes(q);
      card.hidden = !match;
      if (match) shown += 1;
    });
    const empty = $("guide-empty");
    if (empty) empty.hidden = shown > 0;
  };
}

let _histCache = [];

function _drawHistory() {
  const box = $("hist-list");
  if (!box) return;
  const q = (($("hist-search") && $("hist-search").value) || "").trim().toLowerCase();
  const items = q
    ? _histCache.filter((it) => (it.text || "").toLowerCase().includes(q))
    : _histCache;
  box.innerHTML = "";
  if (!items.length) {
    const p = document.createElement("p");
    p.className = "placeholder";
    p.textContent = q ? "لا توجد نتائج مطابقة." : "سيظهر سجل آخر ما أمليته هنا لنسخه سريعًا.";
    box.appendChild(p);
    return;
  }
  items.forEach((it) => {
    const row = document.createElement("div");
    row.className = "hist-item";
    const meta = document.createElement("span");
    meta.className = "hist-time";
    meta.textContent = it.time || "";
    const txt = document.createElement("span");
    txt.className = "hist-text";
    txt.textContent = it.text || "";
    const btn = document.createElement("button");
    btn.className = "ghost";
    btn.innerHTML = '<span class="t">نسخ</span>';
    btn.onclick = async () => {
      const ok = await api().copy_text(it.text || "");
      flash(btn, ok ? "✓ تم" : "خطأ");
    };
    row.append(meta, txt, btn);
    box.appendChild(row);
  });
}

async function refreshHistory() {
  try { _histCache = (await api().get_history()) || []; } catch { return; }
  _drawHistory();
}

if ($("hist-search")) $("hist-search").oninput = _drawHistory;

$("hist-export").onclick = async () => {
  try {
    const res = await api().export_history();
    if (res && !res.startsWith("خطأ")) flash($("hist-export"), "✓ صُدّر");
  } catch {}
};

$("hist-clear").onclick = async () => {
  try {
    await api().clear_history();
    refreshHistory();
  } catch {}
};

/* (تم دمج مراقبة انتهاء الإملاء لتحديث السجل داخل renderLive فوق) */

function renderSettingsSpeed(speed) {
  document.querySelectorAll(".seg-btn[data-speed]").forEach((b) => {
    const on = b.dataset.speed === speed;
    b.classList.toggle("on", on);
    b.setAttribute("aria-checked", String(on));
  });
}

document.querySelectorAll(".seg-btn[data-speed]").forEach((b) => {
  b.onclick = async () => {
    try {
      const ok = await api().set_speed(b.dataset.speed);
      if (ok) renderSettingsSpeed(b.dataset.speed);
    } catch {}
  };
});

document.querySelectorAll(".seg-btn[data-mode]").forEach((b) => {
  b.onclick = async () => {
    try {
      const st = await api().set_mode(b.dataset.mode);
      if (st && st.mode) renderSettingsMode(st.mode);
    } catch {}
  };
});

$("reset-tip").onclick = async () => {
  try {
    await api().vk_reset_first_run();
    flash($("reset-tip"), "✓ جاهزة");
  } catch {}
};
