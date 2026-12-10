//! Best-effort selection probe on a dedicated COM worker. No clipboard or storage access.
use crate::{AppState, platform, review};
use reservoir_core::{
    capture::{Kind, excluded_process},
    items::Capture,
};
use std::{
    thread,
    time::{Duration, Instant},
};
use tauri::Manager;
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        },
        UI::Accessibility::{
            CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationTextPattern,
            UIA_TextPatternId,
        },
    },
    core::Interface,
};
pub fn initialize(app: &tauri::AppHandle) {
    if cfg!(debug_assertions) && std::env::var("RESERVOIR_TEST_NO_SELECTION").as_deref() == Ok("1")
    {
        return;
    }
    let app = app.clone();
    thread::spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        let Ok(automation): Result<IUIAutomation, _> =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
        else {
            return;
        };
        if let Ok(a) = automation.cast::<IUIAutomation2>() {
            let _ = a.SetConnectionTimeout(250);
            let _ = a.SetTransactionTimeout(250);
        }
        let mut down = false;
        let mut escape = false;
        let mut right = false;
        let mut anchor = (0, 0);
        let mut last_click = Instant::now() - Duration::from_secs(2);
        let mut previous = (0, 0);
        loop {
            let pressed = platform::left_pressed();
            let esc = platform::escape_pressed();
            let r = platform::right_pressed();
            if r && !right && review::passive(&app) {
                review::dismiss(&app, false);
            }
            right = r;
            if pressed && !down {
                anchor = platform::cursor();
                if review::passive(&app)
                    && !platform::cursor_in_window(
                        app.get_webview_window("review")
                            .and_then(|w| w.hwnd().ok())
                            .map(|h| h.0 as usize)
                            .unwrap_or(0),
                    )
                {
                    review::dismiss(&app, false);
                }
            }
            if !pressed && down {
                let now = platform::cursor();
                let dragged = (now.0 - anchor.0).abs() > 4 || (now.1 - anchor.1).abs() > 4;
                let double = last_click.elapsed() < Duration::from_millis(500)
                    && (now.0 - previous.0).abs() < 5
                    && (now.1 - previous.1).abs() < 5;
                last_click = Instant::now();
                previous = now;
                if dragged || double {
                    thread::sleep(Duration::from_millis(180));
                    probe(&app, &automation);
                }
            }
            if esc && !escape {
                if crate::screenshot::awaiting_selection(&app) {
                    crate::screenshot::cancel_active(&app);
                } else if review::choice_ready(&app) {
                    let focus = platform::foreground_handle();
                    let owned = ["screenshot", "review"].iter().any(|label| {
                        app.get_webview_window(label)
                            .and_then(|w| w.hwnd().ok())
                            .is_some_and(|h| h.0 as usize == focus)
                    });
                    review::dismiss(&app, owned);
                }
            }
            review::follow_focus(&app);
            crate::screenshot::follow_focus(&app);
            down = pressed;
            escape = esc;
            thread::sleep(Duration::from_millis(25));
        }
    });
}
unsafe fn selected_text(automation: &IUIAutomation) -> Option<String> {
    unsafe {
        let element = automation.GetFocusedElement().ok()?;
        if element.CurrentIsPassword().ok()?.as_bool() {
            return None;
        }
        let pattern: IUIAutomationTextPattern =
            element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let ranges = pattern.GetSelection().ok()?;
        if ranges.Length().ok()? != 1 {
            return None;
        }
        let text = ranges
            .GetElement(0)
            .ok()?
            .GetText(1024 * 1024)
            .ok()?
            .to_string();
        (!text.trim().is_empty() && text.len() <= 1024 * 1024).then_some(text)
    }
}
unsafe fn probe(app: &tauri::AppHandle, automation: &IUIAutomation) {
    if review::has_pending(app)
        || app
            .get_webview_window("quicknote")
            .is_some_and(|w| w.is_visible().unwrap_or(false))
    {
        return;
    }
    let fg = platform::foreground();
    if fg.hwnd == 0 || fg.source.app.eq_ignore_ascii_case("reservoir-desktop.exe") {
        return;
    }
    let settings = app
        .state::<AppState>()
        .store
        .lock()
        .ok()
        .and_then(|s| s.settings().ok());
    let Some(settings) = settings.filter(|s| {
        s.selection_toolbar && !s.paused && !excluded_process(&fg.source.app, &s.excluded_apps)
    }) else {
        return;
    };
    let Some(text) = (unsafe { selected_text(automation) }) else {
        return;
    };
    if platform::foreground().hwnd != fg.hwnd || platform::left_pressed() {
        return;
    }
    let capture = Capture {
        kind: Kind::Text,
        text,
        html: None,
        png: None,
        file: None,
        note: String::new(),
        topic: settings.current_topic,
        source: fg.source.clone(),
        related_item_id: None,
    };
    let _ = review::stage(app, vec![capture], fg, true, "choice");
}
