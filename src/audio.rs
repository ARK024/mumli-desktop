//! قراءة الملفات الصوتية إلى عيّنات 16kHz mono float32.
//!
//! يدعم WAV مباشرةً بـ Rust خالص (PCM16/PCM24/PCM32/Float32 + إعادة تحجيم خطّية)،
//! وأي صيغة أخرى (MP3/M4A/OGG/MP4...) عبر `ffmpeg` عند توفره على النظام.

use std::path::Path;
use std::process::Command;

pub const SAMPLE_RATE: u32 = 16_000;

pub fn load_audio(path: &Path) -> Result<Vec<f32>, String> {
    if !path.is_file() {
        return Err(format!("الملف غير موجود: {}", path.display()));
    }
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
        && let Ok(pcm) = decode_wav(path)
    {
        return Ok(pcm);
    }
    decode_with_ffmpeg(path)
}

pub fn decode_wav(path: &Path) -> Result<Vec<f32>, String> {
    let data = std::fs::read(path).map_err(|e| format!("تعذرت قراءة الملف: {}", e))?;
    if data.len() < 44 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err("ليس ملف WAV قياسي".into());
    }
    let mut pos = 12usize;
    let mut audio_format = 1u16;
    let mut channels = 1u16;
    let mut src_rate = SAMPLE_RATE;
    let mut bits_per_sample = 16u16;
    let mut raw_audio: &[u8] = &[];

    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let size = u32::from_le_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]])
            as usize;
        pos += 8;
        let end = pos.saturating_add(size).min(data.len());
        if id == b"fmt " && end - pos >= 16 {
            audio_format = u16::from_le_bytes([data[pos], data[pos + 1]]);
            channels = u16::from_le_bytes([data[pos + 2], data[pos + 3]]).max(1);
            src_rate = u32::from_le_bytes([
                data[pos + 4],
                data[pos + 5],
                data[pos + 6],
                data[pos + 7],
            ])
            .max(1);
            bits_per_sample = u16::from_le_bytes([data[pos + 14], data[pos + 15]]);
        } else if id == b"data" {
            raw_audio = &data[pos..end];
            break;
        }
        pos = end + (size & 1);
    }

    if raw_audio.is_empty() {
        return Err("ملف WAV بلا بيانات صوتية".into());
    }
    let ch = channels as usize;
    let mono: Vec<f32> = match (audio_format, bits_per_sample) {
        (1, 16) => {
            let step = 2 * ch;
            raw_audio
                .chunks_exact(step)
                .map(|frame| {
                    let mut sum = 0.0f32;
                    for c in 0..ch {
                        let v = i16::from_le_bytes([frame[c * 2], frame[c * 2 + 1]]);
                        sum += v as f32 / 32768.0;
                    }
                    sum / ch as f32
                })
                .collect()
        }
        (1, 32) => {
            let step = 4 * ch;
            raw_audio
                .chunks_exact(step)
                .map(|frame| {
                    let mut sum = 0.0f32;
                    for c in 0..ch {
                        let v = i32::from_le_bytes([
                            frame[c * 4],
                            frame[c * 4 + 1],
                            frame[c * 4 + 2],
                            frame[c * 4 + 3],
                        ]);
                        sum += v as f32 / 2_147_483_648.0;
                    }
                    sum / ch as f32
                })
                .collect()
        }
        (3, 32) => {
            let step = 4 * ch;
            raw_audio
                .chunks_exact(step)
                .map(|frame| {
                    let mut sum = 0.0f32;
                    for c in 0..ch {
                        sum += f32::from_le_bytes([
                            frame[c * 4],
                            frame[c * 4 + 1],
                            frame[c * 4 + 2],
                            frame[c * 4 + 3],
                        ]);
                    }
                    sum / ch as f32
                })
                .collect()
        }
        _ => return Err(format!("تنسيق WAV غير مدعوم: fmt={} bits={}", audio_format, bits_per_sample)),
    };

    if src_rate == SAMPLE_RATE {
        Ok(mono)
    } else {
        Ok(resample_linear(&mono, src_rate, SAMPLE_RATE))
    }
}

pub fn resample_linear(input: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if input.is_empty() || src_rate == dst_rate {
        return input.to_vec();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((input.len() as f64) / ratio).round() as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;
        let a = input.get(idx).copied().unwrap_or(0.0);
        let b = input.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

fn decode_with_ffmpeg(path: &Path) -> Result<Vec<f32>, String> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-f",
            "f32le",
            "-acodec",
            "pcm_f32le",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-",
        ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd
        .output()
        .map_err(|_| "لا يمكن قراءة الملف الصوتي (ملف غير WAV وffmpeg غير متوفر).".to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("فشل فك الترميز بـ ffmpeg: {}", err));
    }
    let pcm: Vec<f32> = out
        .stdout
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    if pcm.is_empty() {
        return Err("لا يوجد صوت قابل للفك في الملف.".into());
    }
    Ok(pcm)
}
