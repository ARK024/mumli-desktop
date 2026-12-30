"""غلاف Python فوق واجهة tinyasr C (include/tinyasr.h).

المحرك: dkaraush/tinyasr — نفس محرّك تطبيق مُملي (GPL-3.0-or-later).

ملاحظات مهمة من توثيق الـ C API:
- الكائنات (models/session/file) ليست آمنة متعدد الخيوط — كل النداءات
  على كائن واحد تُسلَّسل عبر قفل واحد هنا.
- النصوص المُعادة UTF-8 JSON مملوكة للكائن وتُلغى في النداء التالي،
  لذا نُعيد تحليلها فورًا (json.loads) قبل أي نداء آخر.
"""

from __future__ import annotations

import ctypes
import json
import os
import platform
import threading
from pathlib import Path
from typing import Any, Callable, Iterable

import numpy as np

SAMPLE_RATE = 16000

_LIB_FILENAMES = {
    "windows": "tinyasr.dll",
    "win32": "tinyasr.dll",
    "darwin": "libtinyasr.dylib",
    "linux": "libtinyasr.so",
}


class TinyASRError(RuntimeError):
    """فشل في تحميل المحرّك أو النموذج."""


def default_beam() -> int:
    """عرض حزمة التفريغ — يُضبط بمتغيّر البيئة `MUMLI_BEAM`.

    في واجهة tinyasr يعني `beam=0` **الافتراضي أي عرض 4** (لا يعني «بلا
    حزمة»)، و`beam=1` هو الجشِع (greedy) الأسرع. القياس على عيّنة:

        beam=0 → 3.82 ث     beam=1 → 2.28 ث     (1.6x أسرع، النص مطابق)

    نبدأ بالجشِع لأن البث المباشر يلتزم به أصلًا («streaming text is always
    greedy»)، فيتطابق سلوك الملف مع سلوك الإملاء. من يلاحظ خطأً في التفريغ
    يعيد الحزمة الأصلية بـ `MUMLI_BEAM=0` (المعادل لـ4) أو `MUMLI_BEAM=4`.
    """
    env = os.environ.get("MUMLI_BEAM", "").strip()
    if env:
        try:
            return max(0, min(8, int(env)))
        except ValueError:
            pass
    return 1


def effective_beam(
    beam: int | None = None,
    hotwords: str | None = None,
    prefer_quality: bool = False,
) -> int:
    """اختيار عرض الحزمة الذكي: `beam=4` عند الحاجة للدقة أو وجود قاموس كلمات.

    في `tinyasr` يُهمَل قاموس الكلمات الخاصة (`ContextGraph`) تمامًا مع `beam=1`،
    بينما `beam=4` يفعّل القاموس ويُقلّل أخطاء الكلمات المتشابهة بتكلفة ضئيلة جدًا
    على وضع التفريغ النهائي والملفات. أي قيمة صريحة في `MUMLI_BEAM` تُحترم دائمًا.
    """
    if beam is not None:
        return int(beam)
    if os.environ.get("MUMLI_BEAM", "").strip():
        return default_beam()
    if prefer_quality or _normalize_hotwords(hotwords):
        return 4
    return default_beam()


def resolve_langs(lang: str, dialect: str | None = None) -> str | None:
    """اللغات التي يفحصها المحرّك — تُحدَّد بدل `None` (كل لغات النموذج).

    من توثيق tinyasr: مع `NULL` يمرّر المحرّك **كل لغات النموذج**، ومع عدة
    لغات «يعمل تمرير السياق الكامل في كلٍّ منها ويأخذ الأثبت — أي بضع أضعاف
    الكلفة». نموذج `ar.tzf` يحوي **12 لغة** (ar + 11 لهجة):

        langs=None → 2.21 ث     langs='ar' → 0.35 ث     (6.3x، النص مطابق)

    عند اختيار لهجة عربية واحدة (مثل `ar-EG` للمصري) تبقى السرعة نفسها تمامًا
    مع دقة أعلى للكلام العامي. لاستعادة الكشف التلقائي بين كل اللهجات (أبطأ
    بـ6–12 مرة): `MUMLI_LANGS=auto`.
    """
    env = os.environ.get("MUMLI_LANGS", "").strip()
    if env:
        if env.lower() in ("auto", "all", "*"):
            return None          # كل لغات النموذج — أدقّ للهجات، أبطأ كثيرًا
        return env
    if lang == "ar" and dialect and dialect.startswith("ar"):
        return dialect
    return lang


