# Alpha verification — December 27, 2026

Windows local development machine, FFmpeg 9.0.2 and Rust 1.98.0.

- `cargo check --offline`: passed.
- `cargo test --offline`: **2 passed, 0 failed** after correcting a small-region blur radius edge case. Synthetic test generated its own 640×360 MP4 + audio, created a WebM proxy, zoom + blur, exported a 1080×1920 MP4 with sound, exported a 480×480 GIF, and extracted a timeline thumbnail.
- `cargo build --offline` debug: passed. Windows executable launched with title Haze Studio.
- `node --check ui/app.js`: passed during initial check.
- No live desktop/window recording, microphone capture, hardware encoder performance or real-device input tracking test was performed. No public recording collected. UI playback and visual parity require additional testing.

This is development alpha source, not a fully validated release. Report reproducible defects with safe, non-sensitive test material.

Companion: [Haze](https://github.com/imnotfisy/Haze).

## Graphite UI validation
A headless Chromium test with a mock Tauri bridge and synthetic WebM verified the Haze palette, icon controls, custom dropdown and Escape/focus restore, custom context menus, zoom duplication/removal/undo, style preset, lightweight mode and viewport-safe placement at 1060×660, with no JS exceptions. Actual WebView2 integration and real capture remain separate validation steps. UI idle work was reduced and thumbnails cached; CPU/RAM improvements have not been benchmarked.

## Motion and editing update
Synthetic regression: independent top, bottom, left, right and corner resize; drag frame, aspect lock, keyboard controls, responsive scrub; normalized frame geometry used in Rust export. Native synthetic tests also exercise arbitrary cuts, retimed SRT burn-in, free/stretch and contain transforms, waveform/silence analysis, SRT parsing and validation. Browser tests also cover the audio/caption inspector using mock Tauri responses. No live capture was performed.

Latest local run: 9 Rust unit tests passed (including 6 audio/caption tests), the six isolated extras tests also passed, the integrated Chromium UI suite and 16 audio/caption inspector checks passed, and the Windows debug executable compiled. Multi-cut + caption rendering was tested on a synthetic fixture including audio. No real desktop or microphone capture, no GPU performance benchmark, and no new OS compatibility claim.

## Recording-first alpha installer update
- Recording UI: actual app-entrypoint Chromium mock verifies no automatic native recording calls on initial launch; FFmpeg dependency gate, source and consent gating, duplicate audio rejection, encoder self-test, canceled countdown, selected window identity and settings, pause/resume, stop into editor, keep-files cancel, start error and failure recovery. No JavaScript exceptions.
- Native opt-in test used an app-created synthetic WPF window, exact PID/HWND/title, no desktop/mic/system input. Two playable 480x300 fragments were captured; pause clock remained stable; resume and stop merged 11.27 s of generated video and created the WebM editor proxy. Generated blue/orange pixel checks passed. The six native recorder tests passed including this opt-in test. Synthetic two-track audio fragment join preserved both tracks. This machine enumerated no DirectShow audio-only devices; physical mic/system audio remain unverified. FFmpeg 9.0.2 with gfxcapture and x264 was detected.
- New editor workflow: manual create/edit/duplicate/delete/search captions, invalid timing validation, Ctrl+Enter save, undo and SRT export callback; peak/RMS display, padded silence cuts, stale audio analysis invalidation and persisted project fields. Six native extras tests, 16 isolated UI checks and full app-entrypoint synthetic editor test passed. Native file dialog interactions remain manual validation.
- Hardware encoder, display-monitor capture, multiple display configurations, physical audio and long real-world session performance are not certified by these tests. The live test is ignored by default; run explicitly with `cargo test --locked capture::tests -- --include-ignored --nocapture` only on a Windows machine with appropriate FFmpeg dependencies and expected synthetic-window consent.

### Integrated menu, animation and layout sweep
`node tools/motion-test.cjs`: 304 assertions passed in the full app entrypoint with recorder and editor extras, using a mocked Tauri bridge. Covered every currently visible custom select menu including grouped display/window and capture audio choices; all five inspector tab transitions; workspace, preview, timeline, background, zoom, cuts, record dialog and caption-input/textarea context menu variants; open/close motion, eight rapid reversal cycles, stable hover geometry, aspect transitions, focus restore, compact 980x620 and 1060x660 layout, lightweight and reduced-motion behavior. No JS exceptions. `node tools/ui-test.cjs` also passed integrated editor/transform/cuts after recorder merge. No native GPU frame-pacing certification.

TS/JS source remains dependency-light, with animation suspension for hidden UI, stationary hitboxes and guarded timeline/popup state changes. Native memory and CPU benchmarks are still planned.

### Final integrated Windows installer
All five UI suites (`ui-test`, `extras-test`, `extras-entry-test`, `recorder-test`, `motion-test`) passed against the final source; the editor fixture explicitly dismisses the new recording-first dialog before importing. Final `cargo test --locked` reported 14 unit tests passed, zero failed, one ignored (the separately passed opt-in synthetic-window test), and six integration tests passed. NSIS packaging produced one Windows x64 setup EXE (~2.05 MiB). A per-user installation to an isolated project test folder succeeded with exit 0; the installed executable opened a Haze Studio window, reported version 0.1.0, and had an extractable 32x32 PE icon from the ten-resolution ICO. The installer remains unsigned and FFmpeg is an external prerequisite. No hardware audio, all-display or GPU performance claim.
