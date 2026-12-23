# `ferroui-automation`

Fast, cross-platform UI automation, all-input simulation, visual annotation, video recording, and scriptable integration testing framework for **FerroUI** applications.

## Highlights

- **Cross-platform**: Works uniformly on **Headless CI**, **Desktop (macOS, Windows, Linux)**, **Browser (WebAssembly + Chrome CDP)**, **Android (ADB + TCP)**, and **iOS Simulator (`xcrun simctl` + TCP)**.
- **All inputs**: Keyboard (virtual/physical keys, chords, IME text), Mouse (5 buttons, double/right click, drag, wheel), Touch & Multi-Touch (tap, swipe, pinch, rotate), Pen/Stylus (pressure, tilt, twist, barrel button, eraser), Gamepad & Remote (`KeyDeviceType::Gamepad`/`Remote`, XYFocus), and UI Automation patterns (`Invoke`, `Toggle`, `Expand`, `Collapse`, `Select`, `SetValue`, `SetRangeValue`).
- **Native OS backends** (`os` feature): macOS `CGEvent`/`screencapture`, Windows `SendInput`/`BitBlt`, Linux runtime-`dlopen` `libX11`+`libXtst` (`XTest`), plus Android `adb` and iOS `simctl`.
- **Visual testing & media**: Pure-Rust RGBA visual annotations (boxes, spotlights, ripples, arrows, paths, banners), pixel diffing, built-in lossless **APNG** video recording, PNG frame timelines, optional `ffmpeg` MP4 muxing, visual/WCAG audits, and interactive HTML + JSON + JUnit XML reports.
- **Ergonomic syntax**: Fluent Rust DSL (`Session`, `Locator`, `Expect`, input builders), human-readable `.fauto` / JSON portable scripts, and standalone `ferroui-auto` CLI.

See [docs/automation.md](../../docs/automation.md) for full documentation, feature flags, platform guides, and examples.
