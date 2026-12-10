//! M0 probe. Reads only the exact synthetic selection supplied by the caller.
use std::{ffi::c_void, thread, time::{Duration, Instant}};

type Handle = *mut c_void;
#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(window: Handle) -> i32;
    fn CloseClipboard() -> i32;
    fn GetClipboardData(format: u32) -> Handle;
    fn EnumClipboardFormats(format: u32) -> u32;
    fn GetClipboardFormatNameW(format: u32, buffer: *mut u16, count: i32) -> i32;
    fn RegisterClipboardFormatW(name: *const u16) -> u32;
    fn GetClipboardSequenceNumber() -> u32;
    fn GetForegroundWindow() -> Handle;
    fn GetWindowTextW(window: Handle, buffer: *mut u16, count: i32) -> i32;
    fn GetAsyncKeyState(key: i32) -> i16;
    fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
    fn RegisterHotKey(window: Handle, id: i32, modifiers: u32, key: u32) -> i32;
    fn UnregisterHotKey(window: Handle, id: i32) -> i32;
    fn PeekMessageW(message: *mut Message, window: Handle, first: u32, last: u32, remove: u32) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalLock(handle: Handle) -> *const u8;
    fn GlobalUnlock(handle: Handle) -> i32;
    fn GlobalSize(handle: Handle) -> usize;
}

#[repr(C)]
struct Input { kind: u32, padding: u32, data: [usize; 4] }

#[repr(C)]
struct Message { window: Handle, message: u32, wparam: usize, lparam: isize,
                 time: u32, point: [i32; 2], private: u32 }

struct Hotkey;
impl Drop for Hotkey { fn drop(&mut self) { unsafe { UnregisterHotKey(std::ptr::null_mut(), 1); } } }

fn listen_for_hotkey(expected: &str) -> Result<(), &'static str> {
    // ALT | SHIFT | NOREPEAT; binding lives only while this one-shot probe runs.
    if unsafe { RegisterHotKey(std::ptr::null_mut(), 1, 0x4005, 0x43) } == 0 { return Err("test hotkey is occupied"); }
    let _guard = Hotkey;
    println!("Ready: select the dedicated fixture and press Alt+Shift+C ten times; probe expires in 120 seconds.");
    let start = Instant::now();
    let mut attempts = 0;
    while start.elapsed() < Duration::from_secs(120) && attempts < 10 {
        let mut message: Message = unsafe { std::mem::zeroed() };
        if unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0x312, 0x312, 1) } != 0 {
            attempts += 1;
            match copy_in_fixture().and_then(|(ms, changed)| {
                if !changed { return Err("clipboard did not change"); }
                inspect(expected).map(|metadata| format!("{{\"trial\":{attempts},\"copyMilliseconds\":{ms},\"clipboard\":{metadata}}}"))
            }) { Ok(result) => println!("{result}"), Err(error) => println!("{{\"trial\":{attempts},\"error\":{}}}", json(error)) }
        }
        thread::sleep(Duration::from_millis(5));
    }
    println!("Completed {attempts} observed hotkey events; registration released on exit.");
    Ok(())
}

fn key(vk: u16, release: bool) -> Input {
    let mut input = Input { kind: 1, padding: 0, data: [0; 4] };
    // INPUT's union contains KEYBDINPUT at offset 8 on x64.
    unsafe {
        let ptr = input.data.as_mut_ptr().cast::<u8>();
        ptr.cast::<u16>().write(vk);
        ptr.add(4).cast::<u32>().write(if release { 2 } else { 0 });
    }
    input
}

fn json(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"'); out
}

fn read_bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let handle = GetClipboardData(format);
        if handle.is_null() { return None; }
        let size = GlobalSize(handle);
        if size == 0 || size > 1024 * 1024 { return None; }
        let ptr = GlobalLock(handle);
        if ptr.is_null() { return None; }
        let result = std::slice::from_raw_parts(ptr, size).to_vec();
        GlobalUnlock(handle);
        Some(result)
    }
}

struct Clipboard;
impl Drop for Clipboard { fn drop(&mut self) { unsafe { CloseClipboard(); } } }

