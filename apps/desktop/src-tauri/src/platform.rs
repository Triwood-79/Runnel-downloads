//! Windows x64 native input/clipboard adapter. No polling of clipboard contents.
use reservoir_core::items::Source;
use std::{
    ffi::c_void,
    path::PathBuf,
    ptr, thread,
    time::{Duration, Instant},
};
type Handle = *mut c_void;
#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> Handle;
    #[cfg(test)]
    fn FindWindowW(class: *const u16, title: *const u16) -> Handle;
    fn GetWindowTextW(hwnd: Handle, out: *mut u16, max: i32) -> i32;
    fn GetWindowThreadProcessId(hwnd: Handle, pid: *mut u32) -> u32;
    fn GetAsyncKeyState(key: i32) -> i16;
    fn SendInput(count: u32, input: *const Input, size: i32) -> u32;
    fn OpenClipboard(hwnd: Handle) -> i32;
    fn CloseClipboard() -> i32;
    fn GetClipboardData(format: u32) -> Handle;
    fn GetClipboardSequenceNumber() -> u32;
    fn IsClipboardFormatAvailable(format: u32) -> i32;
    fn RegisterClipboardFormatW(name: *const u16) -> u32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, handle: Handle) -> Handle;
    fn RegisterHotKey(hwnd: Handle, id: i32, modifiers: u32, key: u32) -> i32;
    fn UnregisterHotKey(hwnd: Handle, id: i32) -> i32;
    fn PeekMessageW(message: *mut Message, hwnd: Handle, first: u32, last: u32, remove: u32)
    -> i32;
    fn GetWindowLongPtrW(hwnd: Handle, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: Handle, index: i32, value: isize) -> isize;
    fn ShowWindow(hwnd: Handle, command: i32) -> i32;
    fn SetForegroundWindow(hwnd: Handle) -> i32;
    fn GetCursorPos(point: *mut [i32; 2]) -> i32;
    fn GetTopWindow(hwnd: Handle) -> Handle;
    fn GetWindow(hwnd: Handle, command: u32) -> Handle;
    fn IsWindowVisible(hwnd: Handle) -> i32;
    fn IsIconic(hwnd: Handle) -> i32;
    fn GetClassNameW(hwnd: Handle, out: *mut u16, max: i32) -> i32;
}
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmGetWindowAttribute(hwnd: Handle, attribute: u32, value: *mut c_void, size: u32) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn QueryFullProcessImageNameW(
        handle: Handle,
        flags: u32,
        name: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
    fn GlobalSize(handle: Handle) -> usize;
    fn GlobalLock(handle: Handle) -> *mut c_void;
    fn GlobalUnlock(handle: Handle) -> i32;
    fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    fn GlobalFree(handle: Handle) -> Handle;
}
#[link(name = "shell32")]
unsafe extern "system" {
    fn DragQueryFileW(drop: Handle, index: u32, out: *mut u16, count: u32) -> u32;
    fn ShellExecuteW(
        hwnd: Handle,
        operation: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show: i32,
    ) -> Handle;
}
#[repr(C)]
struct Input {
    kind: u32,
    padding: u32,
    data: [usize; 4],
}
#[repr(C)]
#[derive(Default)]
pub struct Message {
    hwnd: Handle,
    pub message: u32,
    pub wparam: usize,
    lparam: isize,
    time: u32,
    point: [i32; 2],
    private: u32,
}
#[derive(Clone, Default)]
pub struct Foreground {
    pub hwnd: usize,
    pub source: Source,
}
#[derive(Clone, Default)]
pub struct Clipboard {
    pub text: String,
    pub html: Option<Vec<u8>>,
    pub png: Option<Vec<u8>>,
    pub dib: Option<Vec<u8>>,
    pub files: Vec<PathBuf>,
    pub source_url: Option<String>,
    pub sequence: u32,
}
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
fn format(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) }
}
// The caller supplies a validated HTTP(S) URL. Pass it directly to the OS;
// never interpolate a source address into a shell command.
pub fn open_browser(url: &tauri::Url) -> Result<(), String> {
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            wide("open").as_ptr(),
            wide(url.as_str()).as_ptr(),
            ptr::null(),
            ptr::null(),
            1,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err("Browser could not be opened".into())
    }
}

pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}
pub fn foreground() -> Foreground {
    window_context(unsafe { GetForegroundWindow() as usize })
}
fn window_context(hwnd: usize) -> Foreground {
    unsafe {
        let hwnd = hwnd as Handle;
        let mut title = [0u16; 32768];
        let n = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let handle = OpenProcess(0x1000, 0, pid);
        let mut app = String::new();
        if !handle.is_null() {
            let mut name = [0u16; 32768];
            let mut size = name.len() as u32;
            if QueryFullProcessImageNameW(handle, 0, name.as_mut_ptr(), &mut size) != 0 {
                let full = String::from_utf16_lossy(&name[..size as usize]);
                app = full.rsplit('\\').next().unwrap_or("").into();
            }
            CloseHandle(handle);
        }
        let window = String::from_utf16_lossy(&title[..n.max(0) as usize]);
        let title = reservoir_core::capture::clean_title(&window, &app);
        Foreground {
            hwnd: hwnd as usize,
            source: Source {
                app,
                window,
                title,
                ..Default::default()
            },
        }
    }
}

/// Geometry/identity only, in native front-to-back order. Window text is read
/// only for the single window selected later; there is no background history.
#[derive(Clone, Debug)]
pub struct CaptureWindow {
    pub hwnd: usize,
    pub pid: u32,
    pub rect: [i64; 4],
    pub source_allowed: bool,
}
pub fn capture_windows() -> Vec<CaptureWindow> {
    let mut result = Vec::new();
    unsafe {
        let mut hwnd = GetTopWindow(ptr::null_mut());
        for _ in 0..2048 {
            if hwnd.is_null() {
                break;
            }
            if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
                let mut cloaked = 0u32;
                let _ = DwmGetWindowAttribute(hwnd, 14, (&mut cloaked as *mut u32).cast(), 4);
                if cloaked == 0 {
                    if let Some((x, y, w, h)) = window_rect(hwnd as usize) {
                        let mut bounds = [
                            x,
                            y,
                            x.saturating_add_unsigned(w),
                            y.saturating_add_unsigned(h),
                        ];
                        let mut frame = [0i32; 4];
                        if DwmGetWindowAttribute(hwnd, 9, frame.as_mut_ptr().cast(), 16) >= 0
                            && frame[2] > frame[0]
                            && frame[3] > frame[1]
                        {
                            bounds = frame;
                        }
                        let mut class = [0u16; 128];
                        let count = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
                        let class = String::from_utf16_lossy(&class[..count.max(0) as usize]);
                        let allowed = !matches!(
                            class.as_str(),
                            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
                        );
                        let mut pid = 0;
                        GetWindowThreadProcessId(hwnd, &mut pid);
                        result.push(CaptureWindow {
                            hwnd: hwnd as usize,
                            pid,
                            rect: bounds.map(i64::from),
                            source_allowed: allowed,
                        });
                    }
                }
            }
            hwnd = GetWindow(hwnd, 2);
        }
    }
    result
}
fn source_window(windows: &[CaptureWindow], region: [i64; 4]) -> Option<&CaptureWindow> {
    if region[0] >= region[2] || region[1] >= region[3] {
        return None;
    }
    // The first intersecting top-level window must contain the entire selection.
    // A partial overlap means mixed/occluded content; never guess a single source.
    windows
        .iter()
        .find(|w| {
            w.rect[0] < region[2]
                && w.rect[2] > region[0]
                && w.rect[1] < region[3]
                && w.rect[3] > region[1]
        })
        .filter(|w| {
            w.source_allowed
                && w.rect[0] <= region[0]
                && w.rect[1] <= region[1]
                && w.rect[2] >= region[2]
                && w.rect[3] >= region[3]
        })
}

