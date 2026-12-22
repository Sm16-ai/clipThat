use image::imageops::FilterType;
use image::{ImageFormat, RgbaImage};
use parking_lot::Mutex;
use shared::ScreenshotFormat;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::error::{CaptureError, CaptureResult};

#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    /// BGRA8 pixel buffer (4 bytes per pixel)
    pub bgra: Vec<u8>,
}

/// Fast 16x16 grid check to detect completely black/empty WGC frames (e.g. initial or transition frames).
pub fn is_frame_all_black(bgra: &[u8], width: u32, height: u32) -> bool {
    if width == 0 || height == 0 || bgra.len() < (width as usize) * (height as usize) * 4 {
        return true;
    }
    let w = width as usize;
    let h = height as usize;
    let steps_x = 16usize.min(w);
    let steps_y = 16usize.min(h);
    for sy in 0..steps_y {
        let y = (sy * h) / steps_y;
        for sx in 0..steps_x {
            let x = (sx * w) / steps_x;
            let idx = (y * w + x) * 4;
            let b = bgra[idx];
            let g = bgra[idx + 1];
            let r = bgra[idx + 2];
            if r > 4 || g > 4 || b > 4 {
                return false;
            }
        }
    }
    true
}

fn bgra_to_rgba_image(frame: &CapturedFrame) -> CaptureResult<RgbaImage> {
    let mut rgba = Vec::with_capacity(frame.bgra.len());
    for px in frame.bgra.chunks_exact(4) {
        rgba.push(px[2]); // R
        rgba.push(px[1]); // G
        rgba.push(px[0]); // B
        rgba.push(255); // A opaque
    }
    RgbaImage::from_raw(frame.width, frame.height, rgba)
        .ok_or_else(|| CaptureError::Platform("Dimensions de frame invalides".to_string()))
}

/// Saves a BGRA captured game frame directly to PNG or WebP (zero desktop fallback).
pub fn save_screenshot_frame(
    frame: &CapturedFrame,
    output_path: &Path,
    format: ScreenshotFormat,
) -> CaptureResult<()> {
    let img = bgra_to_rgba_image(frame)?;
    let fmt = match format {
        ScreenshotFormat::Png => ImageFormat::Png,
        ScreenshotFormat::Webp => ImageFormat::WebP,
    };
    img.save_with_format(output_path, fmt)
        .map_err(|e| CaptureError::Platform(format!("Échec sauvegarde capture d'écran: {e}")))?;
    Ok(())
}

/// Generates a compact resized JPEG thumbnail (e.g. 640px wide, ~30-60 KB) for gallery cards,
/// avoiding sending multi-megabyte full-resolution PNGs in `/api/media/confirm`.
pub fn save_screenshot_thumbnail(
    frame: &CapturedFrame,
    output_path: &Path,
    max_width: u32,
) -> CaptureResult<()> {
    let img = bgra_to_rgba_image(frame)?;
    let target_w = frame.width.min(max_width.max(64));
    let target_h = ((frame.height as u64 * target_w as u64) / frame.width.max(1) as u64)
        .max(1) as u32;
    let resized = if target_w < frame.width {
        image::imageops::resize(&img, target_w, target_h, FilterType::Triangle)
    } else {
        img
    };
    let rgb = image::DynamicImage::ImageRgba8(resized).to_rgb8();
    rgb.save_with_format(output_path, ImageFormat::Jpeg)
        .map_err(|e| CaptureError::Platform(format!("Échec sauvegarde miniature capture: {e}")))?;
    Ok(())
}