fn inspect(expected: &str) -> Result<String, &'static str> {
    let mut opened = false;
    for _ in 0..10 {
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 { opened = true; break; }
        thread::sleep(Duration::from_millis(20));
    }
    if !opened { return Err("clipboard busy"); }
    let _guard = Clipboard;
    let text_bytes = read_bytes(13).ok_or("synthetic text missing")?;
    let units: Vec<u16> = text_bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
        .take_while(|u| *u != 0).collect();
    let text = String::from_utf16(&units).map_err(|_| "invalid synthetic text")?;
    if text != expected { return Err("clipboard is not the exact synthetic fixture; refusing further inspection"); }
    let mut format = 0;
    let mut formats = Vec::new();
    loop {
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 { break; }
        let mut buffer = [0u16; 256];
        let len = unsafe { GetClipboardFormatNameW(format, buffer.as_mut_ptr(), 256) };
        let name = if len > 0 { String::from_utf16_lossy(&buffer[..len as usize]) }
            else { format!("standard-format-{format}") };
        formats.push(format!("{{\"id\":{format},\"name\":{}}}", json(&name)));
    }
    let name: Vec<u16> = "HTML Format\0".encode_utf16().collect();
    let html_format = unsafe { RegisterClipboardFormatW(name.as_ptr()) };
    let source = read_bytes(html_format).and_then(|bytes| {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]);
        let html_start = head.lines().find_map(|l| l.strip_prefix("StartHTML:"))?.trim().parse::<usize>().ok()?;
        let header = std::str::from_utf8(bytes.get(..html_start)?).ok()?;
        header.lines().find_map(|l| l.strip_prefix("SourceURL:")).map(str::to_string)
    });
    Ok(format!("{{\"fixtureVerified\":true,\"formats\":[{}],\"sourceUrl\":{}}}",
        formats.join(","), source.as_deref().map(json).unwrap_or_else(|| "null".into())))
}

fn copy_in_fixture() -> Result<(u128, bool), &'static str> {
    let start = Instant::now();
    // The tester activates the fixture. Never move focus from another window.
    let window = unsafe { GetForegroundWindow() };
    let mut title = [0u16; 512];
    let len = unsafe { GetWindowTextW(window, title.as_mut_ptr(), 512) };
    if len <= 0 || !String::from_utf16_lossy(&title[..len as usize]).starts_with("Reservoir M0 isolated fixture") {
        return Err("foreground is not the isolated synthetic fixture");
    }
    while [0x10, 0x11, 0x12].iter().any(|vk| unsafe { GetAsyncKeyState(*vk) } < 0) {
        if start.elapsed() >= Duration::from_millis(500) { break; }
        thread::sleep(Duration::from_millis(5));
    }
    let seq = unsafe { GetClipboardSequenceNumber() };
    let inputs = [key(0xe8, false), key(0xe8, true), key(0x12, true), key(0x10, true),
                  key(0x11, false), key(0x43, false), key(0x43, true), key(0x11, true)];
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<Input>() as i32) };
    if sent != inputs.len() as u32 { return Err("SendInput incomplete"); }
    let wait = Instant::now();
    while unsafe { GetClipboardSequenceNumber() } == seq && wait.elapsed() < Duration::from_millis(400) {
        thread::sleep(Duration::from_millis(5));
    }
    Ok((start.elapsed().as_millis(), unsafe { GetClipboardSequenceNumber() } != seq))
}

fn main() {
    if !cfg!(all(windows, target_pointer_width = "64")) { eprintln!("Windows x64 only"); std::process::exit(2); }
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 || !matches!(args[1].as_str(), "inspect" | "copy" | "hotkey") {
        eprintln!("Usage: clipboard-probe [inspect|copy|hotkey] EXACT_SYNTHETIC_TEXT"); std::process::exit(2);
    }
    if !args[2].starts_with("Reservoir-M0-") { eprintln!("Dedicated fixture required"); std::process::exit(2); }
    if args[1] == "hotkey" {
        if let Err(error) = listen_for_hotkey(&args[2]) { eprintln!("{error}"); std::process::exit(1); }
        return;
    }
    let result = (|| {
        let timing = if args[1] == "copy" { Some(copy_in_fixture()?) } else { None };
        let inspected = inspect(&args[2])?;
        if let Some((ms, changed)) = timing {
            if !changed { return Err("clipboard sequence did not change"); }
            Ok(format!("{{\"copyMilliseconds\":{ms},\"sequenceChanged\":true,\"clipboard\":{inspected}}}"))
        } else { Ok(inspected) }
    })();
    match result { Ok(output) => println!("{output}"), Err(error) => { eprintln!("{error}"); std::process::exit(1); } }
}
