use parking_lot::Mutex;
use shared::{AudioDeviceInfo, AudioDeviceKind};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::encoder::{configure_capture_command, configure_hidden_command};
use crate::error::{CaptureError, CaptureResult};
use crate::ring_buffer::AudioTrackRingBuffer;

/// Enumerates Windows input (microphone) and output audio devices via WASAPI IMMDeviceEnumerator.
#[cfg(windows)]
pub fn list_audio_devices() -> CaptureResult<Vec<AudioDeviceInfo>> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{
        eCapture, eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
        STGM_READ,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| CaptureError::Audio(format!("MMDeviceEnumerator: {e}")))?;

        let mut out = Vec::new();
        for (flow, kind) in [
            (eCapture, AudioDeviceKind::Input),
            (eRender, AudioDeviceKind::Output),
        ] {
            let default_id = enumerator
                .GetDefaultAudioEndpoint(flow, eConsole)
                .ok()
                .and_then(|d| d.GetId().ok())
                .and_then(|pw| {
                    let s = pw.to_string().ok();
                    CoTaskMemFree(Some(pw.0 as *const _));
                    s
                });

            if let Ok(collection) = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) {
                let count = collection.GetCount().unwrap_or(0);
                for idx in 0..count {
                    if let Ok(dev) = collection.Item(idx) {
                        let id = dev
                            .GetId()
                            .ok()
                            .and_then(|pw| {
                                let s = pw.to_string().ok();
                                CoTaskMemFree(Some(pw.0 as *const _));
                                s
                            })
                            .unwrap_or_default();

                        let name = dev
                            .OpenPropertyStore(STGM_READ)
                            .ok()
                            .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName).ok())
                            .and_then(|pv| {
                                PropVariantToStringAlloc(&pv).ok().and_then(|pw| {
                                    let s = pw.to_string().ok();
                                    CoTaskMemFree(Some(pw.0 as *const _));
                                    s
                                })
                            })
                            .unwrap_or_else(|| id.clone());

                        let is_default = default_id.as_deref() == Some(id.as_str());
                        out.push(AudioDeviceInfo {
                            id,
                            name,
                            is_default,
                            kind,
                        });
                    }
                }
            }
        }
        Ok(out)
    }
}

#[cfg(not(windows))]
pub fn list_audio_devices() -> CaptureResult<Vec<AudioDeviceInfo>> {
    Ok(vec![])
}