#[cfg(test)]
mod screenshot_source_tests {
    use super::*;
    fn window(hwnd: usize, rect: [i64; 4]) -> CaptureWindow {
        CaptureWindow {
            hwnd,
            pid: 1,
            rect,
            source_allowed: true,
        }
    }
    #[test]
    fn selected_region_uses_visible_window_instead_of_hotkey_focus() {
        let windows = [
            window(10, [800, 0, 1600, 1000]),
            window(20, [0, 0, 800, 1000]),
        ];
        assert_eq!(
            source_window(&windows, [100, 100, 400, 350]).unwrap().hwnd,
            20
        );
    }
    #[test]
    fn mixed_or_occluded_selections_do_not_guess_an_underlying_window() {
        let windows = [
            window(10, [200, 200, 400, 400]),
            window(20, [0, 0, 1000, 1000]),
        ];
        assert!(source_window(&windows, [100, 100, 500, 500]).is_none());
        assert!(source_window(&windows, [300, 300, 700, 700]).is_none());
        assert_eq!(
            source_window(&windows, [210, 210, 350, 350]).unwrap().hwnd,
            10
        );
    }
    #[test]
    fn negative_monitor_coordinates_and_exact_edges_are_supported() {
        let windows = [
            window(10, [-1920, -1080, 0, 0]),
            window(20, [0, 0, 1920, 1080]),
        ];
        assert_eq!(
            source_window(&windows, [-1920, -1080, -10, -10])
                .unwrap()
                .hwnd,
            10
        );
        assert_eq!(source_window(&windows, [0, 0, 300, 300]).unwrap().hwnd, 20);
        assert!(source_window(&windows, [-20, -20, 20, 20]).is_none());
    }
    #[test]
    fn desktop_and_unknown_or_invalid_regions_have_no_app_source() {
        let mut desktop = window(10, [0, 0, 1000, 1000]);
        desktop.source_allowed = false;
        assert!(source_window(&[desktop], [100, 100, 300, 300]).is_none());
        assert!(source_window(&[], [100, 100, 300, 300]).is_none());
        assert!(source_window(&[window(1, [0, 0, 1000, 1000])], [2, 2, 2, 3]).is_none());
    }
}
pub fn screenshot_context(windows: &[CaptureWindow], region: [i64; 4]) -> Option<Foreground> {
    let selected = source_window(windows, region)?;
    if !valid_window(selected.hwnd) {
        return None;
    }
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(selected.hwnd as Handle, &mut pid);
    }
    if pid != selected.pid {
        return None;
    }
    let context = window_context(selected.hwnd);
    (!context.source.app.is_empty()).then_some(context)
}
pub fn restore_focus(hwnd: usize) {
    if valid_window(hwnd) {
        unsafe {
            SetForegroundWindow(hwnd as Handle);
        }
    }
}
pub fn cursor() -> (i32, i32) {
    let mut p = [0, 0];
    unsafe {
        GetCursorPos(&mut p);
    }
    (p[0], p[1])
}
pub fn noactivate(hwnd: usize) -> bool {
    unsafe {
        let h = hwnd as Handle;
        let style = GetWindowLongPtrW(h, -20);
        SetWindowLongPtrW(h, -20, style | 0x08000080);
        GetWindowLongPtrW(h, -20) & 0x08000080 == 0x08000080
    }
}
pub fn show_noactivate(hwnd: usize) {
    unsafe {
        ShowWindow(hwnd as Handle, 4);
    }
}
fn key(vk: u16, up: bool) -> Input {
    let mut input = Input {
        kind: 1,
        padding: 0,
        data: [0; 4],
    };
    unsafe {
        let p = input.data.as_mut_ptr().cast::<u8>();
        p.cast::<u16>().write(vk);
        p.add(4).cast::<u32>().write(if up { 2 } else { 0 });
    }
    input
}
pub fn copy(fg: &Foreground) -> Result<u32, &'static str> {
    let start = Instant::now();
    while [0x10, 0x11, 0x12, 0x5b, 0x5c]
        .iter()
        .any(|k| unsafe { GetAsyncKeyState(*k) } < 0)
    {
        if start.elapsed() >= Duration::from_millis(500) {
            return Err("copy_failed");
        }
        thread::sleep(Duration::from_millis(5));
    }
    if !same_source(fg) {
        return Err("foreground_changed");
    }
    let seq = sequence();
    let inputs = [
        key(0xe8, false),
        key(0xe8, true),
        key(0x12, true),
        key(0x10, true),
        key(0x11, true),
        key(0x11, false),
        key(0x43, false),
        key(0x43, true),
        key(0x11, true),
    ];
    if unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<Input>() as i32,
        )
    } != inputs.len() as u32
    {
        return Err("copy_failed");
    }
    let wait = Instant::now();
    while sequence() == seq && wait.elapsed() < Duration::from_millis(800) {
        if foreground_handle() != fg.hwnd {
            return Err("foreground_changed");
        }
        thread::sleep(Duration::from_millis(5));
    }
    let copied = sequence();
    validate_selected_copy(seq, copied, same_source(fg))?;
    Ok(copied)
}
fn same_source(fg: &Foreground) -> bool {
    let current = foreground();
    fg.hwnd != 0
        && current.hwnd == fg.hwnd
        && !fg.source.app.is_empty()
        && current.source.app.eq_ignore_ascii_case(&fg.source.app)
}
fn validate_selected_copy(
    before: u32,
    after: u32,
    source_unchanged: bool,
) -> Result<(), &'static str> {
    if !source_unchanged {
        return Err("foreground_changed");
    }
    if before == after {
        return Err("no_selection");
    }
    Ok(())
}
pub fn read_selected_clipboard(fg: &Foreground, copied: u32) -> Result<Clipboard, &'static str> {
    if !same_source(fg) {
        return Err("foreground_changed");
    }
    let clipboard = read_clipboard()?;
    validate_copy_receipt(copied, clipboard.sequence, same_source(fg))?;
    Ok(clipboard)
}
fn validate_copy_receipt(
    copied: u32,
    observed: u32,
    source_unchanged: bool,
) -> Result<(), &'static str> {
    if !source_unchanged {
        return Err("foreground_changed");
    }
    if copied != observed {
        return Err("clipboard_changed");
    }
    Ok(())
}
#[cfg(test)]
mod selected_copy_tests {
    use super::*;
    #[test]
    fn unchanged_recent_clipboard_is_never_a_selected_copy() {
        assert_eq!(validate_selected_copy(42, 42, true), Err("no_selection"));
        assert_eq!(
            validate_selected_copy(42, 43, false),
            Err("foreground_changed")
        );
        assert_eq!(validate_selected_copy(u32::MAX, 0, true), Ok(()));
    }
    #[test]
    fn new_copy_cannot_be_replaced_by_a_later_clipboard_or_other_window() {
        assert_eq!(
            validate_copy_receipt(43, 44, true),
            Err("clipboard_changed")
        );
        assert_eq!(
            validate_copy_receipt(43, 43, false),
            Err("foreground_changed")
        );
        assert_eq!(validate_copy_receipt(43, 43, true), Ok(()));
    }
}
struct ClipboardGuard;
impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}
fn open(owner: usize) -> Result<ClipboardGuard, &'static str> {
    for _ in 0..10 {
        if unsafe { OpenClipboard(owner as Handle) } != 0 {
            return Ok(ClipboardGuard);
        }
        thread::sleep(Duration::from_millis(20))
    }
    Err("clipboard_busy")
}
fn bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let h = GetClipboardData(format);
        if h.is_null() {
            return None;
        }
        let size = GlobalSize(h);
        if size == 0 || size > 64 * 1024 * 1024 {
            return None;
        }
        let p = GlobalLock(h);
        if p.is_null() {
            return None;
        }
        let value = std::slice::from_raw_parts(p.cast::<u8>(), size).to_vec();
        GlobalUnlock(h);
        Some(value)
    }
}
fn utf16(bytes: &[u8]) -> String {
    String::from_utf16_lossy(
        &bytes
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .take_while(|v| *v != 0)
            .collect::<Vec<_>>(),
    )
}
pub fn read_clipboard() -> Result<Clipboard, &'static str> {
    let _guard = open(0)?;
    if unsafe { IsClipboardFormatAvailable(format("ExcludeClipboardContentFromMonitorProcessing")) }
        != 0
    {
        return Err("sensitive_clipboard");
    }
    let mut result = Clipboard {
        sequence: sequence(),
        ..Default::default()
    };
    let drop = unsafe { GetClipboardData(15) };
    if !drop.is_null() {
        let count = unsafe { DragQueryFileW(drop, u32::MAX, ptr::null_mut(), 0) }.min(256);
        for i in 0..count {
            let n = unsafe { DragQueryFileW(drop, i, ptr::null_mut(), 0) };
            if n > 32767 {
                continue;
            }
            let mut out = vec![0u16; n as usize + 1];
            unsafe {
                DragQueryFileW(drop, i, out.as_mut_ptr(), n + 1);
            }
            result
                .files
                .push(PathBuf::from(String::from_utf16_lossy(&out[..n as usize])));
        }
    }
    result.text = bytes(13).map(|b| utf16(&b)).unwrap_or_default();
    result.html = bytes(format("HTML Format"));
    result.png = bytes(format("PNG"));
    result.dib = bytes(17).or_else(|| bytes(8));
    // Chromium publishes UTF-8; Firefox's private source format is UTF-16 URL/title.
    result.source_url = bytes(format("Chromium internal source URL"))
        .and_then(|b| String::from_utf8(b).ok())
        .map(|s| s.trim_end_matches('\0').to_owned())
        .or_else(|| {
            bytes(format("text/x-moz-url-priv"))
                .map(|b| utf16(&b).lines().next().unwrap_or("").to_owned())
        });
    Ok(result)
}
fn set_bytes(format: u32, data: &[u8]) -> bool {
    unsafe {
        let handle = GlobalAlloc(0x42, data.len());
        if handle.is_null() {
            return false;
        }
        let p = GlobalLock(handle);
        if p.is_null() {
            GlobalFree(handle);
            return false;
        }
        ptr::copy_nonoverlapping(data.as_ptr(), p.cast::<u8>(), data.len());
        GlobalUnlock(handle);
        if SetClipboardData(format, handle).is_null() {
            GlobalFree(handle);
            return false;
        }
        true
    }
}
pub fn restore_clipboard(
    owner: usize,
    old: &Clipboard,
    expected_sequence: u32,
) -> Result<Option<u32>, &'static str> {
    let _guard = open(owner)?;
    // Never replace a newer clipboard copy made while a capture was being saved.
    if sequence() != expected_sequence {
        return Ok(None);
    }
    if old.text.is_empty() && old.png.is_none() && old.dib.is_none() {
        return Ok(None);
    }
    if unsafe { EmptyClipboard() } == 0 {
        return Err("restore_failed");
    }
    let mut ok = true;
    if !old.text.is_empty() {
        let bytes: Vec<u8> = old
            .text
            .encode_utf16()
            .chain(Some(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        ok &= set_bytes(13, &bytes);
    }
    if let Some(png) = &old.png {
        ok &= set_bytes(format("PNG"), png);
    } else if let Some(dib) = &old.dib {
        ok &= set_bytes(8, dib);
    }
    if ok {
        Ok(Some(sequence()))
    } else {
        Err("restore_failed")
    }
}
pub fn register_hotkey(id: i32, key: reservoir_core::capture::Hotkey) -> bool {
    unsafe { RegisterHotKey(ptr::null_mut(), id, key.modifiers | 0x4000, key.key) != 0 }
}
pub fn unregister_hotkey(id: i32) {
    unsafe {
        UnregisterHotKey(ptr::null_mut(), id);
    }
}
pub fn next_hotkey() -> Option<i32> {
    let mut m = Message::default();
    if unsafe { PeekMessageW(&mut m, ptr::null_mut(), 0x312, 0x312, 1) } != 0 {
        Some(m.wparam as i32)
    } else {
        None
    }
}
pub fn image_png(clip: &Clipboard) -> Result<Vec<u8>, &'static str> {
    use image::ImageFormat;
    use std::io::Cursor;
    let (bytes, format) = if let Some(png) = &clip.png {
        (png.clone(), ImageFormat::Png)
    } else {
        let dib = clip.dib.as_ref().ok_or("image_missing")?;
        let u32at = |at: usize| -> Option<u32> {
            Some(u32::from_le_bytes(dib.get(at..at + 4)?.try_into().ok()?))
        };
        let header = u32at(0).ok_or("invalid_image")? as usize;
        if ![40, 52, 56, 108, 124].contains(&header) || dib.len() < header {
            return Err("invalid_image");
        }
        let bpp = u16::from_le_bytes(dib[14..16].try_into().map_err(|_| "invalid_image")?);
        let compression = u32at(16).ok_or("invalid_image")?;
        let colors = u32at(32).ok_or("invalid_image")? as usize;
        let palette = if bpp <= 8 {
            if colors == 0 { 1usize << bpp } else { colors }
        } else {
            colors
        };
        let masks = if header == 40 {
            match compression {
                3 => 12,
                6 => 16,
                _ => 0,
            }
        } else {
            0
        };
        let offset = 14usize
            .checked_add(header)
            .and_then(|x| x.checked_add(palette.checked_mul(4)?))
            .and_then(|x| x.checked_add(masks))
            .ok_or("invalid_image")?;
        if offset > dib.len() + 14 {
            return Err("invalid_image");
        }
        let mut bmp = Vec::with_capacity(dib.len() + 14);
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&((dib.len() + 14) as u32).to_le_bytes());
        bmp.extend_from_slice(&[0; 4]);
        bmp.extend_from_slice(&(offset as u32).to_le_bytes());
        bmp.extend_from_slice(dib);
        (bmp, ImageFormat::Bmp)
    };
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16000);
    limits.max_image_height = Some(16000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|_| "invalid_image")?;
    let mut out = Cursor::new(Vec::new());
    image
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|_| "invalid_image")?;
    Ok(out.into_inner())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dib_bottom_up_pixels_survive_png_conversion() {
        // 1x2 BGR bitmap, padded rows, bottom blue and top red.
        let mut dib = vec![0u8; 40];
        dib[..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&1i32.to_le_bytes());
        dib[8..12].copy_from_slice(&2i32.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&24u16.to_le_bytes());
        dib.extend_from_slice(&[255, 0, 0, 0, 0, 0, 255, 0]);
        let png = image_png(&Clipboard {
            dib: Some(dib),
            ..Default::default()
        })
        .unwrap();
        let decoded = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(decoded.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(decoded.get_pixel(0, 1).0, [0, 0, 255, 255]);
    }
    #[test]
    fn malformed_dib_fails_without_panic() {
        for len in 0..130 {
            assert!(
                image_png(&Clipboard {
                    dib: Some(vec![255; len]),
                    ..Default::default()
                })
                .is_err()
            );
        }
    }
}

