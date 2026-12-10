//! Local native-messaging bridge: bounded JSON frames over a per-user/session named pipe.
//! Browser data stays in memory. No listener socket, remote API, or automatic registration.
use crate::{AppState, platform, review};
use reservoir_core::{
    capture::{Kind, excluded_process},
    items::Capture,
};
use serde::{Deserialize, Serialize};
use std::{
    ffi::c_void,
    fs::File,
    io::{Read, Write},
    os::windows::io::{AsRawHandle, FromRawHandle},
    ptr, thread,
    time::{Duration, Instant},
};
use tauri::Manager;
type Handle = *mut c_void;
const LIMIT: usize = 3 * 1024 * 1024;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateNamedPipeW(
        name: *const u16,
        open: u32,
        mode: u32,
        instances: u32,
        out: u32,
        input: u32,
        timeout: u32,
        security: *const Security,
    ) -> Handle;
    fn ConnectNamedPipe(pipe: Handle, overlapped: *mut c_void) -> i32;
    fn DisconnectNamedPipe(pipe: Handle) -> i32;
    fn PeekNamedPipe(
        pipe: Handle,
        buffer: *mut c_void,
        size: u32,
        read: *mut u32,
        available: *mut u32,
        left: *mut u32,
    ) -> i32;
    fn GetLastError() -> u32;
    fn LocalFree(memory: Handle) -> Handle;
    fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
    fn GetNamedPipeServerProcessId(pipe: Handle, pid: *mut u32) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn QueryFullProcessImageNameW(
        process: Handle,
        flags: u32,
        name: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}
