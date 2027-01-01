# ferroui-setup-ui

Optional native FerroUI desktop GUI setup wizard launched automatically by `ferroui setup` when a graphical session is available (falling back cleanly to the local browser wizard or terminal TUI on bare/headless machines).

- Dogfoods FerroUI `ferroui-view` (`rsx!` + reactive signals), OS-matched themes (WinUI 3 on Windows, macOS 26 on macOS, Fluent on Linux), light/dark theme toggle, keyboard navigation, and high-DPI scaling.
- Drives the exact same 6-step `ferroui_setup_core::wizard::WizardState` state machine as the local browser UI and terminal TUI.
- Uses the pure-Rust `vello` renderer by default (no Skia required), with optional `--no-default-features --features skia` or `vello-gpu`.
