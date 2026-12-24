"""قراءة ملفات صوتية (mp3/m4a/ogg/wav/flac/…) إلى عيّنات 16kHz mono float32.

يستخدم PyAV (مكتبة ffmpeg بعجلات جاهزة) — نفس صيغ ملفات مُملي على أندرويد.
"""

from __future__ import annotations

from pathlib import Path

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


def _decode_with_av(path: Path, sample_rate: int) -> np.ndarray:
    import av

    parts: list[np.ndarray] = []
    with av.open(str(path)) as container:
        resampler = av.AudioResampler(format="fltp", layout="mono", rate=sample_rate)
        for frame in container.decode(audio=0):
            for out in resampler.resample(frame):
                parts.append(_frame_array(out))
        for out in resampler.resample(None):  # تفريغ المُرحّم
            parts.append(_frame_array(out))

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
    proc = subprocess.run(
        [
            "ffmpeg", "-v", "error", "-i", str(path),
            "-f", "f32le", "-acodec", "pcm_f32le",
            "-ac", "1", "-ar", str(sample_rate), "-",
        ],
        capture_output=True,
        check=True,
    )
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
