# Runnel brand and compatibility

The approved display name is **Runnel**, a local-first Context Capture & Handoff tool. Reading materials, personal judgment and task context flow toward the user's AI. No Chinese product name is assigned.

## Artwork

The final user-supplied `apps/desktop/src/assets/brand/runnel.svg` is the authoritative native vector master: a #345D4D rounded square with three white water ripples. It supersedes both the original blue/Lucide proposal and the earlier bare green raster logo. The supplied SVG and both 512/1024 PNG masters are copied byte-for-byte; hashes are in `provenance.json`. No recoloring, tracing, added shadows or other redrawing is applied. The same centered icon is used in both themes, native windows, tray and browser companion. Windows ICO and future ICNS exports derive from the supplied 1024 PNG. ICNS is an exported asset, not macOS build acceptance.

## Deliberately stable identities

Keep `com.placeholder.reservoir`, `reservoir.db`, the data/cache directories, `reservoir-desktop.exe`, Rust/npm package names, `.reservoir.local.json`, environment variables, browser native host/pipe names, helper names, the legacy Windows autostart entry key and frozen context formats unchanged. These are technical compatibility identities, not the display brand. The existing manifest generator identifier `Reservoir` remains a wire-format identity accepted by the retained cleanup validator; old material, packs, database rows and historical evidence are never rewritten. New report headings use Runnel.

The executable's Windows product/file description, Tauri productName, window titles, tray tooltip/menu, current UI and documentation use Runnel. Installer artifacts and newly created shortcuts should display Runnel while the executable target stays the same. Replace/re-pin an old taskbar shortcut if Windows caches its former label/icon; never clear user data or the global icon cache.

## Verification

Verify both locales/themes, assets at small sizes, executable and installer metadata/resources, frozen-pack bytes and normal data fingerprints. Windows code signing is unchanged. Installation, clean-machine upgrades and uninstall acceptance remain subject to the existing D098 boundary.

Regenerate derived icons with "python scripts/generate-brand-icons.py" using an existing Pillow environment; do not overwrite the supplied SVG/PNG masters.

## Installer identity retention

The pinned Tauri CLI 2.12.2 NSIS template changes only the legacy uninstall registry identity, vendor/product install-location key and default install folders to their original Reservoir values. ProductName, DisplayName and newly created shortcut names are Runnel; BundleID and executable basename stay unchanged. The template and MIT license are retained with upstream URL/hash. Explicit installer/uninstaller icon paths avoid the generic NSIS icon. No registry migration, installation or uninstall was performed on the normal machine. Old-installed-version upgrade acceptance remains deferred under D098.

## Remaining operating-system checks

The final native and installer executable resources have the supplied icon and Runnel product/file descriptions. Windows may retain cached names/icons when pinning the same executable path. For a portable development checkout, create an explicitly named Runnel shortcut pointing to the stable development executable, with an explicit copy of the approved ICO in a persistent launcher folder, then replace the old taskbar pin through Explorer. Keep that launcher folder across rebuilds. Do not rename the executable, clear the global icon cache or change app identity to refresh a shortcut. Machine-specific launch/pinning acceptance is recorded in the shared handoff and checkpoint237 evidence.

Desktop shortcut creation and installed-version upgrade/uninstall have not been exercised; old installer-created shortcuts can retain their legacy names until that acceptance work.

## Normal Windows launch context

Use `powershell -NoProfile -File scripts/start-normal.ps1` to open an ordinary local build from an automation host. This delegates to the existing Explorer desktop, matching the taskbar shortcut. `-Check` validates the executable and Explorer availability without launching. `-Configuration release` selects the release executable. Do not fall back to starting normal user sessions directly from a packaged host: Windows can present a different AppData store under the same logical path. Keep `RESERVOIR_TEST_DATA_DIR` fixtures separate and never copy normal material into test fixtures. Before any future data recovery, compare counts from the actual Explorer context, preserve both stores and stop if either side contains unreconciled user material.
