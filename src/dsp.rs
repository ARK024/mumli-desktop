//! إلغاء الضوضاء بالزمن الحقيقي (Pure Zero-Dependency Rust DSP).
//!
//! خط المعالجة المصمَّم خصيصًا لكلام الإنسان عند `16kHz` mono float32:
//! 1. **High-Pass Biquad (85 Hz):** يزيل همهمة المروحة والتكييف والكهرباء (50/60 Hz) والاهتزازات.
//! 2. **Adaptive Noise Floor Estimator:** يتتبّع طاقة الضوضاء الخلفية في لحظات السكوت تلقائيًا.
//! 3. **Smart Noise Gate with Soft Knee + Hangover (180ms):** يكتم الضوضاء الخلفية (-18 dB)
//!    مع فتح فوري (attack 2ms) وغلق ناعم (release 85ms) حتى لا تُقصّ بداية الحروف أو يتعطّل VAD.
//! 4. **Gentle Soft Limiter:** يمنع التقطيع (clipping) عند اقتراب المتكلّم من المايك.

use std::f32::consts::PI;

pub struct NoiseSuppressor {
    sample_rate: f32,
    // معاملات Biquad High-Pass (Butterworth Q=0.7071)
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
    // تقدير أرضية الضوضاء وبوابة الصوت
    env: f32,
    noise_floor: f32,
    gain: f32,
    hangover_left: usize,
    hangover_samples: usize,
    attack_coeff: f32,
    release_coeff: f32,
    floor_gain: f32,
    warmup_frames: usize,
}

impl NoiseSuppressor {
    pub fn new(sample_rate: u32) -> Self {
        let sr = (sample_rate.max(8_000)) as f32;
        let cutoff = 85.0_f32.min(sr * 0.25);
        let w0 = 2.0 * PI * cutoff / sr;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * 0.7071_f32);
        let a0 = 1.0 + alpha;
        let b0 = ((1.0 + cos_w0) * 0.5) / a0;
        let b1 = -(1.0 + cos_w0) / a0;
        let b2 = ((1.0 + cos_w0) * 0.5) / a0;
        let a1 = (-2.0 * cos_w0) / a0;
        let a2 = (1.0 - alpha) / a0;

        let attack_ms = 2.0_f32;
        let release_ms = 85.0_f32;
        let attack_coeff = (-1.0 / (sr * (attack_ms / 1000.0))).exp();
        let release_coeff = (-1.0 / (sr * (release_ms / 1000.0))).exp();

        Self {
            sample_rate: sr,
            b0,
            b1,
            b2,
            a1,
            a2,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
            env: 0.0,
            noise_floor: 0.004,
            gain: 1.0,
            hangover_left: 0,
            hangover_samples: (sr * 0.18) as usize, // 180ms
            attack_coeff,
            release_coeff,
            floor_gain: 0.12, // ~ -18 dB (يبقي نغمة خفيفة طبيعية تمنع تقطّع VAD)
            warmup_frames: 0,
        }
    }

    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.x2 = 0.0;
        self.y1 = 0.0;
        self.y2 = 0.0;
        self.env = 0.0;
        self.noise_floor = 0.004;
        self.gain = 1.0;
        self.hangover_left = 0;
        self.warmup_frames = 0;
    }

    /// معالجة حزمة صوت بالزمن الحقيقي (in-place) بدون أي allocations.
    pub fn process(&mut self, samples: &mut [f32]) {
        if samples.is_empty() {
            return;
        }
        // 1. High-Pass Biquad لإزالة همهمة الترددات المنخفضة (50/60 Hz والمروحة)
        let mut sum_sq = 0.0_f32;
        for s in samples.iter_mut() {
            let x = *s;
            let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
                - self.a1 * self.y1
                - self.a2 * self.y2;
            self.x2 = self.x1;
            self.x1 = x;
            self.y2 = self.y1;
            self.y1 = y;
            *s = y;
            sum_sq += y * y;
        }

        // 2. تقدير طاقة الحزمة وتحديث أرضية الضوضاء التكيّفية
        let rms = (sum_sq / samples.len() as f32).sqrt();
        if self.warmup_frames < 5 {
            self.warmup_frames += 1;
            if self.warmup_frames == 1 {
                self.noise_floor = rms.clamp(0.001, 0.04);
            } else {
                self.noise_floor = self.noise_floor.min(rms.max(0.001)).clamp(0.001, 0.04);
            }
        } else if rms < self.noise_floor * 1.35 {
            // في لحظات الهدوء: تتبّع سريع نحو الضوضاء الفعلية
            self.noise_floor = (self.noise_floor * 0.90 + rms * 0.10).clamp(0.001, 0.045);
        } else if rms < self.noise_floor * 2.1 {
            // ضوضاء ثابتة أعلى قليلًا من التقدير السابق: انجراف بطيء جدًا
            self.noise_floor = (self.noise_floor * 0.992 + rms * 0.008).clamp(0.001, 0.045);
        }

        let open_thresh = (self.noise_floor * 2.9).max(0.014);
        let close_thresh = (self.noise_floor * 1.8).max(0.008);

        // 3. Noise Gate مع Soft Knee + Hangover
        let mut frame_pos = 0usize;
        while frame_pos < samples.len() {
            let chunk_end = (frame_pos + 32).min(samples.len());
            let mut csq = 0.0_f32;
            for &v in &samples[frame_pos..chunk_end] {
                csq += v * v;
            }
            let crms = (csq / (chunk_end - frame_pos) as f32).sqrt();
            // مغلّف الطاقة
            let env_coeff = if crms > self.env { 0.65 } else { 0.92 };
            self.env = self.env * env_coeff + crms * (1.0 - env_coeff);

            let target_gain = if self.env >= open_thresh {
                self.hangover_left = self.hangover_samples;
                1.0
            } else if self.hangover_left > 0 {
                self.hangover_left = self.hangover_left.saturating_sub(chunk_end - frame_pos);
                1.0
            } else if self.env <= close_thresh {
                self.floor_gain
            } else {
                // منحنى ناعم (soft knee) بين close_thresh و open_thresh
                let ratio = (self.env - close_thresh) / (open_thresh - close_thresh).max(1e-5);
                self.floor_gain + (1.0 - self.floor_gain) * ratio * ratio
            };

            let step_coeff = if target_gain > self.gain {
                self.attack_coeff
            } else {
                self.release_coeff
            };

            for s in &mut samples[frame_pos..chunk_end] {
                self.gain = self.gain * step_coeff + target_gain * (1.0 - step_coeff);
                let out = *s * self.gain;
                // 4. Soft limiter خفيف لمنع الـ clipping
                *s = if out.abs() > 0.92 {
                    let sign = out.signum();
                    let excess = (out.abs() - 0.92) / 0.08;
                    sign * (0.92 + 0.08 * excess.tanh())
                } else {
                    out
                };
            }
            frame_pos = chunk_end;
        }
        let _ = self.sample_rate;
    }
}

