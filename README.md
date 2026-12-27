# Haze Studio 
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
Explicit user-selected capture; local project folders under Videos/Haze Studio; no account, ads, telemetry, upload or background recording. Only explicit recording tracks left-click positions when enabled. No text is captured as events, but screen pixels may show sensitive material. Verify privacy blurs before sharing.

## Related project
[Haze](https://github.com/imnotfisy/Haze) — the Windows game launcher. A separate opt-in replay add-on is being developed there.

## Haze design system
Graphite theme, pill controls, window chrome, custom dropdown/context menus, consistent vector icons and lightweight visual-effects mode match the Haze family. See [DESIGN.md](DESIGN.md). The optional UI test uses a mock native bridge, synthetic video and Playwright Core (`npm install --no-save playwright-core`, then `node tools/ui-test.cjs`; set `CHROME_EXE` if needed).

### Timeline and frame transforms
Scrub smoothly with coalesced preview seeks, drag the video within the output canvas, and resize from any of its eight handles. The Scene inspector offers exact X/Y/width/height in percent, free stretch, fit-inside or fill/crop, an optional aspect lock, and reset. The normalized frame geometry is saved in each project and used by the Rust exporter.

### Editing, audio and captions
Mark multiple removed ranges on the cut track, preview playback across them and restore them individually. Audio inspection includes a locally computed waveform and configurable quiet-segment suggestions; one click adds detected quiet periods as recoverable cuts. Import an existing SRT with preview and export retimed subtitle files or burn them into the final video; captions follow trim, speed, and removed intervals. Automatic speech transcription and direct webcam capture are still planned.

### Project compatibility
New projects are created in Videos/Haze Studio and use project.hazestudio.json. Existing Videos/Haze Capture projects and .hazecapture.json files remain readable and keep their original filenames. The app ID stays unchanged to preserve local settings.