def _find_library(explicit: str | os.PathLike[str] | None = None) -> str:
    if explicit:
        p = Path(explicit)
        if p.is_file():
            return str(p)
        raise TinyASRError(f"مكتبة المحرّك غير موجودة: {p}")

    name = _LIB_FILENAMES.get(platform.system().lower(), "libtinyasr.so")
    here = Path(__file__).resolve().parent
    candidates = [
        here / name,                    # بجانب الكود (التغليف)
        here.parent / "engine" / name,  # مجلد engine/
        here.parent / name,
        Path.cwd() / name,
        Path.cwd() / "engine" / name,
    ]
    for c in candidates:
        if c.is_file():
            return str(c)
    raise TinyASRError(
        "لم يتم العثور على مكتبة المحرّك (" + name + ") بجانب البرنامج."
    )


def _cstr(buf: ctypes.Array) -> str | None:
    v = buf.value
    if not v:
        return None
    return v.decode("utf-8", errors="replace")


class Session:
    """جلسة بث مباشر (live) — tinyasr_session_*."""

    def __init__(self, engine: "Engine", handle: ctypes.c_void_p):
        self._engine = engine
        self._h = handle

    def push(self, pcm: np.ndarray) -> list[dict[str, Any]]:
        """تغذية صوت (float32 16kHz mono) → قائمة أحداث JSON."""
        return self._engine._session_push(self._h, pcm)

    def set_context(self, text: str, score: float = 0.0) -> None:
        """توجيه المحرّك نحو كلمات خاصة (أسماء ومصطلحات) داخل الجلسة."""
        self._engine._session_set_context(self._h, text, score)

    def finish(self) -> list[dict[str, Any]]:
        """إنهاء الجلسة وجلب الأحداث المتبقية (يُستدعى مرة واحدة فقط)."""
        return self._engine._session_finish(self._h)

    def close(self) -> None:
        self._engine._session_free(self._h)
        self._h = None

    def __enter__(self) -> "Session":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()


