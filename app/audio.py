"""قراءة ملفات صوتية (mp3/m4a/ogg/wav/flac/…) إلى عيّنات 16kHz mono float32.

يستخدم PyAV (مكتبة ffmpeg بعجلات جاهزة) — نفس صيغ ملفات مُملي على أندرويد.
"""

from __future__ import annotations

import sys
from pathlib import Path
from typing import Iterator

import numpy as np

SAMPLE_RATE = 16000

AUDIO_EXTENSIONS = {
    ".mp3", ".m4a", ".aac", ".ogg", ".oga", ".opus", ".wav", ".flac",
    ".3gp", ".amr", ".wma", ".aiff", ".ape", ".mka", ".webm",
    ".mp4", ".mkv", ".mov", ".avi",
}


def is_audio_file(path: str | Path) -> bool:
    return Path(path).suffix.lower() in AUDIO_EXTENSIONS


def load_audio(path: str | Path, sample_rate: int = SAMPLE_RATE) -> np.ndarray:
    """فكّ ترميز أي ملف صوتي إلى float32 mono بعيّنات `sample_rate`."""
    path = Path(path)
    if not path.is_file():
        raise FileNotFoundError(f"الملف غير موجود: {path}")

    try:
        return _decode_with_av(path, sample_rate)
    except ImportError:
        return _decode_with_ffmpeg(path, sample_rate)


def iter_audio_chunks(
    path: str | Path,
    sample_rate: int = SAMPLE_RATE,
    chunk_seconds: float = 5.0,
) -> Iterator[np.ndarray]:
    """فكّ ترميز متدفّق بذاكرة ثابتة (~10–20MB) حتى للملفات الطويلة جدًا."""
    path = Path(path)
    if not path.is_file():
        raise FileNotFoundError(f"الملف غير موجود: {path}")
    try:
        yield from _iter_with_av(path, sample_rate, chunk_seconds)
    except ImportError:
        pcm = _decode_with_ffmpeg(path, sample_rate)
        step = max(1, int(sample_rate * chunk_seconds))
        for i in range(0, pcm.size, step):
            yield pcm[i:i + step]


def _iter_with_av(
    path: Path, sample_rate: int, chunk_seconds: float
) -> Iterator[np.ndarray]:
    import av

    step = max(1, int(sample_rate * chunk_seconds))
    buf: list[np.ndarray] = []
    buffered = 0
    emitted = False
    with av.open(str(path)) as container:
        if not container.streams.audio:
            raise ValueError(f"الملف لا يحتوي على مسار صوتي: {path.name}")
        resampler = av.AudioResampler(format="fltp", layout="mono", rate=sample_rate)
        for frame in container.decode(audio=0):
            for out in resampler.resample(frame):
                arr = _frame_array(out)
                if arr.size:
                    buf.append(arr)
                    buffered += arr.size
                    if buffered >= step:
                        merged = np.concatenate(buf).astype(np.float32, copy=False)
                        buf.clear()
                        buffered = 0
                        emitted = True
                        yield merged
        for out in resampler.resample(None):
            arr = _frame_array(out)
            if arr.size:
                buf.append(arr)
                buffered += arr.size
    if buf:
        emitted = True
        yield np.concatenate(buf).astype(np.float32, copy=False)
    if not emitted:
        raise ValueError(f"لا يوجد صوت قابل للفك في: {path.name}")


def _decode_with_av(path: Path, sample_rate: int) -> np.ndarray:
    parts = list(_iter_with_av(path, sample_rate, chunk_seconds=30.0))
    if not parts:
        raise ValueError(f"لا يوجد صوت قابل للفك في: {path.name}")
    return np.concatenate(parts).astype(np.float32, copy=False)


def _frame_array(frame) -> np.ndarray:
    arr = frame.to_ndarray()          # (1, n) للـ planar أو (n,) للمجمّع
    if arr.ndim == 2:
        arr = arr[0]
    return arr.astype(np.float32, copy=False)


def _decode_with_ffmpeg(path: Path, sample_rate: int) -> np.ndarray:
    """احتياطي: إن لم يتوفر PyAV — استخدام ffmpeg المثبّت على النظام."""
    import shutil
    import subprocess

    if not shutil.which("ffmpeg"):
        raise RuntimeError(
            "لا يمكن قراءة الملف الصوتي: مكتبة PyAV غير مثبتة وffmpeg غير موجود."
        )
    kw: dict = {"capture_output": True}
    if sys.platform.startswith("win"):
        kw["creationflags"] = 0x08000000  # CREATE_NO_WINDOW
    proc = subprocess.run(
        [
            "ffmpeg", "-v", "error", "-i", str(path),
            "-f", "f32le", "-acodec", "pcm_f32le",
            "-ac", "1", "-ar", str(sample_rate), "-",
        ],
        **kw,
    )
    if proc.returncode != 0:
        err = (proc.stderr or b"").decode("utf-8", errors="replace").strip()
        raise RuntimeError(f"فشل فك الترميز بـ ffmpeg: {err or path.name}")
    return np.frombuffer(proc.stdout, dtype=np.float32)


def audio_duration_seconds(path: str | Path) -> float:
    """مدة الملف بالثواني (عبر ffprobe أو PyAV)."""
    try:
        import av

        with av.open(str(path)) as container:
            if container.duration is not None:
                return container.duration / av.time_base
    except ImportError:
        pass
    import shutil
    import subprocess

    if shutil.which("ffprobe"):
        out = subprocess.run(
            ["ffprobe", "-v", "error", "-show_entries", "format=duration",
             "-of", "default=nw=1:nk=1", str(path)],
            capture_output=True, text=True, check=True,
        ).stdout.strip()
        try:
            return float(out)
        except ValueError:
            pass
    return 0.0