#[cfg(test)]
mod integration_fixture {
    use super::*;
    #[test]
    #[ignore = "Explicit local fixture staging only; never run in ordinary tests"]
    fn stage_native_clipboard_fixture() {
        let mode =
            std::env::var("RESERVOIR_CLIPBOARD_FIXTURE").expect("Explicit fixture mode required");
        let _guard = open(0).unwrap();
        let owned = format("ReservoirM2FixtureOwned");
        let current = bytes(13).map(|b| utf16(&b)).unwrap_or_default();
        let already_owned = unsafe { IsClipboardFormatAvailable(owned) } != 0;
        assert!(
            current.starts_with("Reservoir-M2-") || already_owned,
            "Clipboard is not the owned synthetic fixture; no modification made"
        );
        // Use the app's already-owned HWND so SetClipboardData has a valid owner.
        drop(_guard);
        let window = unsafe { FindWindowW(ptr::null(), wide("Runnel").as_ptr()) };
        assert!(
            !window.is_null(),
            "A foreground window is required for the fixture"
        );
        let _guard = open(window as usize).unwrap();
        assert_ne!(unsafe { EmptyClipboard() }, 0);
        assert!(set_bytes(owned, b"synthetic-only\0"));
        let text = |value: &str| {
            let b: Vec<u8> = value
                .encode_utf16()
                .chain(Some(0))
                .flat_map(u16::to_le_bytes)
                .collect();
            assert!(set_bytes(13, &b));
        };
        match mode.as_str() {
            "text" => text("Reservoir-M2-native-text 中文 café"),
            "html" => {
                text("Reservoir-M2-native-table Tea 12 Coffee 18");
                let body = "<table><thead><tr><th>Name</th><th>Price</th></tr></thead><tbody><tr><th>Tea</th><td>12</td></tr><tr><th>Coffee</th><td>18</td></tr></tbody></table><a href=\"/reference\">Reference</a><img src=\"/image.png\" alt=\"fixture\">";
                let template = "Version:1.0\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\nSourceURL:https://fixture.invalid/guide/\r\n";
                let at = template.len();
                let end = at + body.len();
                let head = template
                    .replace("StartHTML:0000000000", &format!("StartHTML:{at:010}"))
                    .replace("EndHTML:0000000000", &format!("EndHTML:{end:010}"))
                    .replace(
                        "StartFragment:0000000000",
                        &format!("StartFragment:{at:010}"),
                    )
                    .replace("EndFragment:0000000000", &format!("EndFragment:{end:010}"));
                let mut payload = head.into_bytes();
                payload.extend_from_slice(body.as_bytes());
                payload.push(0);
                assert!(set_bytes(format("HTML Format"), &payload));
            }
            "image" => {
                let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([12, 34, 56, 128]));
                let mut out = std::io::Cursor::new(Vec::new());
                image.write_to(&mut out, image::ImageFormat::Png).unwrap();
                assert!(set_bytes(format("PNG"), &out.into_inner()));
            }
            "files" => {
                let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../../artifacts/m2-file-fixtures");
                std::fs::create_dir_all(&root).unwrap();
                let file = root.join("reference-only.txt");
                std::fs::write(&file, b"Reservoir-M2-original-file-unchanged").unwrap();
                let names: Vec<u8> = file
                    .to_string_lossy()
                    .encode_utf16()
                    .chain([0, 0])
                    .flat_map(u16::to_le_bytes)
                    .collect();
                let mut drop = vec![0u8; 20];
                drop[..4].copy_from_slice(&20u32.to_le_bytes());
                drop[16..20].copy_from_slice(&1u32.to_le_bytes());
                drop.extend_from_slice(&names);
                assert!(set_bytes(15, &drop));
            }
            "sensitive" => {
                text("Reservoir-M2-protected-sentinel");
                assert!(set_bytes(
                    format("ExcludeClipboardContentFromMonitorProcessing"),
                    b"1\0"
                ));
            }
            "reset" => text("Reservoir-M2-restore-sentinel"),
            _ => panic!("Unknown explicit fixture mode"),
        }
    }
}

