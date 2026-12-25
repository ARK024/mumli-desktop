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
      info: async () => ({ languages: [{ code: "ar", label: "العربية" }, { code: "en", label: "English" }] }),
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
      save_text: async () => "/home/user/مُملي-نص.txt",
      save_srt: async () => "/home/user/مُملي-ترجمة.srt",
      set_speed: async () => true,
      set_hotkey: async (k) => ({ ok: true, hotkey: k, label: k }),
      set_beep: async (v) => v,
      set_hotwords: async () => true,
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

/* =========================== الإملاء المباشر =========================== */
/* نفس جلسة أيقونة الـ tray: زر واحد يبدأ/يوقف — وهذا التبويب مرآتها وتحكّمها.
   الحالة تُقرأ من vk_state فلا يهم أيُّ الزرَّين بدأ الجلسة. */
let micBusy = false;
let lastCommitted = "";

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
  $("live-timer").hidden = !active;
  if (active) $("live-timer").textContent = fmtClock(st.seconds);

  /* الهدف والعدّاد — يظهران سواء بدأنا من هنا أو من أيقونة الـ tray */
  const tgt = $("live-target");
  const tspan = tgt.querySelector(".t");
  if (active) {
    let line = st.target_title
      ? "يُكتب في: " + st.target_title
      : "سيُكتب في أول تطبيق تركّز عليه";
    if (st.typed) line += " · " + st.typed + " حرف";
    if (st.warn) line += " · ⚠ " + st.warn;
    tspan.textContent = " " + line;
    tgt.classList.toggle("warn", !!st.warn);
  } else {
    tspan.textContent = " نفس أيقونة الـ tray — يكتب في التطبيق المركّز";
    tgt.classList.remove("warn");
  }
  renderSettingsMode(st.mode);

  const committed = st.committed || "";
  $("live-committed").textContent = committed;
  lastCommitted = committed;
  $("live-partial").textContent = st.partial || "";
  $("live-placeholder").hidden = !!(committed || st.partial);
  if (st.error) showError("live-error", st.error);
}

$("mic").onclick = toggleLive;

/* استماع دائم للحالة — الجلسة قد بدأت من أيقونة الـ tray في أي لحظة */
whenReady(() => {
  setInterval(async () => {
    let st;
    try { st = await api().vk_state(); } catch { return; }
    renderLive(st);
  }, 300);
});

$("live-copy").onclick = async () => {
  const txt = $("live-committed").textContent + $("live-partial").textContent;
  if (!txt) return;
  const ok = await api().copy_text(txt);
  flash($("live-copy"), ok ? "✓ تم النسخ" : "تعذّر النسخ");
};

$("live-clear").onclick = async () => {
  await api().live_clear();
  lastCommitted = "";
  $("live-committed").textContent = "";
  $("live-partial").textContent = "";
  $("live-placeholder").hidden = false;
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
    if (info.speed) renderSettingsSpeed(info.speed);
    if (info.hotkey) {
      $("hotkey").value = info.hotkey;
      updateHotkeyHint(info.hotkey_label || info.hotkey);
    }
    if (typeof info.beep === "boolean") renderSettingsBeep(info.beep);
    if (typeof info.hotwords === "string") $("hotwords").value = info.hotwords;
    if (info.models_dir) $("set-models").textContent = info.models_dir;
  } catch {}
});

/* ============================== إعدادات ============================== */
function renderSettingsMode(mode) {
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

$("save-hotwords").onclick = async () => {
  try {
    const ok = await api().set_hotwords($("hotwords").value);
    if (ok) flash($("save-hotwords"), "✓ حُفظت");
  } catch {}
};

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
    const on = b.dataset.mode === mode;
    b.classList.toggle("on", on);
    b.setAttribute("aria-checked", String(on));
  });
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

$("save-hotwords").onclick = async () => {
  try {
    const ok = await api().set_hotwords($("hotwords").value);
    if (ok) flash($("save-hotwords"), "✓ حُفظت");
  } catch {}
};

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
