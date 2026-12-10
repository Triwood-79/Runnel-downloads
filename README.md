<p align="center">
  <img src="apps/desktop/src/assets/brand/runnel-512.png" width="80" height="80" alt="">
</p>

<h1 align="center">Runnel</h1>

<p align="center"><strong>A local-first Windows app for collecting context and handing it to your AI.</strong></p>

<p align="center">
  <a href="https://github.com/Triwood-79/runnel/releases/tag/v0.1.1-alpha.3"><strong>Download Windows preview</strong></a>
  · <a href="README.zh-CN.md">简体中文</a>
  · <a href="#develop-and-validate">Build from source</a>
  · <a href="https://github.com/Triwood-79/runnel/issues/new/choose">Give feedback</a>
</p>

## Collect as you work

Save text, screenshots, file references, and quick notes in one inbox. Keep the original excerpt, its source, and your own notes together as you decide what to use.

![The Runnel collection with two cycling notes selected, each showing its original excerpt, a separate note, and a source link](docs/screenshots/collection-en.png)

## Hand off one batch

Select the materials you need, write what you want done, then use **Copy for AI** to bring the batch into your usual chat. You can also export it as a folder for a local agent.

![A Runnel batch showing the task, selected materials, and the Copy for AI button](docs/screenshots/handoff-en.png)

*Both screenshots use fictional sample material. Runnel keeps captures on your device and requires no account or AI API key.*

## Install and first run

