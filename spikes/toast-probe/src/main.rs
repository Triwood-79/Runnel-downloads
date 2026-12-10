use std::{ffi::c_void, time::Duration};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> *mut c_void;
    fn GetWindowLongPtrW(hwnd: *mut c_void, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: *mut c_void, index: i32, value: isize) -> isize;
    fn ShowWindow(hwnd: *mut c_void, command: i32) -> i32;
}

const EXSTYLE: i32 = -20;
const NOACTIVATE: isize = 0x08000000;
const TOOLWINDOW: isize = 0x00000080;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct FocusResult {
    foreground_available: bool,
    focus_retained: bool,
    no_activate_style: bool,
    user_typing_acceptance: &'static str,
}

#[tauri::command]
async fn test_toast(app: tauri::AppHandle) -> Result<FocusResult, String> {
    // Gives the tester time to switch to Word and type in a dedicated document.
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(Duration::from_secs(4));
        let toast = app.get_webview_window("toast").ok_or("Toast missing")?;
        let hwnd = toast.hwnd().map_err(|e| e.to_string())?.0 as *mut c_void;
        let before = unsafe { GetForegroundWindow() };
        unsafe { ShowWindow(hwnd, 4); } // SW_SHOWNOACTIVATE
        std::thread::sleep(Duration::from_millis(1500));
        let after = unsafe { GetForegroundWindow() };
        toast.hide().map_err(|e| e.to_string())?;
        Ok(FocusResult {
            foreground_available: !before.is_null(),
            focus_retained: !before.is_null() && before == after,
            no_activate_style: unsafe { GetWindowLongPtrW(hwnd, EXSTYLE) } & NOACTIVATE != 0,
            user_typing_acceptance: "Not automatic: manually verify uninterrupted Word typing five times.",
        })
    }).await.map_err(|e| e.to_string())?
}

fn main() {
    let smoke = std::env::args().any(|a| a == "--smoke");
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![test_toast])
        .setup(move |app| {
            let toast = WebviewWindowBuilder::new(app, "toast", WebviewUrl::App("toast.html".into()))
                .title("Reservoir M0 test toast").inner_size(280.0, 64.0)
                .position(30.0, 30.0).decorations(false).resizable(false)
                .focused(false).focusable(false).skip_taskbar(true).always_on_top(true)
                .visible(false).build()?;
            let hwnd = toast.hwnd()?.0 as *mut c_void;
            let current = unsafe { GetWindowLongPtrW(hwnd, EXSTYLE) };
            unsafe { SetWindowLongPtrW(hwnd, EXSTYLE, current | NOACTIVATE | TOOLWINDOW); }
            let effective = unsafe { GetWindowLongPtrW(hwnd, EXSTYLE) };
            if effective & (NOACTIVATE | TOOLWINDOW) != NOACTIVATE | TOOLWINDOW {
                return Err("Required window styles were not applied".into());
            }
            if smoke {
                println!("PASS: Tauri/WebView2 initialized; hidden toast HWND has NOACTIVATE and TOOLWINDOW. Interactive Word typing is not yet verified.");
                app.handle().exit(0);
            } else {
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("Reservoir M0 focus test").inner_size(680.0, 400.0).build()?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("M0 toast probe initialization failed");
}
