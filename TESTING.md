# Alpha verification — December 27, 2026

Windows local development machine, FFmpeg 9.0.2 and Rust 1.98.0.

- `cargo check --offline`: passed.
- `cargo test --offline`: **2 passed, 0 failed** after correcting a small-region blur radius edge case. Synthetic test generated its own 640×360 MP4 + audio, created a WebM proxy, zoom + blur, exported a 1080×1920 MP4 with sound, exported a 480×480 GIF, and extracted a timeline thumbnail.
- `cargo build --offline` debug: passed. Windows executable launched with title Haze Capture.
- `node --check ui/app.js`: passed during initial check.
- No live desktop/window recording, microphone capture, hardware encoder performance or real-device input tracking test was performed. No public recording collected. UI playback and visual parity require additional testing.

This is development alpha source, not a fully validated release. Report reproducible defects with safe, non-sensitive test material.

Companion: [Haze](https://github.com/imnotfisy/Haze).

## Graphite UI validation
A headless Chromium test with a mock Tauri bridge and synthetic WebM verified the Haze palette, icon controls, custom dropdown and Escape/focus restore, custom context menus, zoom duplication/removal/undo, style preset, lightweight mode and viewport-safe placement at 1060×660, with no JS exceptions. Actual WebView2 integration and real capture remain separate validation steps. UI idle work was reduced and thumbnails cached; CPU/RAM improvements have not been benchmarked.

## Motion and editing update
Synthetic regression: independent top, bottom, left, right and corner resize; drag frame, aspect lock, keyboard controls, responsive scrub; normalized frame geometry used in Rust export. Native synthetic tests also exercise arbitrary cuts, retimed SRT burn-in, free/stretch and contain transforms, waveform/silence analysis, SRT parsing and validation. Browser tests also cover the audio/caption inspector using mock Tauri responses. No live capture was performed.

Latest local run: 9 Rust unit tests passed (including 6 audio/caption tests), the six isolated extras tests also passed, the integrated Chromium UI suite and 16 audio/caption inspector checks passed, and the Windows debug executable compiled. Multi-cut + caption rendering was tested on a synthetic fixture including audio. No real desktop or microphone capture, no GPU performance benchmark, and no new OS compatibility claim.