#[link(name = "advapi32")]
unsafe extern "system" {
    fn GetUserNameW(name: *mut u16, size: *mut u32) -> i32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        sddl: *const u16,
        revision: u32,
        out: *mut Handle,
        size: *mut u32,
    ) -> i32;
}
#[repr(C)]
struct Security {
    length: u32,
    descriptor: Handle,
    inherit: i32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    v: u8,
    action: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    html: Option<String>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
}
#[derive(Serialize)]
struct Reply {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    paused: Option<bool>,
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn pipe_name() -> Option<String> {
    let mut user = [0u16; 256];
    let mut n = 256;
    let mut session = 0;
    unsafe {
        if GetUserNameW(user.as_mut_ptr(), &mut n) == 0
            || ProcessIdToSessionId(std::process::id(), &mut session) == 0
        {
            return None;
        }
    }
    let name = user[..n.saturating_sub(1) as usize]
        .iter()
        .map(|c| format!("{c:04x}"))
        .collect::<String>();
    Some(format!(r"\\.\pipe\reservoir-capture-{session}-{name}"))
}
fn read_frame(reader: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut header = [0; 4];
    reader.read_exact(&mut header)?;
    let length = u32::from_le_bytes(header) as usize;
    if length == 0 || length > LIMIT {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}
fn write_frame(writer: &mut impl Write, bytes: &[u8]) -> std::io::Result<()> {
    if bytes.len() > LIMIT {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    writer.write_all(&(bytes.len() as u32).to_le_bytes())?;
    writer.write_all(bytes)?;
    writer.flush()
}
fn handle_request(app: &tauri::AppHandle, bytes: &[u8]) -> Reply {
    let result = (|| -> Result<Option<bool>, &'static str> {
        let r: Request = serde_json::from_slice(bytes).map_err(|_| "Invalid request")?;
        if r.v != 1 {
            return Err("Unsupported bridge version");
        }
        let settings = app
            .state::<AppState>()
            .store
            .lock()
            .map_err(|_| "Storage unavailable")?
            .settings()
            .map_err(|_| "Settings unavailable")?;
        if r.action == "status" {
            return Ok(Some(settings.paused));
        }
        if !settings.browser_context_menu {
            return Err("Browser menu is disabled in Runnel settings");
        }
        if settings.paused {
            return Err("Collection is paused");
        }
        if !["collect", "annotate"].contains(&r.action.as_str())
            || r.text.trim().is_empty()
            || r.text.len() > 1024 * 1024
            || r.html.as_ref().is_some_and(|h| h.len() > 2 * 1024 * 1024)
            || r.title.len() > 8192
            || r.url.len() > 16384
        {
            return Err("Unsupported selection");
        }
        if !(r.url.starts_with("https://") || r.url.starts_with("http://")) {
            return Err("This page is not supported");
        }
        let fg = platform::foreground();
        if !["chrome.exe", "msedge.exe"].contains(&fg.source.app.to_ascii_lowercase().as_str())
            || excluded_process(&fg.source.app, &settings.excluded_apps)
        {
            return Err("Keep the source browser in the foreground");
        }
        // Replace only an unchosen automatic toolbar, never an in-progress confirmation or note.
        if review::passive(app) {
            review::dismiss(app, false);
        }
        let mut source = fg.source.clone();
        source.title = r.title;
        source.url = r.url;
        let capture = Capture {
            kind: Kind::Text,
            text: r.text,
            html: r.html,
            png: None,
            file: None,
            note: String::new(),
            topic: settings.current_topic,
            source,
            related_item_id: None,
        };
        review::stage(
            app,
            vec![capture],
            fg,
            false,
            if r.action == "annotate" {
                "note"
            } else {
                "confirm"
            },
        )
        .map_err(|_| "Finish the current collection first")?;
        Ok(None)
    })();
    match result {
        Ok(paused) => Reply {
            ok: true,
            error: None,
            paused,
        },
        Err(e) => Reply {
            ok: false,
            error: Some(e.into()),
            paused: None,
        },
    }
}
pub fn initialize(app: &tauri::AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let Some(name) = pipe_name() else {
            return;
        };
        let mut descriptor = ptr::null_mut();
        // Owner rights + LocalSystem only, and remote clients rejected below.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide("D:P(A;;GA;;;SY)(A;;GA;;;OW)").as_ptr(),
                1,
                &mut descriptor,
                ptr::null_mut(),
            )
        } == 0
        {
            return;
        }
        let security = Security {
            length: std::mem::size_of::<Security>() as u32,
            descriptor,
            inherit: 0,
        };
        let raw = unsafe {
            CreateNamedPipeW(
                wide(&name).as_ptr(),
                3 | 0x00080000,
                1 | 8,
                1,
                LIMIT as u32,
                LIMIT as u32,
                0,
                &security,
            )
        };
        unsafe {
            LocalFree(descriptor);
        }
        if raw as isize == -1 {
            tracing::warn!("browser bridge unavailable");
            return;
        }
        let mut pipe = unsafe { File::from_raw_handle(raw) };
        loop {
            let connected = unsafe { ConnectNamedPipe(raw, ptr::null_mut()) } != 0
                || unsafe { GetLastError() } == 535;
            if !connected {
                thread::sleep(Duration::from_millis(40));
                continue;
            }
            let started = Instant::now();
            let mut bytes = Vec::new();
            let mut expected = None;
            while started.elapsed() < Duration::from_secs(3) {
                let mut available = 0;
                if unsafe {
                    PeekNamedPipe(
                        raw,
                        ptr::null_mut(),
                        0,
                        ptr::null_mut(),
                        &mut available,
                        ptr::null_mut(),
                    )
                } == 0
                {
                    break;
                }
                if available > 0 {
                    let mut part = vec![0; available.min(65536) as usize];
                    match pipe.read(&mut part) {
                        Ok(0) => break,
                        Ok(n) => bytes.extend_from_slice(&part[..n]),
                        Err(_) => break,
                    }
                    if bytes.len() >= 4 && expected.is_none() {
                        let n = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
                        if n == 0 || n > LIMIT {
                            break;
                        }
                        expected = Some(n + 4);
                    }
                    if let Some(n) = expected {
                        if bytes.len() >= n {
                            if bytes.len() == n {
                                let reply = handle_request(&app, &bytes[4..]);
                                if let Ok(out) = serde_json::to_vec(&reply) {
                                    if write_frame(&mut pipe, &out).is_ok() {
                                        // DisconnectNamedPipe discards unread output. Wait for a client ack,
                                        // bounded so an abandoned client cannot hold the bridge forever.
                                        let ack_start = Instant::now();
                                        while ack_start.elapsed() < Duration::from_millis(750) {
                                            let mut available = 0;
                                            if unsafe {
                                                PeekNamedPipe(
                                                    raw,
                                                    ptr::null_mut(),
                                                    0,
                                                    ptr::null_mut(),
                                                    &mut available,
                                                    ptr::null_mut(),
                                                )
                                            } == 0
                                                || available > 0
                                            {
                                                break;
                                            }
                                            thread::sleep(Duration::from_millis(5));
                                        }
                                    }
                                }
                            }
                            break;
                        }
                    }
                }
                thread::sleep(Duration::from_millis(10));
            }
            unsafe {
                DisconnectNamedPipe(raw);
            }
        }
    });
}
fn exchange(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let name = pipe_name().ok_or(std::io::ErrorKind::NotFound)?;
    let mut pipe = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(name)?;
    let mut pid = 0;
    if unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) } == 0 {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let process = unsafe { OpenProcess(0x1000, 0, pid) };
    if process.is_null() {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let mut path = [0u16; 32768];
    let mut n = path.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut n) };
    unsafe {
        CloseHandle(process);
    }
    let same = ok != 0
        && std::env::current_exe()?
            .canonicalize()?
            .to_string_lossy()
            .to_lowercase()
            .trim_start_matches(r"\\?\")
            == String::from_utf16_lossy(&path[..n as usize])
                .to_lowercase()
                .trim_start_matches(r"\\?\");
    if !same {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    write_frame(&mut pipe, bytes)?;
    let start = Instant::now();
    loop {
        let mut available = 0;
        if unsafe {
            PeekNamedPipe(
                pipe.as_raw_handle(),
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                &mut available,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        if available >= 4 {
            let reply = read_frame(&mut pipe)?;
            pipe.write_all(&[1])?;
            return Ok(reply);
        }
        if start.elapsed() > Duration::from_secs(4) {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        thread::sleep(Duration::from_millis(15));
    }
}
pub fn run_native_host_if_requested() -> bool {
    if !std::env::args()
        .skip(1)
        .any(|s| s == "--native-host" || s.starts_with("chrome-extension://"))
    {
        return false;
    }
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    let reply = read_frame(&mut input)
        .and_then(|b| exchange(&b))
        .unwrap_or_else(|error| {
            #[cfg(debug_assertions)]
            eprintln!(
                "Native bridge I/O: {:?}, OS {:?}",
                error.kind(),
                error.raw_os_error()
            );
            br#"{"ok":false,"error":"Open Runnel and check the local browser connection"}"#
                .to_vec()
        });
    let _ = write_frame(&mut output, &reply);
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_frames_are_bounded_and_require_complete_payloads() {
        let mut data = Vec::new();
        write_frame(&mut data, b"test").unwrap();
        assert_eq!(read_frame(&mut &data[..]).unwrap(), b"test");
        assert!(read_frame(&mut &[0, 0, 0, 0][..]).is_err());
        assert!(read_frame(&mut &(LIMIT as u32 + 1).to_le_bytes()[..]).is_err());
        assert!(read_frame(&mut &[4, 0, 0, 0, 1][..]).is_err());
    }
}