class Engine:
    """محرك التعرّف: يحمّل نموذج .tzf + silero_vad.onnx مرة واحدة."""

    def __init__(
        self,
        asr_path: str | os.PathLike[str],
        vad_path: str | os.PathLike[str],
        para_path: str | os.PathLike[str] | None = None,
        lib_path: str | os.PathLike[str] | None = None,
        threads: int = 0,
    ):
        self._lock = threading.RLock()
        self._lib = ctypes.CDLL(_find_library(lib_path))
        self._define_prototypes()

        if self._lib.tinyasr_version() < 8:
            raise TinyASRError("إصدار المحرّك قديم (متوقع API إصدار 8).")

        err = ctypes.create_string_buffer(1024)
        self._lib.tinyasr_load_file.restype = ctypes.c_void_p
        self._h = self._lib.tinyasr_load_file(
            str(asr_path).encode("utf-8"),
            str(vad_path).encode("utf-8"),
            err,
            ctypes.sizeof(err),
        )
        if not self._h:
            raise TinyASRError(f"فشل تحميل النموذج: {_cstr(err) or 'سبب غير معروف'}")

        with self._lock:
            if para_path and Path(para_path).is_file():
                if not self._lib.tinyasr_set_para_file(
                    ctypes.c_void_p(self._h),
                    str(para_path).encode("utf-8"),
                    err,
                    ctypes.sizeof(err),
                ):
                    # فشل نموذج الفقرات ليس فاتحًا — نتجاهله بلطف.
                    self._para_error = _cstr(err)
            if threads:
                self._lib.tinyasr_set_threads(ctypes.c_void_p(self._h), int(threads))

    # ------------------------------------------------------------------ #
    def _define_prototypes(self) -> None:
        lib = self._lib
        lib.tinyasr_version.argtypes, lib.tinyasr_version.restype = [], ctypes.c_uint32
        lib.tinyasr_load_file.argtypes = [
            ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_size_t
        ]
        lib.tinyasr_set_para_file.argtypes = [
            ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_size_t
        ]
        lib.tinyasr_set_para_file.restype = ctypes.c_int
        lib.tinyasr_set_threads.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
        lib.tinyasr_lang_count.argtypes = [ctypes.c_void_p]
        lib.tinyasr_lang_count.restype = ctypes.c_uint32
        lib.tinyasr_lang.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
        lib.tinyasr_lang.restype = ctypes.c_char_p
        lib.tinyasr_chunk_ms.argtypes = [ctypes.c_void_p]
        lib.tinyasr_chunk_ms.restype = ctypes.c_uint32

        lib.tinyasr_session_new.argtypes = [
            ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p,
            ctypes.c_void_p, ctypes.c_uint32, ctypes.c_int,
        ]
        lib.tinyasr_session_new.restype = ctypes.c_void_p
        _buf = (ctypes.c_void_p, ctypes.POINTER(ctypes.c_float), ctypes.c_size_t)
        lib.tinyasr_session_push.argtypes = list(_buf)
        lib.tinyasr_session_push.restype = ctypes.c_void_p
        lib.tinyasr_session_finish.argtypes = [ctypes.c_void_p]
        lib.tinyasr_session_finish.restype = ctypes.c_void_p
        lib.tinyasr_session_set_context.argtypes = [
            ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_float
        ]
        lib.tinyasr_session_free.argtypes = [ctypes.c_void_p]

        lib.tinyasr_file_new.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_uint32]
        lib.tinyasr_file_new.restype = ctypes.c_void_p
        lib.tinyasr_file_set_context.argtypes = [
            ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_float
        ]
        lib.tinyasr_file_push.argtypes = list(_buf)
        lib.tinyasr_file_finish.argtypes = [ctypes.c_void_p]
        lib.tinyasr_file_next.argtypes = [ctypes.c_void_p]
        lib.tinyasr_file_next.restype = ctypes.c_void_p
        lib.tinyasr_file_progress.argtypes = [ctypes.c_void_p]
        lib.tinyasr_file_progress.restype = ctypes.c_float
        lib.tinyasr_file_position.argtypes = [ctypes.c_void_p]
        lib.tinyasr_file_position.restype = ctypes.c_float
        lib.tinyasr_file_free.argtypes = [ctypes.c_void_p]

    # ------------------------------------------------------------------ #
    @property
    def languages(self) -> list[str]:
        with self._lock:
            n = self._lib.tinyasr_lang_count(ctypes.c_void_p(self._h))
            return [
                (self._lib.tinyasr_lang(ctypes.c_void_p(self._h), i) or b"").decode()
                for i in range(n)
            ]

    @property
    def chunk_ms(self) -> int:
        with self._lock:
            return int(self._lib.tinyasr_chunk_ms(ctypes.c_void_p(self._h)))

    # ----------------------------- الملفات ---------------------------- #
    def transcribe(
        self,
        pcm: np.ndarray,
        langs: str | None = None,
        beam: int | None = None,
        chunk_seconds: float = 5.0,
        progress: Callable[[float], None] | None = None,
        hotwords: str | None = None,
    ) -> str:
        """تفريغ مقطع صوتي كامل (float32 16kHz mono) إلى نص."""
        words = self._transcribe_words(
            pcm, langs=langs, beam=beam, chunk_seconds=chunk_seconds,
            progress=progress, hotwords=hotwords,
        )
        return join_words(w.get("text", "") for w in words)

    def transcribe_segments(
        self,
        pcm: np.ndarray,
        langs: str | None = None,
        beam: int | None = None,
        chunk_seconds: float = 5.0,
        progress: Callable[[float], None] | None = None,
        hotwords: str | None = None,
    ) -> list[dict[str, Any]]:
        """تفريغ مقطع كامل إلى مقاطع مؤقّتة (بداية/نهاية/نص) جاهزة للترجمة."""
        words = self._transcribe_words(
            pcm, langs=langs, beam=beam, chunk_seconds=chunk_seconds,
            progress=progress, hotwords=hotwords,
        )
        return group_word_segments(words)

    def _transcribe_words(
        self,
        pcm: np.ndarray,
        langs: str | None = None,
        beam: int | None = None,
        chunk_seconds: float = 5.0,
        progress: Callable[[float], None] | None = None,
        hotwords: str | None = None,
    ) -> list[dict[str, Any]]:
        """تفريغ مقطع صوتي إلى قائمة كلمات مؤقّتة (text/start/end).

        `chunk_seconds` = دفعة الدفع للفحص بين كل دفعة والدفعة التالية —
        المحرّك لا يرمي قطعة قبل أن يكتمل حدودها، والدفع الصغير (5 ث)
        يجعل النص والتقدّم يتدفّقان مبكرًا بدل جمود أول 30 ث على جهاز بطيء.
        """
        beam = effective_beam(beam, hotwords=hotwords, prefer_quality=True)
        pcm = _as_float32_mono(pcm)
        with self._lock:
            f = self._lib.tinyasr_file_new(
                ctypes.c_void_p(self._h), _c(langs), int(beam)
            )
            if not f:
                raise TinyASRError("فشل إنشاء جلسة تفريغ الملف.")
            words: list[dict[str, Any]] = []
            try:
                hw = _normalize_hotwords(hotwords)
                if hw:
                    self._lib.tinyasr_file_set_context(f, _c(hw), None, None, 0.0)
                step = max(1, int(SAMPLE_RATE * chunk_seconds))
                for i in range(0, pcm.size, step):
                    self._lib.tinyasr_file_push(f, _ptr(pcm[i:i + step]), pcm[i:i + step].size)
                    self._drain_file(f, words)
                    if progress:
                        progress(min(1.0, (i + step) / max(1, pcm.size)))
                self._lib.tinyasr_file_finish(f)
                self._drain_file(f, words)
            finally:
                self._lib.tinyasr_file_free(f)
            if progress:
                progress(1.0)
        return words

    def transcribe_stream_segments(
        self,
        chunks: Iterable[np.ndarray],
        total_seconds: float = 0.0,
        langs: str | None = None,
        beam: int | None = None,
        progress: Callable[[float], None] | None = None,
        hotwords: str | None = None,
    ) -> list[dict[str, Any]]:
        """تفريغ متدفّق من مولّد عيّنات بذاكرة ثابتة إلى مقاطع مؤقّتة."""
        beam = effective_beam(beam, hotwords=hotwords, prefer_quality=True)
        total_samples = max(0.0, float(total_seconds) * SAMPLE_RATE)
        seen_samples = 0
        with self._lock:
            f = self._lib.tinyasr_file_new(
                ctypes.c_void_p(self._h), _c(langs), int(beam)
            )
            if not f:
                raise TinyASRError("فشل إنشاء جلسة تفريغ الملف.")
            words: list[dict[str, Any]] = []
            try:
                hw = _normalize_hotwords(hotwords)
                if hw:
                    self._lib.tinyasr_file_set_context(f, _c(hw), None, None, 0.0)
                for chunk in chunks:
                    pcm = _as_float32_mono(chunk)
                    if pcm.size == 0:
                        continue
                    self._lib.tinyasr_file_push(f, _ptr(pcm), pcm.size)
                    self._drain_file(f, words)
                    seen_samples += pcm.size
                    if progress:
                        p = (
                            min(0.99, seen_samples / total_samples)
                            if total_samples > 0
                            else min(0.99, float(self._lib.tinyasr_file_progress(f) or 0.0))
                        )
                        progress(p)
                self._lib.tinyasr_file_finish(f)
                self._drain_file(f, words)
            finally:
                self._lib.tinyasr_file_free(f)
            if progress:
                progress(1.0)
        return group_word_segments(words)

    def _drain_file(self, f: ctypes.c_void_p, out: list[dict[str, Any]]) -> None:
        while True:
            ptr = self._lib.tinyasr_file_next(f)
            if not ptr:
                return
            out.extend(_events(ptr))

    # --------------------------- البث المباشر -------------------------- #
    def create_session(
        self, langs: str | None = None, start_lang: str | None = None,
        beam: int | None = None, low_cpu: int = 0,
        hotwords: str | None = None, prefer_quality: bool = False,
    ) -> Session:
        beam = effective_beam(beam, hotwords=hotwords, prefer_quality=prefer_quality)
        with self._lock:
            h = self._lib.tinyasr_session_new(
                ctypes.c_void_p(self._h), _c(langs), _c(start_lang),
                None, int(beam), int(low_cpu),
            )
        if not h:
            raise TinyASRError("فشل إنشاء جلسة البث.")
        return Session(self, h)

    def _session_push(self, h: ctypes.c_void_p, pcm: np.ndarray) -> list[dict[str, Any]]:
        pcm = _as_float32_mono(pcm)
        with self._lock:
            ptr = self._lib.tinyasr_session_push(h, _ptr(pcm), pcm.size)
            return _events(ptr)

    def _session_finish(self, h: ctypes.c_void_p) -> list[dict[str, Any]]:
        with self._lock:
            ptr = self._lib.tinyasr_session_finish(h)
            return _events(ptr)

    def _session_set_context(self, h: ctypes.c_void_p, text: str, score: float = 0.0) -> None:
        hw = _normalize_hotwords(text)
        with self._lock:
            if h:
                self._lib.tinyasr_session_set_context(
                    h, _c(hw), None, None, float(score)
                )

    def _session_free(self, h: ctypes.c_void_p) -> None:
        with self._lock:
            if h:
                self._lib.tinyasr_session_free(h)

    # ------------------------------------------------------------------ #
    def close(self) -> None:
        with self._lock:
            if getattr(self, "_h", None):
                self._lib.tinyasr_free(ctypes.c_void_p(self._h))
                self._h = None

    def __enter__(self) -> "Engine":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()