Get the Windows x64 preview from [GitHub Releases](https://github.com/Triwood-79/runnel/releases). For bug reports, use [GitHub Issues](https://github.com/Triwood-79/runnel/issues) and include the app version, Windows version and steps with synthetic material. Local packaging writes `Runnel_<version>_x64-setup.exe` under `target/public-release/release/bundle/nsis/`. Check the release notes for the Windows versions and upgrade scenarios verified for that exact installer.

The NSIS installer installs for the current Windows user. It embeds the Microsoft WebView2 bootstrapper. If WebView2 is missing, the bootstrapper needs an internet connection to obtain the Microsoft runtime. Runnel itself has no network client, telemetry or updater. The installer is not a fully offline WebView2 installer. Windows10 22H2+ and Windows11 x64 are target platforms; separate compatibility checks remain required.

An unsigned preview may trigger Windows SmartScreen. Obtain the installer only from a source you trust, check its supplied SHA256, and do not disable Windows security protections. Code signing/reputation is not provided by this preview.

New installations show three getting-started screens: shortcuts, how to hand materials to your AI, and privacy/excluded apps. Save shortcut edits before continuing. Empty shortcuts are disabled. Existing users keep their settings and do not see a forced introduction. Settings → About Runnel → Open getting-started guide lets you review it again.

Closing the main window keeps Runnel in the tray; choose Quit in the tray to stop it. Launch-on-login is optional and off by default for new users. No browser companion is installed automatically.

## Collect

- `Alt+Shift+A` opens the explicit selected-text capture choices. Only confirmation saves a new item.
- The optional automatic selection toolbar is off by default.
- `Ctrl+~` (grave/tilde key below Esc, without Shift) starts screenshot selection; save only after review.
- `Alt+Shift+N` opens a quick thought. Annotation-only capture can be assigned separately.
- Use Settings to record and save your own shortcuts, dimming preference and excluded process names. Password-manager process names are excluded by default for selected-text collection. Protected clipboard content is skipped on that path. Manually choose the scope of screenshots and attached files.
- Collection supports edits, search, topics, file references and image/text previews. Moving an item into the application recycle bin is separate from batch cleanup. There is no automatic emptying.

Selection/copy support varies by application. The optional Chrome/Edge companion and its manually registered native host are described in `extensions/browser/README.md`. It is not a universal application context menu and is not configured by the installer. Remote images and captured HTML are not executed or fetched.

## Batches and AI handoff

Select materials, create a batch and write one free-form request. Sealing freezes exactly those items; later captures stay in Collection. Original text and your notes remain separate. You can revise the request; recopy and resend a revised version. Earlier pack/export directories are retained.

For a chat AI: choose Copy for AI and paste into the chat. If the batch includes attachments, `context.md` contains the full text on clients that accept files without inline text. Check the pasted draft before sending. If an attachment is missing, open the pack folder and add it directly. For a local agent: export to a folder it can access and give it the handoff instruction. File captures remain references to original user files, so the receiving agent needs access. Runnel never sends to AI itself.

Copying and confirming handoff are separate states. Confirm sent only after you have sent the materials. The current product stops at that handoff: continue the work in your AI workflow and second brain. Results do not need to return to Runnel. Ordinary builds hide result import, manual result entry, verification and batch cleanup, and do not poll for receipt files. New context packs omit receipt instructions; local-agent handoff instructions explicitly override receipt requirements in older packs without rewriting those frozen files.

## Deferred result-return workflow

The implemented result import/manual entry/verification/recoverable cleanup workflow is preserved for possible later use, rather than deleted. Existing results, materials, exported packs and reports are retained unchanged. It can return if actual personal use or user feedback establishes a need; no current UI setting asks users to configure it.

The archived implementation remains behind the developer Cargo feature `result-return`. `cargo build --locked --offline -p reservoir-desktop --features result-return` opts into that workflow; the native snapshot automatically exposes the preserved UI and starts the existing bounded receipt monitor. Ordinary builds omit this flag. The protocol, parser, explicit result application, verification and cleanup tests remain in the repository. Core tests cover both modes. No automatic cleanup or return is introduced.

Frozen packet versions remain verifiable/exportable in either mode. Their compatibility manifests retain the old receipt schema descriptor; it is dormant metadata in delivery-only builds. Previously exported files are not rewritten. Do not delete stored results or reset batch states just to simplify the current UI. A prior batch with saved results appears as already sent, while the underlying state is retained.

## Local data, backup and uninstall

Settings → About Runnel shows the actual version; Storage shows the data directory. The unchanged preview application identifier is `com.placeholder.reservoir`, so existing data stays in its current location. Data includes SQLite/WAL files, app-owned assets, packs, reports and logs. Back up the complete data directory while Runnel is quit. Exported folders and referenced original files are separate. No cloud or cross-computer material synchronization is included.

The interactive uninstaller offers an unchecked Delete app data checkbox. Leaving it unchecked preserves local data. If selected, Runnel must be closed; a guarded helper moves only the current user's app-owned data/cache roots to the Windows Recycle Bin. It never accepts arbitrary target paths and has no permanent-delete fallback. Failure stops uninstallation. Silent and update uninstalls preserve data. Exports and user-owned original files outside those roots are kept. A recycled data folder can be restored from Windows Recycle Bin.

## Open-source notices

About contains the bundled complete third-party license/notice text; no internet access is needed to view it. `scripts/generate-notices.cjs` inventories locked frontend runtime and Rust runtime/build dependencies, verifies pinned supplements for crate archives missing license files, and blocks packaging when a text is missing. Source locations and exact versions are included, including the original unmodified MPL-covered components. Bundled Microsoft WebView2 and NSIS build/runtime components have their own terms.

## Develop and validate

Use Windows x64 with Rust's MSVC toolchain, the Visual C++ build tools and Windows SDK, Microsoft WebView2, Node.js 24 and pnpm 11. Install locked front-end dependencies with `pnpm install --frozen-lockfile` and download the locked Rust dependencies with `cargo fetch --locked` before running the offline checks below.

- `pnpm run notices`: generate complete local notices from the locked dependency inventory.
- `pnpm build`: TypeScript and production frontend build.
- `cargo test --workspace --locked --offline`: core/native tests; explicitly ignored real clipboard/screenshot fixtures are not normal tests.
- `powershell -NoProfile -File scripts/build-installer.ps1`: release app and per-user installer. Tauri may fetch portable NSIS/bootstrapper build artifacts into the ignored release target. Rust dependency resolution is offline/locked. The packaging script remaps compiler paths and scans the executable for machine-local paths.
- `powershell -NoProfile -File scripts/check.ps1`: full existing checks.
- Use process-local `RESERVOIR_TEST_DATA_DIR` beneath this checkout's ignored `artifacts/` for native tests. Never point tests at normal captured data.

## Validation and supported scope

The Windows x64 preview has been tested in an isolated Windows 11 desktop and on a fresh hosted Windows runner. Release notes cover each installer's verified behavior. Windows 10 support and wider receiving-app compatibility need more coverage. The optional browser companion requires manual setup.

## License

Runnel's source is available under either the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option. Included third-party components retain their own license and notice terms.