pub fn read_restore_clipboard() -> Result<Clipboard, &'static str> {
    let _guard = open(0)?;
    if unsafe { IsClipboardFormatAvailable(format("ExcludeClipboardContentFromMonitorProcessing")) }
        != 0
    {
        return Err("sensitive_clipboard");
    }
    Ok(Clipboard {
        text: bytes(13).map(|b| utf16(&b)).unwrap_or_default(),
        png: bytes(format("PNG")),
        dib: bytes(17).or_else(|| bytes(8)),
        sequence: sequence(),
        ..Default::default()
    })
}
pub fn escape_pressed() -> bool {
    unsafe { GetAsyncKeyState(0x1b) < 0 }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetWindowRect(hwnd: Handle, rect: *mut [i32; 4]) -> i32;
    fn IsWindow(hwnd: Handle) -> i32;
}
pub fn right_pressed() -> bool {
    unsafe { GetAsyncKeyState(2) < 0 }
}
pub fn left_pressed() -> bool {
    unsafe { GetAsyncKeyState(1) < 0 }
}
pub fn window_rect(hwnd: usize) -> Option<(i32, i32, u32, u32)> {
    if hwnd == 0 {
        return None;
    }
    let mut r = [0; 4];
    if unsafe { GetWindowRect(hwnd as Handle, &mut r) } == 0 || r[2] <= r[0] || r[3] <= r[1] {
        return None;
    }
    Some((r[0], r[1], (r[2] - r[0]) as u32, (r[3] - r[1]) as u32))
}
pub fn cursor_in_window(hwnd: usize) -> bool {
    let (x, y) = cursor();
    window_rect(hwnd)
        .is_some_and(|(l, t, w, h)| x >= l && y >= t && x < l + w as i32 && y < t + h as i32)
}
pub fn set_activation(hwnd: usize, active: bool) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd as Handle, -20);
        SetWindowLongPtrW(
            hwnd as Handle,
            -20,
            if active {
                style & !0x08000000
            } else {
                style | 0x08000000
            },
        );
    }
}
pub fn valid_window(hwnd: usize) -> bool {
    hwnd != 0 && unsafe { IsWindow(hwnd as Handle) } != 0
}
pub fn foreground_handle() -> usize {
    unsafe { GetForegroundWindow() as usize }
}

