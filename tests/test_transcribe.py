"""تجربة المرحلة 0: تفريغ ملف صوتي بالمحرك المحلي.

    python -m tests.test_transcribe tests/sample_ar.mp3
"""

from __future__ import annotations

import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from app.asr import Engine, resolve_langs  # noqa: E402
from app.audio import load_audio  # noqa: E402


def main() -> None:
    audio_path = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "tests" / "sample_ar.mp3"
    models = ROOT / "models"

    print(f"الملف: {audio_path}")
    t0 = time.time()
    pcm = load_audio(audio_path)
    print(f"تم فك الترميز: {pcm.size / 16000:.2f} ثانية صوت في {time.time() - t0:.2f}s")

    t0 = time.time()
    engine = Engine(
        asr_path=models / "ar.tzf",
        vad_path=models / "silero_vad.onnx",
        para_path=models / "tinypar.tpar",
        threads=2,
    )
    print(f"تحميل النموذج: {time.time() - t0:.2f}s | اللغات: {engine.languages}")

    t0 = time.time()
    last = [-1.0]

    def on_progress(p: float) -> None:
        if p - last[0] >= 0.25:
            last[0] = p
            print(f"  تقدّم {int(p * 100)}%")

    text = engine.transcribe(pcm, langs=resolve_langs("ar"), progress=on_progress)
    elapsed = time.time() - t0
    print(f"\n=== النص المفرَّغ ({elapsed:.2f}s) ===\n{text}\n")
    engine.close()


if __name__ == "__main__":
    main()
