use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::error::{CaptureError, CaptureResult};

#[derive(Debug, Clone)]
pub struct EncodedChunk {
    pub timestamp: Instant,
    pub duration_ms: u32,
    pub is_keyframe: bool,
    pub bytes: Vec<u8>,
}

/// Default memory cap for compressed video ring buffer (240 MiB — covers >60s at 1440p60 16-22 Mbps).
pub const DEFAULT_VIDEO_RING_MAX_BYTES: usize = 240 * 1024 * 1024;

/// Single circular RAM buffer holding keyframe-aligned encoded video chunks.
/// Capacity is calibrated to `max(short_clip_secs, long_clip_secs) + 2` seconds and strictly bounded in bytes.
#[derive(Debug)]
pub struct VideoRingBuffer {
    max_duration: Duration,
    max_bytes: usize,
    total_bytes: usize,
    chunks: VecDeque<EncodedChunk>,
}

impl VideoRingBuffer {
    pub fn new(max_seconds: u32) -> Self {
        Self::with_max_bytes(max_seconds, DEFAULT_VIDEO_RING_MAX_BYTES)
    }

    pub fn with_max_bytes(max_seconds: u32, max_bytes: usize) -> Self {
        Self {
            max_duration: Duration::from_secs(max_seconds.max(5) as u64 + 2),
            max_bytes: max_bytes.max(1024),
            total_bytes: 0,
            chunks: VecDeque::new(),
        }
    }

    pub fn set_max_seconds(&mut self, max_seconds: u32) {
        self.max_duration = Duration::from_secs(max_seconds.max(5) as u64 + 2);
        self.evict_old();
    }

    pub fn set_max_bytes(&mut self, max_bytes: usize) {
        self.max_bytes = max_bytes.max(1024);
        self.evict_old();
    }

    pub fn clear(&mut self) {
        self.chunks.clear();
        self.total_bytes = 0;
    }

    pub fn push(&mut self, chunk: EncodedChunk) {
        self.total_bytes += chunk.bytes.len();
        self.chunks.push_back(chunk);
        self.evict_old();
    }

    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    fn evict_old(&mut self) {
        let Some(latest) = self.chunks.back().map(|c| c.timestamp) else {
            return;
        };
        while self.chunks.len() > 1 {
            let too_old = self
                .chunks
                .front()
                .map(|f| latest.saturating_duration_since(f.timestamp) > self.max_duration)
                .unwrap_or(false);
            let too_large = self.total_bytes > self.max_bytes;
            if too_old || too_large {
                if let Some(popped) = self.chunks.pop_front() {
                    self.total_bytes = self.total_bytes.saturating_sub(popped.bytes.len());
                }
            } else {
                break;
            }
        }
    }