/// Captures microphone audio natively via WASAPI shared mode into the RAM AudioTrackRingBuffer.
#[cfg(windows)]
pub fn run_wasapi_mic_capture(
    device_id: Option<String>,
    stop_flag: Arc<AtomicBool>,
    buffer: Arc<Mutex<AudioTrackRingBuffer>>,
) -> CaptureResult<()> {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{
        eCapture, eConsole, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| CaptureError::Audio(format!("Enumerator: {e}")))?;

        let device = if let Some(ref id_str) = device_id {
            let wide: Vec<u16> = id_str.encode_utf16().chain(std::iter::once(0)).collect();
            enumerator
                .GetDevice(PCWSTR(wide.as_ptr()))
                .or_else(|_| enumerator.GetDefaultAudioEndpoint(eCapture, eConsole))
        } else {
            enumerator.GetDefaultAudioEndpoint(eCapture, eConsole)
        }
        .map_err(|e| CaptureError::Audio(format!("Mic endpoint: {e}")))?;

        let audio_client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| CaptureError::Audio(format!("Activate mic IAudioClient: {e}")))?;

        let mix_fmt_ptr = audio_client
            .GetMixFormat()
            .map_err(|e| CaptureError::Audio(format!("GetMixFormat: {e}")))?;
        let channels = (*mix_fmt_ptr).nChannels;
        let bits = (*mix_fmt_ptr).wBitsPerSample;
        let src_rate = (*mix_fmt_ptr).nSamplesPerSec.max(8_000);

        audio_client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 10_000_000, 0, mix_fmt_ptr, None)
            .map_err(|e| CaptureError::Audio(format!("Mic Initialize: {e}")))?;
        CoTaskMemFree(Some(mix_fmt_ptr as *const _));

        let capture_client: IAudioCaptureClient = audio_client
            .GetService()
            .map_err(|e| CaptureError::Audio(format!("GetService IAudioCaptureClient: {e}")))?;

        audio_client
            .Start()
            .map_err(|e| CaptureError::Audio(format!("Mic Start: {e}")))?;

        let started_at = std::time::Instant::now();
        let mut pushed_frames: u64 = 0;

        while !stop_flag.load(Ordering::Relaxed) {
            let mut packet_len = capture_client.GetNextPacketSize().unwrap_or(0);
            let mut got_packet = false;
            while packet_len > 0 {
                let mut data_ptr = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                if capture_client
                    .GetBuffer(&mut data_ptr, &mut frames, &mut flags, None, None)
                    .is_ok()
                {
                    let pcm = convert_wasapi_buffer_to_stereo_i16(
                        data_ptr,
                        frames as usize,
                        channels as usize,
                        bits,
                        flags,
                    );
                    let resampled = resample_stereo_i16(&pcm, src_rate, 48_000);
                    pushed_frames += (resampled.len() / 2) as u64;
                    buffer.lock().push_samples(&resampled);
                    let _ = capture_client.ReleaseBuffer(frames);
                    got_packet = true;
                }
                packet_len = capture_client.GetNextPacketSize().unwrap_or(0);
            }
            if !got_packet {
                let expected = (started_at.elapsed().as_secs_f64() * 48_000.0) as u64;
                if expected > pushed_frames + 1200 {
                    let missing = (expected - pushed_frames).min(48_000) as usize;
                    buffer.lock().push_samples(&vec![0i16; missing * 2]);
                    pushed_frames += missing as u64;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let _ = audio_client.Stop();
        Ok(())
    }
}

/// Captures a specific process's audio natively via Windows 10/11 WASAPI Process Loopback
/// (used independently for Game audio and Discord audio — zero VB-Cable / Voicemeeter).
#[cfg(windows)]
pub fn run_wasapi_process_loopback(
    target_pid: u32,
    stop_flag: Arc<AtomicBool>,
    buffer: Arc<Mutex<AudioTrackRingBuffer>>,
) -> CaptureResult<()> {
    use windows::core::{implement, IUnknown, Interface, HRESULT};
    use windows::Win32::Media::Audio::{
        ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
        IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
        IAudioCaptureClient, IAudioClient, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
        AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
        AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
        PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        WAVEFORMATEX,
    };
    use windows::Win32::System::Com::{CoInitializeEx, BLOB, COINIT_MULTITHREADED};
    use windows::Win32::System::Variant::VT_BLOB;

    #[repr(C)]
    struct RawBlobPropVariant {
        vt: u16,
        r1: u16,
        r2: u16,
        r3: u16,
        blob: BLOB,
    }

    #[implement(IActivateAudioInterfaceCompletionHandler)]
    struct ActivationHandler {
        done: Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
    }

    impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationHandler_Impl {
        fn ActivateCompleted(
            &self,
            _activateoperation: Option<&IActivateAudioInterfaceAsyncOperation>,
        ) -> windows::core::Result<()> {
            let (lock, cvar) = &*self.done;
            if let Ok(mut finished) = lock.lock() {
                *finished = true;
                cvar.notify_all();
            }
            Ok(())
        }
    }

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let mut activation_params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: target_pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };

        let raw_prop = RawBlobPropVariant {
            vt: VT_BLOB.0,
            r1: 0,
            r2: 0,
            r3: 0,
            blob: BLOB {
                cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                pBlobData: (&mut activation_params as *mut AUDIOCLIENT_ACTIVATION_PARAMS) as *mut u8,
            },
        };

        let done = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let handler: IActivateAudioInterfaceCompletionHandler = ActivationHandler {
            done: done.clone(),
        }
        .into();

        let op = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&raw_prop as *const RawBlobPropVariant as *const windows_core::PROPVARIANT),
            &handler,
        )
        .map_err(|e| CaptureError::Audio(format!("ActivateAudioInterfaceAsync: {e}")))?;

        // Wait up to 3s for async activation completion
        let (lock, cvar) = &*done;
        let guard = lock.lock().unwrap();
        let _ = cvar.wait_timeout_while(guard, std::time::Duration::from_secs(3), |f| !*f);

        let mut hr = HRESULT(0);
        let mut unk: Option<IUnknown> = None;
        op.GetActivateResult(&mut hr, &mut unk)
            .map_err(|e| CaptureError::Audio(format!("GetActivateResult: {e}")))?;
        hr.ok()
            .map_err(|e| CaptureError::Audio(format!("Process loopback HR: {e}")))?;

        let audio_client: IAudioClient = unk
            .ok_or_else(|| CaptureError::Audio("Null IAudioClient".to_string()))?
            .cast()
            .map_err(|e| CaptureError::Audio(format!("Cast IAudioClient: {e}")))?;

        // Stereo 48kHz 16-bit PCM format
        let wf = WAVEFORMATEX {
            wFormatTag: 1, // WAVE_FORMAT_PCM
            nChannels: 2,
            nSamplesPerSec: 48_000,
            nAvgBytesPerSec: 48_000 * 4,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };

        audio_client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                10_000_000,
                0,
                &wf,
                None,
            )
            .map_err(|e| CaptureError::Audio(format!("Loopback Initialize: {e}")))?;

        let capture_client: IAudioCaptureClient = audio_client
            .GetService()
            .map_err(|e| CaptureError::Audio(format!("Loopback GetService: {e}")))?;

        audio_client
            .Start()
            .map_err(|e| CaptureError::Audio(format!("Loopback Start: {e}")))?;

        let started_at = std::time::Instant::now();
        let mut pushed_frames: u64 = 0;

        while !stop_flag.load(Ordering::Relaxed) {
            let mut packet_len = capture_client.GetNextPacketSize().unwrap_or(0);
            let mut got_packet = false;
            while packet_len > 0 {
                let mut data_ptr = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                if capture_client
                    .GetBuffer(&mut data_ptr, &mut frames, &mut flags, None, None)
                    .is_ok()
                {
                    let pcm = convert_wasapi_buffer_to_stereo_i16(
                        data_ptr,
                        frames as usize,
                        2,
                        16,
                        flags,
                    );
                    pushed_frames += (pcm.len() / 2) as u64;
                    buffer.lock().push_samples(&pcm);
                    let _ = capture_client.ReleaseBuffer(frames);
                    got_packet = true;
                }
                packet_len = capture_client.GetNextPacketSize().unwrap_or(0);
            }
            if !got_packet {
                let expected = (started_at.elapsed().as_secs_f64() * 48_000.0) as u64;
                if expected > pushed_frames + 1200 {
                    let missing = (expected - pushed_frames).min(48_000) as usize;
                    buffer.lock().push_samples(&vec![0i16; missing * 2]);
                    pushed_frames += missing as u64;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let _ = audio_client.Stop();
        Ok(())
    }
}

#[cfg(windows)]
unsafe fn convert_wasapi_buffer_to_stereo_i16(
    data_ptr: *mut u8,
    frames: usize,
    channels: usize,
    bits_per_sample: u16,
    flags: u32,
) -> Vec<i16> {
    // AUDCLNT_BUFFERFLAGS_SILENT = 0x2
    if data_ptr.is_null() || (flags & 0x2) != 0 || channels == 0 {
        return vec![0i16; frames * 2];
    }
    let mut out = Vec::with_capacity(frames * 2);
    if bits_per_sample == 32 {
        let floats = std::slice::from_raw_parts(data_ptr as *const f32, frames * channels);
        for f in 0..frames {
            let l = (floats[f * channels].clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            let r = if channels >= 2 {
                (floats[f * channels + 1].clamp(-1.0, 1.0) * i16::MAX as f32) as i16
            } else {
                l
            };
            out.push(l);
            out.push(r);
        }
    } else {
        let ints = std::slice::from_raw_parts(data_ptr as *const i16, frames * channels);
        for f in 0..frames {
            let l = ints[f * channels];
            let r = if channels >= 2 {
                ints[f * channels + 1]
            } else {
                l
            };
            out.push(l);
            out.push(r);
        }
    }
    out
}

#[cfg(windows)]
fn resample_stereo_i16(pcm: &[i16], src_rate: u32, dst_rate: u32) -> Vec<i16> {
    if src_rate == dst_rate || pcm.len() < 4 {
        return pcm.to_vec();
    }
    let src_frames = pcm.len() / 2;
    let dst_frames = ((src_frames as u64 * dst_rate as u64) / src_rate.max(1) as u64).max(1) as usize;
    let mut out = Vec::with_capacity(dst_frames * 2);
    let ratio = src_rate as f64 / dst_rate as f64;
    for i in 0..dst_frames {
        let pos = i as f64 * ratio;
        let idx = (pos.floor() as usize).min(src_frames.saturating_sub(1));
        let next = (idx + 1).min(src_frames.saturating_sub(1));
        let frac = (pos - idx as f64) as f32;
        let l = pcm[idx * 2] as f32 * (1.0 - frac) + pcm[next * 2] as f32 * frac;
        let r = pcm[idx * 2 + 1] as f32 * (1.0 - frac) + pcm[next * 2 + 1] as f32 * frac;
        out.push(l.clamp(i16::MIN as f32, i16::MAX as f32) as i16);
        out.push(r.clamp(i16::MIN as f32, i16::MAX as f32) as i16);
    }
    out
}

/// Extracts a representative non-black JPEG thumbnail from a video clip using FFmpeg's `thumbnail` filter.
pub fn generate_clip_thumbnail(
    ffmpeg_path: &str,
    video_path: &Path,
    duration_sec: f64,
    thumbnail_path: &Path,
) -> CaptureResult<()> {
    let seek_sec = if duration_sec >= 0.5 {
        (duration_sec * 0.15).clamp(0.2, 5.0)
    } else {
        0.0
    };

    let mut thumb_cmd = Command::new(ffmpeg_path);
    configure_capture_command(&mut thumb_cmd, true);
    thumb_cmd.args([
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-ss",
        &format!("{seek_sec:.3}"),
        "-i",
        &video_path.to_string_lossy(),
        "-vf",
        "thumbnail=n=6,scale=640:-2",
        "-frames:v",
        "1",
        "-q:v",
        "3",
        &thumbnail_path.to_string_lossy(),
    ]);
    let ok = thumb_cmd.status().map(|s| s.success()).unwrap_or(false)
        && std::fs::metadata(thumbnail_path)
            .map(|m| m.len() > 256)
            .unwrap_or(false);

    if !ok {
        let mut fallback = Command::new(ffmpeg_path);
        configure_capture_command(&mut fallback, true);
        fallback.args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-ss",
            "0.0",
            "-i",
            &video_path.to_string_lossy(),
            "-vf",
            "scale=640:-2",
            "-frames:v",
            "1",
            "-q:v",
            "3",
            &thumbnail_path.to_string_lossy(),
        ]);
        let _ = fallback.status();
    }

    Ok(())
}