pub fn hide_window(window: &tauri::WebviewWindow) {
    let _ = window.hide();
    if let Ok(hwnd) = window.hwnd() {
        unsafe {
            ShowWindow(hwnd.0 as Handle, 0);
        }
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowPos(
        hwnd: Handle,
        after: Handle,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
}
pub fn resize_noactivate(hwnd: usize, width: u32, height: u32) {
    unsafe {
        SetWindowPos(
            hwnd as Handle,
            ptr::null_mut(),
            0,
            0,
            width as i32,
            height as i32,
            2 | 4 | 16,
        );
    }
}
/// Keep an owned capture control above its owned full-screen background without taking focus.
pub fn raise_noactivate(hwnd: usize) {
    unsafe {
        SetWindowPos(
            hwnd as Handle,
            -1isize as Handle, // HWND_TOPMOST
            0,
            0,
            0,
            0,
            1 | 2 | 16, // SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE
        );
    }
}

/// Explicit user handoff writes only; never called by the capture observer.
pub fn write_handoff_text(owner: usize, text: &str) -> Result<(), String> {
    let data: Vec<u8> = text
        .encode_utf16()
        .chain(Some(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    write_handoff(owner, 13, &data)
}
fn hdrop_bytes(paths: &[PathBuf]) -> Result<Vec<u8>, String> {
    if paths.is_empty() || paths.len() > 10001 {
        return Err("No attachments available".into());
    }
    let mut data = vec![0u8; 20];
    data[0..4].copy_from_slice(&20u32.to_le_bytes());
    data[16..20].copy_from_slice(&1u32.to_le_bytes());
    for p in paths {
        let name = p.to_str().ok_or("Unsupported file path")?;
        if !p.is_absolute() || name.contains('\0') {
            return Err("Unsupported file path".into());
        }
        data.extend(
            name.encode_utf16()
                .chain(Some(0))
                .flat_map(u16::to_le_bytes),
        );
    }
    data.extend([0u8; 2]);
    Ok(data)
}
pub fn write_handoff_files(owner: usize, paths: &[PathBuf]) -> Result<(), String> {
    write_handoff(owner, 15, &hdrop_bytes(paths)?)
}
/// Publish one clipboard transaction containing the complete text and file list.
/// A text attachment in `paths` preserves the brief in files-first chat composers.
pub fn write_handoff_chat(owner: usize, text: &str, paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return write_handoff_text(owner, text);
    }
    let text: Vec<u8> = text
        .encode_utf16()
        .chain(Some(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    let files = hdrop_bytes(paths)?;
    let drop_format = format("Preferred DropEffect");
    if drop_format == 0 {
        return Err("Clipboard unavailable".into());
    }
    // Allocate every payload before replacing the user's clipboard.
    let mut prepared = Vec::new();
    for (kind, data) in [
        (13, text.as_slice()),
        (15, files.as_slice()),
        (drop_format, &1u32.to_le_bytes()),
    ] {
        prepared.push((kind, HandoffMemory::new(data)?));
    }
    let _guard = open(owner).map_err(str::to_string)?;
    if unsafe { EmptyClipboard() } == 0 {
        return Err("Clipboard unavailable".into());
    }
    for (kind, data) in &mut prepared {
        if unsafe { SetClipboardData(*kind, data.0) }.is_null() {
            // Never leave a partial text-only/file-only handoff available after failure.
            unsafe {
                EmptyClipboard();
            }
            return Err("Clipboard unavailable".into());
        }
        data.0 = ptr::null_mut(); // Clipboard owns successful handles.
    }
    Ok(())
}
struct HandoffMemory(Handle);
impl HandoffMemory {
    fn new(data: &[u8]) -> Result<Self, String> {
        unsafe {
            let handle = GlobalAlloc(0x42, data.len());
            if handle.is_null() {
                return Err("Clipboard unavailable".into());
            }
            let owned = Self(handle);
            let pointer = GlobalLock(handle);
            if pointer.is_null() {
                return Err("Clipboard unavailable".into());
            }
            ptr::copy_nonoverlapping(data.as_ptr(), pointer.cast::<u8>(), data.len());
            GlobalUnlock(handle);
            Ok(owned)
        }
    }
}
impl Drop for HandoffMemory {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                GlobalFree(self.0);
            }
        }
    }
}
fn write_handoff(owner: usize, format_id: u32, data: &[u8]) -> Result<(), String> {
    let _guard = open(owner).map_err(str::to_string)?;
    if unsafe { EmptyClipboard() } == 0 {
        return Err("Clipboard unavailable".into());
    }
    if !set_bytes(format_id, data) {
        return Err("Clipboard unavailable".into());
    }
    if format_id == 15 {
        let _ = set_bytes(format("Preferred DropEffect"), &1u32.to_le_bytes());
    }
    Ok(())
}
pub fn open_pack_folder(path: &std::path::Path) -> Result<(), String> {
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            wide("open").as_ptr(),
            wide(&path.to_string_lossy()).as_ptr(),
            ptr::null(),
            ptr::null(),
            1,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err("Folder unavailable".into())
    }
}
#[cfg(test)]
mod handoff_tests {
    use super::*;
    #[test]
    fn file_drop_is_wide_double_terminated_and_copy_only_payload() {
        let p = PathBuf::from(r"C:\fixture\中文 picture.png");
        let b = hdrop_bytes(&[p.clone()]).unwrap();
        assert_eq!(&b[0..4], &20u32.to_le_bytes());
        assert_eq!(&b[16..20], &1u32.to_le_bytes());
        assert!(b.ends_with(&[0, 0, 0, 0]));
        assert_eq!(utf16(&b[20..]), p.to_string_lossy());
        assert!(hdrop_bytes(&[]).is_err());
        assert!(hdrop_bytes(&[PathBuf::from("relative.txt")]).is_err());
    }
}