    pub fn buffered_seconds(&self) -> u32 {
        let total_ms: u64 = self.chunks.iter().map(|c| c.duration_ms as u64).sum();
        (total_ms / 1000) as u32
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// Extracts the last `duration_secs` starting from the earliest keyframe covering that window.
    pub fn extract_last_seconds(&self, duration_secs: u32) -> CaptureResult<Vec<u8>> {
        let (bytes, _) = self.extract_last_seconds_with_duration(duration_secs)?;
        Ok(bytes)
    }

    /// Extracts the last `duration_secs` starting from the earliest keyframe covering that window,
    /// returning `(bytes, actual_duration_ms)` so audio can be aligned 1:1 with the extracted video.
    pub fn extract_last_seconds_with_duration(
        &self,
        duration_secs: u32,
    ) -> CaptureResult<(Vec<u8>, u64)> {
        if self.chunks.is_empty() {
            return Err(CaptureError::EmptyBuffer);
        }
        let target_ms = (duration_secs.max(1) as u64) * 1000;
        let mut acc_ms = 0u64;
        let mut start_idx = self.chunks.len();

        for (i, chunk) in self.chunks.iter().enumerate().rev() {
            acc_ms += chunk.duration_ms as u64;
            start_idx = i;
            if acc_ms >= target_ms {
                break;
            }
        }

        // Walk backward to the nearest keyframe so playback/muxing starts cleanly on an IDR frame
        let mut kf_idx = start_idx;
        while kf_idx > 0 && !self.chunks[kf_idx].is_keyframe {
            kf_idx -= 1;
        }
        if !self.chunks[kf_idx].is_keyframe {
            // If no earlier keyframe exists, advance to first keyframe available
            if let Some(pos) = self.chunks.iter().position(|c| c.is_keyframe) {
                kf_idx = pos;
            }
        }

        let mut total_len = 0usize;
        let mut actual_ms = 0u64;
        for chunk in self.chunks.iter().skip(kf_idx) {
            total_len += chunk.bytes.len();
            actual_ms += chunk.duration_ms as u64;
        }
        let mut out = Vec::with_capacity(total_len);
        for chunk in self.chunks.iter().skip(kf_idx) {
            out.extend_from_slice(&chunk.bytes);
        }
        Ok((out, actual_ms.max(250)))
    }
}

/// Checks whether a 188-byte-aligned MPEG-TS slice contains a PAT (PID 0x0000) or Random Access
/// Indicator (keyframe boundary), enabling clean IDR-aligned ring buffer extraction.
pub fn ts_chunk_contains_keyframe(ts_bytes: &[u8]) -> bool {
    const TS_PACKET_SIZE: usize = 188;
    let mut i = 0;
    while i + TS_PACKET_SIZE <= ts_bytes.len() {
        if ts_bytes[i] != 0x47 {
            i += 1;
            continue;
        }
        let pid = (((ts_bytes[i + 1] & 0x1F) as u16) << 8) | (ts_bytes[i + 2] as u16);
        if pid == 0x0000 {
            return true;
        }
        let afc = (ts_bytes[i + 3] >> 4) & 0x03;
        if (afc == 2 || afc == 3) && ts_bytes[i + 4] > 0 {
            let flags = ts_bytes[i + 5];
            if (flags & 0x40) != 0 {
                return true;
            }
        }
        i += TS_PACKET_SIZE;
    }
    false
}

/// Circular RAM PCM buffer for a single stereo 48kHz 16-bit audio track (game, mic, or Discord).
#[derive(Debug)]
pub struct AudioTrackRingBuffer {
    pub sample_rate: u32,
    pub channels: u16,
    max_samples: usize,
    samples: VecDeque<i16>,
}

impl AudioTrackRingBuffer {
    pub fn new(max_seconds: u32, sample_rate: u32, channels: u16) -> Self {
        let cap_secs = (max_seconds.max(5) as usize) + 2;
        let max_samples = cap_secs * (sample_rate as usize) * (channels as usize);
        Self {
            sample_rate,
            channels,
            max_samples,
            samples: VecDeque::with_capacity(max_samples.min(48_000 * 2 * 10)),
        }
    }