/// Starts a `Windows.Graphics.Capture` session strictly targeting the given game `HWND`,
/// rate-limited to `target_fps` so high-refresh displays (240-500 Hz) never saturate GPU Copy/3D engines.
/// Never falls back to capturing the desktop/monitor.
#[cfg(windows)]
pub fn run_wgc_window_capture<F>(
    hwnd_raw: isize,
    target_fps: u32,
    stop_flag: Arc<AtomicBool>,
    latest_frame: Arc<Mutex<Option<Arc<CapturedFrame>>>>,
    mut on_frame: F,
) -> CaptureResult<()>
where
    F: FnMut(Arc<CapturedFrame>) + Send + 'static,
{
    use windows::core::Interface;
    use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem};
    use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
    use windows::Graphics::DirectX::DirectXPixelFormat;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
        D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
        D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    };
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;
    use windows::Win32::System::WinRT::Direct3D11::{
        CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
    };
    use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);

        let mut d3d_device: Option<ID3D11Device> = None;
        let mut d3d_context: Option<ID3D11DeviceContext> = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d_device),
            None,
            Some(&mut d3d_context),
        )
        .map_err(|e| CaptureError::CaptureBlocked(format!("D3D11CreateDevice: {e}")))?;

        let d3d_device = d3d_device
            .ok_or_else(|| CaptureError::CaptureBlocked("D3D11 device null".to_string()))?;
        let d3d_context = d3d_context
            .ok_or_else(|| CaptureError::CaptureBlocked("D3D11 context null".to_string()))?;

        let dxgi_device: IDXGIDevice = d3d_device
            .cast()
            .map_err(|e| CaptureError::CaptureBlocked(format!("IDXGIDevice cast: {e}")))?;
        let inspectable = CreateDirect3D11DeviceFromDXGIDevice(&dxgi_device)
            .map_err(|e| CaptureError::CaptureBlocked(format!("WinRT D3D11 device: {e}")))?;
        let winrt_device: IDirect3DDevice = inspectable
            .cast()
            .map_err(|e| CaptureError::CaptureBlocked(format!("IDirect3DDevice cast: {e}")))?;

        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .map_err(|e| CaptureError::CaptureBlocked(format!("WGC Interop factory: {e}")))?;

        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        let item: GraphicsCaptureItem = interop
            .CreateForWindow(hwnd)
            .map_err(|e| CaptureError::CaptureBlocked(format!("CreateForWindow failed: {e}")))?;

        let size = item
            .Size()
            .map_err(|e| CaptureError::CaptureBlocked(format!("Item size failed: {e}")))?;
        if size.Width <= 0 || size.Height <= 0 {
            return Err(CaptureError::NoActiveGame);
        }

        let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            size,
        )
        .map_err(|e| CaptureError::CaptureBlocked(format!("FramePool create: {e}")))?;

        let session = frame_pool
            .CreateCaptureSession(&item)
            .map_err(|e| CaptureError::CaptureBlocked(format!("CaptureSession create: {e}")))?;
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetIsCursorCaptureEnabled(true);
        session
            .StartCapture()
            .map_err(|e| CaptureError::CaptureBlocked(format!("StartCapture: {e}")))?;

        let mut staging: Option<ID3D11Texture2D> = None;
        let mut cur_w = 0u32;
        let mut cur_h = 0u32;
        let min_interval = std::time::Duration::from_secs_f64(1.0 / target_fps.clamp(30, 120) as f64);
        let mut last_copy: Option<std::time::Instant> = None;

        while !stop_flag.load(Ordering::Relaxed) {
            match frame_pool.TryGetNextFrame() {
                Ok(frame) => {
                    // Strictly cap GPU CopyResource + Map + memcpy to target_fps (anti 240-500 Hz saturation)
                    let now = std::time::Instant::now();
                    let too_soon = last_copy
                        .map(|prev| now.duration_since(prev) < min_interval)
                        .unwrap_or(false);
                    if too_soon {
                        let _ = frame.Close();
                        continue;
                    }
                    last_copy = Some(now);

                    if let Ok(surface) = frame.Surface() {
                        if let Ok(access) = surface.cast::<IDirect3DDxgiInterfaceAccess>() {
                            if let Ok(src_tex) = access.GetInterface::<ID3D11Texture2D>() {
                                let mut desc = D3D11_TEXTURE2D_DESC::default();
                                src_tex.GetDesc(&mut desc);
                                let w = desc.Width;
                                let h = desc.Height;

                                if staging.is_none() || cur_w != w || cur_h != h {
                                    let mut st_desc = desc;
                                    st_desc.Usage = D3D11_USAGE_STAGING;
                                    st_desc.BindFlags = 0;
                                    st_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                                    st_desc.MiscFlags = 0;
                                    let mut tex_out: Option<ID3D11Texture2D> = None;
                                    if d3d_device
                                        .CreateTexture2D(&st_desc, None, Some(&mut tex_out))
                                        .is_ok()
                                    {
                                        staging = tex_out;
                                        cur_w = w;
                                        cur_h = h;
                                    }
                                }

                                if let Some(ref st_tex) = staging {
                                    d3d_context.CopyResource(st_tex, &src_tex);
                                    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                                    if d3d_context
                                        .Map(st_tex, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                                        .is_ok()
                                    {
                                        let row_bytes = (w * 4) as usize;
                                        let pitch = mapped.RowPitch as usize;
                                        let mut bgra = vec![0u8; row_bytes * h as usize];
                                        let src_ptr = mapped.pData as *const u8;
                                        for y in 0..h as usize {
                                            std::ptr::copy_nonoverlapping(
                                                src_ptr.add(y * pitch),
                                                bgra.as_mut_ptr().add(y * row_bytes),
                                                row_bytes,
                                            );
                                        }
                                        d3d_context.Unmap(st_tex, 0);

                                        let non_black = !is_frame_all_black(&bgra, w, h);
                                        let captured = Arc::new(CapturedFrame {
                                            width: w,
                                            height: h,
                                            bgra,
                                        });
                                        on_frame(captured.clone());
                                        let mut slot = latest_frame.lock();
                                        if non_black || slot.is_none() {
                                            *slot = Some(captured);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    let _ = frame.Close();
                }
                Err(_) => {
                    std::thread::sleep(std::time::Duration::from_millis(4));
                }
            }
        }

        let _ = session.Close();
        let _ = frame_pool.Close();
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn run_wgc_window_capture<F>(
    _hwnd_raw: isize,
    _target_fps: u32,
    _stop_flag: Arc<AtomicBool>,
    _latest_frame: Arc<Mutex<Option<Arc<CapturedFrame>>>>,
    _on_frame: F,
) -> CaptureResult<()>
where
    F: FnMut(Arc<CapturedFrame>) + Send + 'static,
{
    Err(CaptureError::NoActiveGame)
}

/// Captures a single on-demand lossless game frame via WGC (used for `F7` screenshots when
/// continuous video runs on 100% GPU `ddagrab`, keeping 0% WGC overhead between screenshots).
#[cfg(windows)]
pub fn capture_single_wgc_frame(
    hwnd_raw: isize,
    timeout: std::time::Duration,
) -> CaptureResult<CapturedFrame> {
    let stop = Arc::new(AtomicBool::new(false));
    let captured_slot: Arc<Mutex<Option<Arc<CapturedFrame>>>> = Arc::new(Mutex::new(None));
    let fallback_slot: Arc<Mutex<Option<Arc<CapturedFrame>>>> = Arc::new(Mutex::new(None));

    let stop_timer = stop.clone();
    let deadline = std::time::Instant::now() + timeout;
    std::thread::spawn(move || {
        while !stop_timer.load(Ordering::Relaxed) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        stop_timer.store(true, Ordering::Relaxed);
    });

    let stop_cb = stop.clone();
    let fb_cb = fallback_slot.clone();
    let _ = run_wgc_window_capture(hwnd_raw, 60, stop, captured_slot.clone(), move |frame| {
        if !is_frame_all_black(&frame.bgra, frame.width, frame.height) {
            stop_cb.store(true, Ordering::Relaxed);
        } else {
            let mut fb = fb_cb.lock();
            if fb.is_none() {
                *fb = Some(frame);
            }
        }
    });

    if let Some(frame) = captured_slot.lock().clone() {
        return Ok((*frame).clone());
    }
    if let Some(frame) = fallback_slot.lock().clone() {
        return Ok((*frame).clone());
    }
    Err(CaptureError::CaptureBlocked(
        "Impossible de capturer une image du jeu".to_string(),
    ))
}

#[cfg(not(windows))]
pub fn capture_single_wgc_frame(
    _hwnd_raw: isize,
    _timeout: std::time::Duration,
) -> CaptureResult<CapturedFrame> {
    Err(CaptureError::NoActiveGame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_frame_detection_and_thumbnail_generation() {
        let black = vec![0u8; 64 * 64 * 4];
        assert!(is_frame_all_black(&black, 64, 64));

        let mut colored = vec![0u8; 1280 * 720 * 4];
        for px in colored.chunks_exact_mut(4) {
            px[0] = 180; // B
            px[1] = 100; // G
            px[2] = 40; // R
            px[3] = 255;
        }
        assert!(!is_frame_all_black(&colored, 1280, 720));

        let frame = CapturedFrame {
            width: 1280,
            height: 720,
            bgra: colored,
        };
        let tmp = std::env::temp_dir().join(format!(
            "clipthat_test_thumb_{}.jpg",
            uuid::Uuid::new_v4()
        ));
        save_screenshot_thumbnail(&frame, &tmp, 640).expect("save JPEG thumb");
        let meta = std::fs::metadata(&tmp).expect("thumb metadata");
        assert!(meta.len() > 500 && meta.len() < 200_000);
        let _ = std::fs::remove_file(&tmp);
    }
}
