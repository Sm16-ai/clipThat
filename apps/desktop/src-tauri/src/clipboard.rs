use std::path::Path;

/// Copies a local file path to the Windows clipboard as `CF_HDROP` so the user can `Ctrl+V` paste
/// the rendered `< 9.5 MB` MP4 directly into Discord.
#[cfg(windows)]
pub fn copy_file_to_clipboard(path: &Path) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
    };
    use windows::Win32::UI::Shell::DROPFILES;

    const CF_HDROP: u32 = 15;

    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // Strip verbatim `\\?\` prefix if present so Discord/Explorer accept the path cleanly
    let clean_str = abs.to_string_lossy();
    let clean_path = clean_str.strip_prefix(r"\\?\").unwrap_or(&clean_str);

    let mut wide: Vec<u16> = OsStr::new(clean_path).encode_wide().collect();
    wide.push(0); // null-terminate file path
    wide.push(0); // double-null terminate DROPFILES list

    let header_size = std::mem::size_of::<DROPFILES>();
    let total_bytes = header_size + wide.len() * 2;

    unsafe {
        OpenClipboard(None).map_err(|e| format!("OpenClipboard failed: {e}"))?;
        let _ = EmptyClipboard();

        let hglobal = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, total_bytes)
            .map_err(|e| {
                let _ = CloseClipboard();
                format!("GlobalAlloc failed: {e}")
            })?;

        let ptr = GlobalLock(hglobal) as *mut u8;
        if ptr.is_null() {
            let _ = CloseClipboard();
            return Err("GlobalLock returned null".to_string());
        }

        let df = ptr as *mut DROPFILES;
        (*df).pFiles = header_size as u32;
        (*df).fWide = true.into();

        std::ptr::copy_nonoverlapping(
            wide.as_ptr() as *const u8,
            ptr.add(header_size),
            wide.len() * 2,
        );
        let _ = GlobalUnlock(hglobal);

        let res = SetClipboardData(CF_HDROP, HANDLE(hglobal.0));
        let _ = CloseClipboard();
        res.map_err(|e| format!("SetClipboardData failed: {e}"))?;
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn copy_file_to_clipboard(_path: &Path) -> Result<(), String> {
    Ok(())
}
