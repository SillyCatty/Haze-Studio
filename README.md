# Haze Capture 
Original, local-first screen recording and editing for Windows, built from scratch in **Rust and Tauri**. A companion to [Haze](https://github.com/imnotfisy/Haze).

> Development alpha 0.1. Not a fork and not a feature-parity claim. Source files and previews remain local unless you explicitly share them.

## What's in this alpha
- User-selected display/window capture using FFmpeg Windows Graphics Capture, a countdown, capture consent, visible border request, pause/resume and local fragmented MP4 segments.
- Optional DirectShow microphone and system-audio device selection, software encoding and optional hardware encoder choices. Real-device capture, device compatibility and hardware encoding still need opt-in validation.
- Rust media engine with probe, WebM proxy, thumbnails and export. The new Tauri editor uses a lightweight WebView with animated inspector tabs, responsive preview, filmstrip and editable/draggable camera zoom blocks.
- Optional click-position zoom generation only while recording and only inside the selected source. No typed text, global key logs or automatic background capture.
- Manual blur rectangles, trim start/end, speed, undo/redo, background color/image, rounded frame, shadow, padding, presets, adaptive 16:9/9:16/1:1 focus crop, denoise/mute.
- MP4 1080p/4K (30/60 FPS) and GIF exports. The original source is never overwritten. Preview effects are approximate; verify the rendered export before sharing.

## Requirements & build
- Windows 10 or 11, Rust MSVC toolchain, Visual Studio C++ Build Tools, WebView2 Runtime.
- FFmpeg/FFprobe with `gfxcapture`, `libx264`, `libvpx` and `libopus` available on PATH. The app does not download codecs or enable recording devices automatically.

```powershell
cd src-tauri
cargo build --release
cargo run
cargo test
```

The test suite uses synthetic media only. It tests proxy, filmstrip thumbnail, project JSON, animated focus/blur, vertical MP4 export with audio and square GIF. It does not record your desktop.

## Roadmap
[Feature roadmap](ROADMAP.md) distinguishes working alpha functionality from planned features and real-device testing.

## Privacy and safety
Explicit user-selected capture; local project folders under Videos/Haze Capture; no account, ads, telemetry, upload or background recording. Only explicit recording tracks left-click positions when enabled. No text is captured as events, but screen pixels may show sensitive material. Verify privacy blurs before sharing.

## Related project
[Haze](https://github.com/imnotfisy/Haze) — the Windows game launcher. A separate opt-in replay add-on is being developed there.

## Haze design system
Graphite theme, pill controls, window chrome, custom dropdown/context menus, consistent vector icons and lightweight visual-effects mode match the Haze family. See [DESIGN.md](DESIGN.md). The optional UI test uses a mock native bridge, synthetic video and Playwright Core (`npm install --no-save playwright-core`, then `node tools/ui-test.cjs`; set `CHROME_EXE` if needed).
