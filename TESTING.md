# Alpha verification — December 27, 2026

Windows local development machine, FFmpeg 9.0.2 and Rust 1.98.0.

- `cargo check --offline`: passed.
- `cargo test --offline`: **2 passed, 0 failed** after correcting a small-region blur radius edge case. Synthetic test generated its own 640×360 MP4 + audio, created a WebM proxy, zoom + blur, exported a 1080×1920 MP4 with sound, exported a 480×480 GIF, and extracted a timeline thumbnail.
- `cargo build --offline` debug: passed. Windows executable launched with title Haze Capture.
- `node --check ui/app.js`: passed during initial check.
- No live desktop/window recording, microphone capture, hardware encoder performance or real-device input tracking test was performed. No public recording collected. UI playback and visual parity require additional testing.

This is development alpha source, not a fully validated release. Report reproducible defects with safe, non-sensitive test material.

Companion: [Haze](https://github.com/imnotfisy/Haze).