/// Muxes the extracted MPEG-TS video + 3 isolated WAV tracks into a universal MP4 (`-movflags +faststart`):
/// - Track 1 (default): Full stereo AAC mix (Game + Mic + Discord)
/// - Track 2: Game only AAC
/// - Track 3: Mic only AAC
/// - Track 4: Discord only AAC
/// Also extracts a representative non-black JPEG thumbnail.
pub fn mux_multitrack_clip(
    ffmpeg_path: &str,
    video_ts_path: &Path,
    game_wav_path: &Path,
    mic_wav_path: &Path,
    discord_wav_path: &Path,
    output_mp4_path: &Path,
    thumbnail_path: &Path,
) -> CaptureResult<()> {
    let mut cmd = Command::new(ffmpeg_path);
    configure_capture_command(&mut cmd, true);
    cmd.args([
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-fflags",
        "+genpts",
        "-i",
        &video_ts_path.to_string_lossy(),
        "-i",
        &game_wav_path.to_string_lossy(),
        "-i",
        &mic_wav_path.to_string_lossy(),
        "-i",
        &discord_wav_path.to_string_lossy(),
        "-filter_complex",
        "[1:a][2:a][3:a]amix=inputs=3:duration=longest:dropout_transition=0:normalize=0[mix]",
        "-map",
        "0:v:0",
        "-map",
        "[mix]",
        "-map",
        "1:a:0",
        "-map",
        "2:a:0",
        "-map",
        "3:a:0",
        "-c:v",
        "copy",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-disposition:a:0",
        "default",
        "-metadata:s:a:0",
        "title=Mix",
        "-metadata:s:a:1",
        "title=Jeu",
        "-metadata:s:a:2",
        "title=Micro",
        "-metadata:s:a:3",
        "title=Discord",
        "-avoid_negative_ts",
        "make_zero",
        "-shortest",
        "-movflags",
        "+faststart",
        &output_mp4_path.to_string_lossy(),
    ]);

    let status = cmd.status()?;
    if !status.success() {
        return Err(CaptureError::Ffmpeg(
            "Échec du muxing MP4 multi-piste".to_string(),
        ));
    }

    let _ = generate_clip_thumbnail(ffmpeg_path, output_mp4_path, 15.0, thumbnail_path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring_buffer::encode_pcm_i16_to_wav;

    #[test]
    fn mux_multitrack_clip_keeps_1_to_1_av_duration_and_non_black_thumbnail() {
        // Skip gracefully if ffmpeg/ffprobe are unavailable in the test environment
        let has_ffmpeg = Command::new("ffmpeg")
            .arg("-version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !has_ffmpeg {
            return;
        }

        let dir = std::env::temp_dir().join(format!(
            "clipthat_av_sync_test_{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let ts_path = dir.join("raw.ts");
        let g_path = dir.join("game.wav");
        let m_path = dir.join("mic.wav");
        let d_path = dir.join("disc.wav");
        let mp4_path = dir.join("out.mp4");
        let thumb_path = dir.join("thumb.jpg");

        // Generate a 3-second colorful 60fps testsrc MPEG-TS
        let mut gen = Command::new("ffmpeg");
        configure_hidden_command(&mut gen);
        let status = gen
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=3:size=320x180:rate=60",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "mpegts",
                &ts_path.to_string_lossy(),
            ])
            .status()
            .unwrap();
        assert!(status.success());

        // Generate 3-second stereo 48kHz WAV tracks
        let pcm = vec![0i16; 3 * 48_000 * 2];
        let wav = encode_pcm_i16_to_wav(&pcm, 48_000, 2);
        std::fs::write(&g_path, &wav).unwrap();
        std::fs::write(&m_path, &wav).unwrap();
        std::fs::write(&d_path, &wav).unwrap();

        mux_multitrack_clip(
            "ffmpeg",
            &ts_path,
            &g_path,
            &m_path,
            &d_path,
            &mp4_path,
            &thumb_path,
        )
        .expect("mux_multitrack_clip failed");

        // Verify with ffprobe that video duration and all 4 audio durations match 1:1 (~3.0s)
        let mut probe = Command::new("ffprobe");
        configure_hidden_command(&mut probe);
        let out = probe
            .args([
                "-v",
                "quiet",
                "-print_format",
                "json",
                "-show_streams",
                &mp4_path.to_string_lossy(),
            ])
            .output()
            .unwrap();
        assert!(out.status.success());
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let streams = json["streams"].as_array().unwrap();
        let mut video_dur = None;
        let mut audio_durs = Vec::new();
        for s in streams {
            let dur = s["duration"].as_str().and_then(|d| d.parse::<f64>().ok());
            match s["codec_type"].as_str() {
                Some("video") => video_dur = dur,
                Some("audio") => audio_durs.push(dur.unwrap_or(0.0)),
                _ => {}
            }
        }
        let v_dur = video_dur.expect("video duration missing");
        assert_eq!(audio_durs.len(), 4);
        assert!((v_dur - 3.0).abs() < 0.25, "video_dur={v_dur}");
        for a_dur in audio_durs {
            assert!(
                (v_dur - a_dur).abs() < 0.25,
                "A/V desync: video={v_dur} audio={a_dur}"
            );
        }

        // Verify thumbnail exists and is non-empty
        assert!(std::fs::metadata(&thumb_path).unwrap().len() > 1000);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