# ----------------------------- أدوات مساعدة ----------------------------- #
def _c(s: str | None) -> bytes | None:
    return s.encode("utf-8") if s else None


def _normalize_hotwords(text: str | None) -> str | None:
    """تنظيف قاموس الكلمات الخاصة (أسطر أو فواصل) قبل تمريره للمحرّك."""
    if not text:
        return None
    parts = [p.strip() for p in text.replace("،", "\n").replace(",", "\n").splitlines()]
    clean = [p for p in parts if p]
    return "\n".join(clean) if clean else None


def merge_hotwords(*groups: str | None, limit: int = 128) -> str | None:
    """دمج قوائم الكلمات الخاصة والتلميحات بلا تكرار (الأولوية للأولى)."""
    seen: set[str] = set()
    out: list[str] = []
    for g in groups:
        norm = _normalize_hotwords(g)
        if not norm:
            continue
        for item in norm.splitlines():
            key = item.lower()
            if key in seen:
                continue
            seen.add(key)
            out.append(item)
            if len(out) >= limit:
                return "\n".join(out)
    return "\n".join(out) if out else None


def _ptr(pcm: np.ndarray) -> ctypes.POINTER(ctypes.c_float):
    return pcm.ctypes.data_as(ctypes.POINTER(ctypes.c_float))