    pub fn set_max_seconds(&mut self, max_seconds: u32) {
        let cap_secs = (max_seconds.max(5) as usize) + 2;
        self.max_samples = cap_secs * (self.sample_rate as usize) * (self.channels as usize);
        while self.samples.len() > self.max_samples {
            self.samples.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    pub fn push_samples(&mut self, pcm: &[i16]) {
        for &s in pcm {
            self.samples.push_back(s);
        }
        if self.samples.len() > self.max_samples {
            let excess = self.samples.len() - self.max_samples;
            self.samples.drain(..excess);
        }
    }

    /// Extracts the last `duration_ms` milliseconds of PCM samples (silence-padded on the left if shorter).
    pub fn extract_last_ms(&self, duration_ms: u64) -> Vec<i16> {
        let frames = ((duration_ms.max(100) as u128 * self.sample_rate as u128) / 1000) as usize;
        let wanted = frames * (self.channels as usize);
        if self.samples.len() >= wanted {
            let skip = self.samples.len() - wanted;
            self.samples.iter().skip(skip).copied().collect()
        } else {
            let mut out = vec![0i16; wanted - self.samples.len()];
            out.extend(self.samples.iter().copied());
            out
        }
    }

    /// Extracts the last `duration_secs` of PCM samples (or silence-padded if shorter).
    pub fn extract_last_seconds(&self, duration_secs: u32) -> Vec<i16> {
        self.extract_last_ms((duration_secs.max(1) as u64) * 1000)
    }

    /// Encodes extracted PCM samples for `duration_ms` into a standard RIFF/WAVE byte buffer.
    pub fn extract_wav_bytes_ms(&self, duration_ms: u64) -> Vec<u8> {
        let pcm = self.extract_last_ms(duration_ms);
        encode_pcm_i16_to_wav(&pcm, self.sample_rate, self.channels)
    }

    /// Encodes extracted PCM samples into a standard RIFF/WAVE byte buffer.
    pub fn extract_wav_bytes(&self, duration_secs: u32) -> Vec<u8> {
        let pcm = self.extract_last_seconds(duration_secs);
        encode_pcm_i16_to_wav(&pcm, self.sample_rate, self.channels)
    }
}

pub fn encode_pcm_i16_to_wav(samples: &[i16], sample_rate: u32, channels: u16) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let byte_rate = sample_rate * (channels as u32) * 2;
    let block_align = channels * 2;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        buf.extend_from_slice(&s.to_le_bytes());
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_ring_buffer_extracts_30s_and_60s_with_keyframe_alignment() {
        let mut rb = VideoRingBuffer::new(60);
        let base = Instant::now();

        // Push 75 seconds of 1-second chunks (keyframe every 2 seconds)
        for sec in 0u64..75 {
            rb.push(EncodedChunk {
                timestamp: base + Duration::from_secs(sec),
                duration_ms: 1000,
                is_keyframe: sec % 2 == 0,
                bytes: vec![sec as u8; 100],
            });
        }

        // Old chunks beyond 62s window were evicted
        assert!(rb.buffered_seconds() <= 63);
        assert!(rb.buffered_seconds() >= 60);

        let short_30 = rb.extract_last_seconds(30).unwrap();
        let long_60 = rb.extract_last_seconds(60).unwrap();

        assert!(short_30.len() >= 30 * 100);
        assert!(short_30.len() <= 32 * 100);
        assert!(long_60.len() >= 60 * 100);
        assert!(long_60.len() > short_30.len());
    }

    #[test]
    fn empty_ring_buffer_returns_error() {
        let rb = VideoRingBuffer::new(60);
        assert!(rb.extract_last_seconds(30).is_err());
    }

    #[test]
    fn audio_ring_buffer_wraps_and_writes_valid_wav() {
        let mut arb = AudioTrackRingBuffer::new(5, 48_000, 2);
        let one_sec = vec![1234i16; 48_000 * 2];
        for _ in 0..8 {
            arb.push_samples(&one_sec);
        }
        let wav = arb.extract_wav_bytes(2);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 2 * 48_000 * 2 * 2);

        let wav_half = arb.extract_wav_bytes_ms(500);
        assert_eq!(wav_half.len(), 44 + 24_000 * 2 * 2);
    }

    #[test]
    fn ts_keyframe_detection_identifies_pat_and_rai() {
        let mut non_kf = vec![0u8; 188];
        non_kf[0] = 0x47;
        non_kf[1] = 0x01; // PID 0x0100
        non_kf[2] = 0x00;
        non_kf[3] = 0x10; // payload only
        assert!(!ts_chunk_contains_keyframe(&non_kf));

        let mut pat = vec![0u8; 188];
        pat[0] = 0x47;
        pat[1] = 0x40; // PID 0x0000 (PAT)
        pat[2] = 0x00;
        pat[3] = 0x10;
        assert!(ts_chunk_contains_keyframe(&pat));

        let mut rai = vec![0u8; 188];
        rai[0] = 0x47;
        rai[1] = 0x01;
        rai[2] = 0x00;
        rai[3] = 0x30; // adaptation + payload
        rai[4] = 0x07; // adaptation field length
        rai[5] = 0x40; // random access indicator
        assert!(ts_chunk_contains_keyframe(&rai));
    }

    #[test]
    fn video_ring_buffer_enforces_hard_ram_byte_cap() {
        let mut rb = VideoRingBuffer::with_max_bytes(60, 2_000);
        let base = Instant::now();
        for i in 0u64..10 {
            rb.push(EncodedChunk {
                timestamp: base + Duration::from_millis(i * 100),
                duration_ms: 100,
                is_keyframe: true,
                bytes: vec![1u8; 500],
            });
        }
        assert!(rb.total_bytes() <= 2_000);
        assert_eq!(rb.chunk_count(), 4);
    }
}
