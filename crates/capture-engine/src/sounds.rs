use std::f32::consts::PI;
use std::sync::OnceLock;

use crate::ring_buffer::encode_pcm_i16_to_wav;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackSound {
    ShortClip,
    LongClip,
    Screenshot,
    Error,
}

const SAMPLE_RATE: u32 = 44_100;

static WAV_SHORT: OnceLock<Vec<u8>> = OnceLock::new();
static WAV_LONG: OnceLock<Vec<u8>> = OnceLock::new();
static WAV_SHOT: OnceLock<Vec<u8>> = OnceLock::new();
static WAV_ERR: OnceLock<Vec<u8>> = OnceLock::new();

/// Returns a cached in-memory WAV buffer for zero-latency hotkey playback.
pub fn cached_wav(kind: FeedbackSound) -> &'static [u8] {
    match kind {
        FeedbackSound::ShortClip => WAV_SHORT.get_or_init(|| synthesize_wav(kind)),
        FeedbackSound::LongClip => WAV_LONG.get_or_init(|| synthesize_wav(kind)),
        FeedbackSound::Screenshot => WAV_SHOT.get_or_init(|| synthesize_wav(kind)),
        FeedbackSound::Error => WAV_ERR.get_or_init(|| synthesize_wav(kind)),
    }
}

/// Synthesizes a clean, discrete in-memory WAV for each of the 4 feedback cues (zero visual overlay).
pub fn synthesize_wav(kind: FeedbackSound) -> Vec<u8> {
    let samples = match kind {
        FeedbackSound::ShortClip => synth_notes(&[(587.33, 75), (880.0, 95)], 0.28),
        FeedbackSound::LongClip => synth_notes(&[(523.25, 70), (659.25, 70), (1046.5, 115)], 0.28),
        FeedbackSound::Screenshot => synth_shutter_click(),
        FeedbackSound::Error => synth_notes(&[(240.0, 95), (175.0, 125)], 0.30),
    };
    encode_pcm_i16_to_wav(&samples, SAMPLE_RATE, 1)
}

fn synth_notes(notes: &[(f32, u32)], amp: f32) -> Vec<i16> {
    let mut out = Vec::new();
    for &(freq, ms) in notes {
        let count = ((SAMPLE_RATE as u64 * ms as u64) / 1000) as usize;
        for i in 0..count {
            let t = i as f32 / SAMPLE_RATE as f32;
            let progress = i as f32 / count.max(1) as f32;
            let env = if progress < 0.08 {
                progress / 0.08
            } else {
                (1.0 - progress).powf(1.4)
            };
            let wave = (2.0 * PI * freq * t).sin() * 0.8 + (4.0 * PI * freq * t).sin() * 0.2;
            let val = (wave * env * amp * i16::MAX as f32).clamp(i16::MIN as f32, i16::MAX as f32);
            out.push(val as i16);
        }
    }
    out
}

fn synth_shutter_click() -> Vec<i16> {
    let count = ((SAMPLE_RATE as u64 * 90) / 1000) as usize;
    let mut out = Vec::with_capacity(count);
    let mut seed: u32 = 0x1234_5678;
    for i in 0..count {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = ((seed >> 16) as f32 / 32768.0) - 1.0;
        let t = i as f32 / SAMPLE_RATE as f32;
        let click1 = (-t * 110.0).exp() * (2.0 * PI * 1850.0 * t).sin();
        let click2 = if t > 0.032 {
            let dt = t - 0.032;
            (-dt * 140.0).exp() * (2.0 * PI * 2400.0 * dt).sin() * 0.7
        } else {
            0.0
        };
        let env_noise = (-t * 160.0).exp() * noise * 0.25;
        let sample = (click1 * 0.35 + click2 * 0.35 + env_noise) * i16::MAX as f32;
        out.push(sample.clamp(i16::MIN as f32, i16::MAX as f32) as i16);
    }
    out
}

/// Plays the synthesized WAV asynchronously without blocking game input or rendering.
pub fn play_feedback_sound(kind: FeedbackSound, enabled: bool, volume: f32) {
    if !enabled || volume <= 0.001 {
        return;
    }
    let wav = cached_wav(kind);
    let vol = volume.clamp(0.0, 1.0);

    #[cfg(windows)]
    {
        std::thread::spawn(move || {
            use rodio::{Decoder, OutputStream, Sink};
            use std::io::Cursor;

            if let Ok((_stream, handle)) = OutputStream::try_default() {
                if let Ok(sink) = Sink::try_new(&handle) {
                    sink.set_volume(vol);
                    if let Ok(source) = Decoder::new_wav(Cursor::new(wav)) {
                        sink.append(source);
                        sink.sleep_until_end();
                    }
                }
            }
        });
    }

    #[cfg(not(windows))]
    {
        let _ = (wav, vol);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_four_feedback_wavs_are_valid_and_distinct() {
        let short = synthesize_wav(FeedbackSound::ShortClip);
        let long = synthesize_wav(FeedbackSound::LongClip);
        let shot = synthesize_wav(FeedbackSound::Screenshot);
        let err = synthesize_wav(FeedbackSound::Error);

        for wav in [&short, &long, &shot, &err] {
            assert!(wav.len() > 1000);
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
        }
        assert_ne!(short, long);
        assert_ne!(short, shot);
        assert_ne!(short, err);
        assert_ne!(long, err);
    }
}