def _events(ptr: int | None) -> list[dict[str, Any]]:
    """قراءة وحلّ JSON فورًا قبل أن تُلغى المُشيرة في النداء التالي."""
    if not ptr:
        return []
    raw = ctypes.cast(ptr, ctypes.c_char_p).value
    if not raw:
        return []
    try:
        return json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as ex:
        raise TinyASRError(f"استجابة JSON غير صالحة من المحرّك: {ex}") from ex


# علامات تُدمج مع الكلمة السابقة بلا مسافة (ترقيم + لغات بلا مسافات)
_NO_SPACE_BEFORE = set("،.؟!؟؛:…)]}»\"'%-ـ٫")
_CJK_START, _CJK_END = 0x2E80, 0x9FFF  # هان/كانا/هيراغانا… تقريبًا


def _is_cjk(ch: str) -> bool:
    o = ord(ch)
    return _CJK_START <= o <= _CJK_END or 0x3040 <= o <= 0x30FF


def join_words(words: Iterable[str]) -> str:
    """دمج كلمات مفرَّقة بمسافات — بدون مسافة قبل الترقيم أو داخل اللغات المتجاورة."""
    out = ""
    for w in words:
        if not w:
            continue
        if not out:
            out = w
            continue
        if out[-1].isspace() or w[0].isspace():
            out += w
        elif w[0] in _NO_SPACE_BEFORE or _is_cjk(out[-1]) or _is_cjk(w[0]):
            out += w
        else:
            out += " " + w
    return out


