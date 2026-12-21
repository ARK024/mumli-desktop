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
      live_start: async () => ({ active: true, committed: "", partial: "", seconds: 0 }),
      live_state: async () => ({ active: true, committed: "مرحبا بكم في برنامج مملي ", partial: "للكمبيوتر", seconds: 5, error: null }),
      live_stop: async () => ({ active: false, committed: "مرحبا بكم في برنامج مملي للكمبيوتر", partial: "", seconds: 0, error: null }),
      live_clear: async () => true,
      quit: async () => {},
    },
  };
}

/* ------------------------------ الثيم ------------------------------ */
const themeBtn = $("theme");
function applyTheme(t) {
  document.body.classList.toggle("light", t === "light");
  themeBtn.textContent = t === "light" ? "☀️" : "🌙";
  localStorage.setItem("mumli-theme", t);
}
applyTheme(localStorage.getItem("mumli-theme") || "dark");
themeBtn.onclick = () => applyTheme(document.body.classList.contains("light") ? "dark" : "light");

/* ---------------------------- التبويبات ---------------------------- */
document.querySelectorAll(".tabs button").forEach((btn) => {
  btn.onclick = () => {
    document.querySelectorAll(".tabs button").forEach((b) => b.classList.toggle("active", b === btn));
    $("tab-file").hidden = btn.dataset.tab !== "file";
    $("tab-live").hidden = btn.dataset.tab !== "live";
  };
});

function showError(el, msg) {
  const box = $(el);
  if (!msg) { box.hidden = true; box.textContent = ""; return; }
  box.hidden = false;
  box.textContent = msg;
}

function flash(btn, label) {
  const old = btn.textContent;
  btn.textContent = label;
  setTimeout(() => { btn.textContent = old; }, 1500);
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
  flash($("copy"), ok ? "✅ تم النسخ" : "❌ تعذّر النسخ");
};

$("save").onclick = async () => {
  const res = await api().save_text($("text").value);
  if (!res) return;
  if (res.startsWith("خطأ")) showError("error", res);
  else { showError("error", null); flash($("save"), "✅ حُفظ"); }
};

/* =========================== الإملاء المباشر =========================== */
let liveTimer = null;
let liveStarted = 0;
let lastCommitted = "";

async function toggleLive() {
  const btn = $("mic");
  showError("live-error", null);

  if (btn.classList.contains("recording")) {
    const st = await api().live_stop();
    clearInterval(liveTimer);
    btn.classList.remove("recording");
    btn.textContent = "🎙️ ابدأ الإملاء";
    $("live-timer").hidden = true;
    renderLive(st, true);
    if (st.error) showError("live-error", st.error);
    return;
  }

  const st = await api().live_start(currentLang());
  if (st.error || st.active === false) {
    showError("live-error", st.error || "تعذّر تشغيل المايك — تأكد من توصيله ومن إعطاء الإذن.");
    return;
  }
  lastCommitted = "";
  $("live-committed").textContent = "";
  $("live-partial").textContent = "";
  $("live-placeholder").hidden = true;
  btn.classList.add("recording");
  btn.textContent = "⏹️ إيقاف";
  $("live-timer").hidden = false;
  liveStarted = Date.now();

  liveTimer = setInterval(async () => {
    const el = Math.floor((Date.now() - liveStarted) / 1000);
    $("live-timer").textContent =
      String(Math.floor(el / 60)).padStart(2, "0") + ":" + String(el % 60).padStart(2, "0");
    const s = await api().live_state();
    renderLive(s, false);
    if (s.error) showError("live-error", s.error);
  }, 220);
}

function renderLive(st, final) {
  const committed = st.committed || "";
  /* نعرض الجزء المضاف فقط لتجنّب إعادة كتابة النص كله */
  if (committed.startsWith(lastCommitted)) {
    $("live-committed").textContent = committed;
  } else {
    $("live-committed").textContent = committed;
  }
  lastCommitted = committed;
  $("live-partial").textContent = st.partial ? st.partial : "";
  $("live-placeholder").hidden = !!(committed || st.partial);
  if (final && (committed || st.partial)) $("live-placeholder").hidden = true;
}

$("mic").onclick = toggleLive;

$("live-copy").onclick = async () => {
  const txt = $("live-committed").textContent + $("live-partial").textContent;
  if (!txt) return;
  const ok = await api().copy_text(txt);
  flash($("live-copy"), ok ? "✅ تم النسخ" : "❌ تعذّر النسخ");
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
  } catch {}
});
