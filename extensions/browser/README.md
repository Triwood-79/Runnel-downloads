# Runnel browser companion

This optional Manifest V3 extension adds genuine Collect and Collect with note entries for selected text in Chrome/Edge. It requests contextMenus/nativeMessaging/activeTab/scripting; there are no blanket host permissions. DOM access happens only after the user chooses a menu entry. Editable controls and non-HTTP(S) pages are rejected.

## Local development setup (manual)

1. Build and open this checkout's desktop app. Keep it open.
2. In the chosen browser's extensions management page, enable developer mode and load this extensions/browser directory unpacked.
3. Copy the extension ID shown by the browser.
4. In this checkout, run:
   powershell -NoProfile -File scripts/prepare-browser-bridge.ps1 -ExtensionId THE_ACTUAL_32_CHARACTER_ID
5. Open the companion popup and check the local connection. Select text on a test webpage, right-click and choose a Runnel action. The item is not saved until confirmed in the desktop panel.

The script registers only HKCU Chrome/Edge native-messaging host entries and writes an ignored manifest under artifacts/browser-bridge. It refuses to replace a registration owned by a different checkout. It does not enable developer mode, install an extension, launch collection, or upload anything. Chrome and Edge may assign different unpacked extension IDs; register the browser currently being tested. Packaging/multiple installed IDs are future installer work.

Use -WhatIf to inspect registration without writes. Use the same command with -Remove to remove only this checkout's registration. Do not move the executable after registration; the host verifies that it reaches the same executable as the running app.

## Runtime and boundaries

The browser's framed stdio native host relays bounded JSON to a per-user, per-Windows-session named pipe. The pipe rejects remote clients and grants access only to its owner and LocalSystem. The host verifies the server executable before forwarding content. Status and capture requests have explicit success/failure replies; no HTTP service or automatic retries.

The desktop accepts capture only while a supported browser is in front, collection and the browser-menu preference are enabled, and no confirmation/note is already in progress. Original title/URL and a sanitized selection fragment are carried with the draft. Relative links/images are resolved before conversion.

The automatic desktop toolbar is independent of the extension. Turning it off does not disable the browser menu. This extension does not modify Word/WPS/PDF-reader native menus. Installation, actual context-menu integration, input-method behavior and per-browser coverage remain pending user verification.