/// تنقية ملف صوتي كامل على كتل 10ms (مفيد لوضع تفريغ الملفات).
pub fn denoise_buffer(samples: &mut [f32], sample_rate: u32) {
    let block = (sample_rate.max(8_000) / 100) as usize; // 10ms
    let mut ns = NoiseSuppressor::new(sample_rate);
    // تقدير مبدئي من أهدأ 20% من الكتل لمنع خفض أول جملة في الملف
    let mut energies: Vec<f32> = samples
        .chunks(block)
        .filter(|c| !c.is_empty())
        .map(|c| (c.iter().map(|&v| v * v).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    if energies.len() >= 10 {
        energies.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let idx = (energies.len() / 5).min(energies.len() - 1);
        ns.noise_floor = energies[idx].clamp(0.001, 0.04);
        ns.warmup_frames = 5;
    }
    for chunk in samples.chunks_mut(block) {
        ns.process(chunk);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(xs: &[f32]) -> f32 {
        if xs.is_empty() {
            return 0.0;
        }
        (xs.iter().map(|&v| v * v).sum::<f32>() / xs.len() as f32).sqrt()
    }

    #[test]
    fn suppresses_low_freq_hum_and_preserves_speech_band() {
        let sr = 16_000u32;
        let n = 16_000usize;
        // همهمة 50Hz
        let mut hum: Vec<f32> = (0..n)
            .map(|i| 0.25 * (2.0 * PI * 50.0 * i as f32 / sr as f32).sin())
            .collect();
        let before_hum = rms(&hum[4000..]);
        denoise_buffer(&mut hum, sr);
        let after_hum = rms(&hum[4000..]);
        assert!(
            after_hum < before_hum * 0.35,
            "hum not reduced enough: before={before_hum} after={after_hum}"
        );

        // إشارة كلام 450Hz مع ضوضاء خلفية
        let mut speech: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / sr as f32;
                let bg = 0.006 * (2.0 * PI * 180.0 * t).sin();
                if i > 4000 && i < 12000 {
                    bg + 0.35 * (2.0 * PI * 450.0 * t).sin()
                } else {
                    bg
                }
            })
            .collect();
        let quiet_before = rms(&speech[1000..3000]);
        let talk_before = rms(&speech[6000..10000]);
        denoise_buffer(&mut speech, sr);
        let quiet_after = rms(&speech[1000..3000]);
        let talk_after = rms(&speech[6000..10000]);

        assert!(
            quiet_after < quiet_before * 0.35,
            "quiet noise not gated: before={quiet_before} after={quiet_after}"
        );
        assert!(
            talk_after > talk_before * 0.85,
            "speech attenuated too much: before={talk_before} after={talk_after}"
        );
    }
}