def words_to_text(words: Iterable[dict[str, Any]]) -> str:
    """نص من قائمة كلمات JSON (كلمة/حدث) — تُستخدم للبث المباشر والملفات."""
    return join_words(w.get("text", "") if isinstance(w, dict) else str(w) for w in words)


_SENT_END = set(".؟!?。？！")


def group_word_segments(
    words: Iterable[dict[str, Any]],
    max_words: int = 12,
    max_seconds: float = 6.0,
    max_gap: float = 1.0,
) -> list[dict[str, Any]]:
    """تجميع الكلمات المؤقّتة في جُمل/سطور مناسبة لملفات الترجمة."""
    segs: list[dict[str, Any]] = []
    cur: list[dict[str, Any]] = []

    def _flush() -> None:
        if not cur:
            return
        text = join_words(w.get("text", "") for w in cur).strip()
        if text:
            start = max(0.0, float(cur[0].get("start", 0.0)))
            end = max(start + 0.2, float(cur[-1].get("end", start)))
            segs.append({"start": start, "end": end, "text": text})
        cur.clear()

    for w in words:
        raw = str(w.get("text", ""))
        if not raw:
            continue
        if raw.strip() == "":
            if "\n" in raw:
                _flush()
            continue
        if cur:
            prev_end = float(cur[-1].get("end", 0.0))
            st = float(w.get("start", prev_end))
            dur = float(w.get("end", st)) - float(cur[0].get("start", st))
            if st - prev_end > max_gap or len(cur) >= max_words or dur >= max_seconds:
                _flush()
        cur.append(w)
        if raw.rstrip()[-1:] in _SENT_END:
            _flush()
    _flush()
    return segs


def _fmt_srt_time(seconds: float) -> str:
    ms = max(0, int(round(seconds * 1000.0)))
    h, ms = divmod(ms, 3_600_000)
    m, ms = divmod(ms, 60_000)
    s, ms = divmod(ms, 1000)
    return f"{h:02d}:{m:02d}:{s:02d},{ms:03d}"


def segments_to_srt(segments: Iterable[dict[str, Any]]) -> str:
    """تحويل مقاطع مؤقّتة إلى نص ملف ترجمة بصيغة SRT القياسية."""
    blocks: list[str] = []
    for i, seg in enumerate(segments, 1):
        text = str(seg.get("text", "")).strip()
        if not text:
            continue
        start = _fmt_srt_time(float(seg.get("start", 0.0)))
        end = _fmt_srt_time(max(float(seg.get("end", 0.0)), float(seg.get("start", 0.0)) + 0.2))
        blocks.append(f"{i}\n{start} --> {end}\n{text}")
    return "\n\n".join(blocks) + ("\n" if blocks else "")


def segments_to_vtt(segments: Iterable[dict[str, Any]]) -> str:
    """تحويل مقاطع مؤقّتة إلى صيغة WebVTT للويب ويوتيوب."""
    blocks: list[str] = ["WEBVTT"]
    for seg in segments:
        text = str(seg.get("text", "")).strip()
        if not text:
            continue
        start = _fmt_srt_time(float(seg.get("start", 0.0))).replace(",", ".")
        end = _fmt_srt_time(
            max(float(seg.get("end", 0.0)), float(seg.get("start", 0.0)) + 0.2)
        ).replace(",", ".")
        blocks.append(f"{start} --> {end}\n{text}")
    return "\n\n".join(blocks) + "\n"


def _as_float32_mono(pcm: np.ndarray) -> np.ndarray:
    a = np.asarray(pcm, dtype=np.float32)
    if a.ndim > 1:
        a = a.reshape(-1)
    return np.ascontiguousarray(a)
