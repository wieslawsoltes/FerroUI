# FerroUI

[![CI](https://github.com/wieslawsoltes/FerroUI/actions/workflows/ci.yml/badge.svg)](https://github.com/wieslawsoltes/FerroUI/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Community chat](https://img.shields.io/badge/chat-Telegram-26A5E4?logo=telegram&logoColor=white)](https://t.me/+yQ69t8M7xgwyOGZk)

FerroUI is a cross-platform UI framework for Rust. It brings a complete control library, a styled property system with data binding, control themes for five design languages and a GPU composition renderer, and it runs on macOS, Windows, Linux, iOS, Android and in the browser from one code base. An interface is written declaratively in Rust: builders for every control, an `rsx!` macro, fine-grained signals in the manner of SolidJS and Leptos, and React-like components with hooks and a reconciler. It can also be written in XAML that is compiled to Rust when the application is built. Both drive the same controls, themes and bindings and can be mixed in one application.

> **Status: 0.6.0.** `0.6.0` is the current release on crates.io. It adds web fonts on every platform and backend (`@font-face`, the CSS Font Loading API, WOFF and WOFF2), 3D (`Viewport3D` and the Media3D model) drawn on the GPU in every backend with 3D hit testing and interactive 3D elements, more WinUI controls with their WinUI Gallery pages (`TabView`, `ItemsView`, `FlipView`, `TeachingTip`, `PasswordBox`, `SystemBackdropElement` and others), the end of the idiomatic Rust work under the .NET-named API, and smaller executables with no slower start-up; the work of the 0.5.1 milestone is released with it, and it changes parts of the public API ([CHANGELOG.md](CHANGELOG.md), "Migration"). The framework runs on macOS, Windows, Linux (X11, Wayland and the framebuffer), iOS, Android and in the browser. It was verified in continuous integration, in virtual machines, in the iOS simulator and on the Android emulator, not on a range of real devices. Within 0.6 the public API is kept; 0.7.0 may change it. See [Project status](#project-status).

![The ControlCatalog with the WinUI 3 theme on Windows 11, in a window with the Mica backdrop](docs/porting/images/control_catalog_winui_windows.png)

The ControlCatalog sample with the WinUI 3 theme (`ferroui-themes-winui`), its default theme, on Windows 11 with the Mica backdrop. Text is shaped with HarfBuzz and drawn by Skia with the platform's text rendering settings: the contrast and gamma of ClearType on Windows, greyscale antialiasing on a high-density display, and colour emoji (`docs/porting/text-rendering.md`).

| Text on Windows | The same catalog on macOS |
|---|---|
| ![The TextBlock page of the ControlCatalog on Windows: trimming, wrapping, alignment, decorations, inlines and colour emoji](docs/porting/images/control_catalog_winui_text_windows.png) | ![The home page of the ControlCatalog with the WinUI 3 theme on macOS](docs/porting/images/control_catalog_winui_macos.png) |

## Highlights

- **Declarative Rust UI, React-like.** `ferroui-view` writes user interfaces in plain Rust: builders generated for every control and an `rsx!` macro for the tree; fine-grained signals, memos and effects for state; function components with hooks (`use_signal`, `use_effect`, `use_memo`, `use_context`, `use_future`) and a reconciler that patches the controls when a component runs again; keyed lists, error boundaries, suspense and a router; hot reload and an inspector ([below](#declarative-rust-ui), [compared with React](docs/declarative-ui-react.md)).
- **Or in XAML, compiled.** Markup is compiled to Rust source by the build script of a crate, with compiled bindings (`{x:Bind}`) and themes trimmed to what an application uses; it can also be loaded at run time. Rust and XAML views interoperate.
- **A complete control library.** Buttons, text input, items controls with virtualization, menus, pickers, calendar, navigation, pages, dialogs, the TreeDataGrid, charts, rich text, inking and media, with automation peers for the accessibility APIs of the platforms.
- **Themes for five design languages.** WinUI 3, Fluent, Material 3 Expressive, macOS 26 and Simple, for every control, with light and dark variants, on a styling system of selectors, styles, control themes, resources and transitions.
- **GPU rendering.** A compositor with a render loop on its own thread, dirty-region tracking, server-side visuals and composition animations, effects as shaders, and WPF-style 3D. Skia renders through Graphite on Metal, Ganesh on OpenGL, ANGLE, WebGL and Vulkan, or in software; an experimental Vello backend sits behind the same contracts; HarfBuzz shapes text.
- **A full object model.** Styled and direct properties with value priorities, inheritance, coercion and change notification; logical and visual trees; routed events; layout; input, focus and gestures.
- **Data binding and MVVM.** Compiled and reflection-style binding paths, converters, multi-bindings, data validation and templates, with ReactiveUI, DynamicData and Rx as crates of the workspace.
- **Localization.** ProTranslate supplies native translation bindings, live culture switching, RTL, calendars, region and measurement services, generated typed catalogs, 13 translation file formats and a portable catalog editing/AI workflow engine ([guide](docs/protranslate.md)).
- **A visual designer.** [Designer Studio](docs/designer/README.md) is a native designer built on the framework: an artboard with synchronized XAML, layers, editable properties, layout tools, preview stages, prototype flows and keyframe animation, on portable crates for lossless document editing, history, language services and collaboration. Run `cargo run -p designer-studio`.
- **Developer tools.** F12 opens the [developer tools](#developer-tools) on a running application: its trees, the properties of a control and where their values come from, its layout and styles, and the routed events.
- **Small and measured.** Themes and type tables are trimmed to what an application uses, shipped builds abort instead of unwinding, and frame cost, start time and size are held by a local performance gate ([binary size](docs/binary-size.md), [performance notes](docs/porting/desktop-performance.md)).
- **Safe Rust.** The controls, markup, XAML and theme crates contain no `unsafe` code. It is confined to a small part of the object model core and to the rendering, text shaping, platform and interop backends.

## Project status

The state per subsystem is tracked in [docs/porting/CRITICAL-PATH.md](docs/porting/CRITICAL-PATH.md). The checks that still need real hardware or a person at the screen are listed in [docs/porting/manual-verification.md](docs/porting/manual-verification.md). How the framework relates to the projects it grew from, member by member, is in [Origins](#origins).

### Framework

| Area | State |
|---|---|
| Property system, trees, layout, input, styling, resources | Complete, with the test suites of the model it follows |
| Data binding, animation, transitions | Complete |
| Media, text layout, fonts | Complete |
| Portable video, camera and shared textures | Initial modular [FerroUI.Media implementation](docs/media/README.md): shared frame leases, Apple and browser providers; remaining native providers and release gates are unfinished |
| Compositor and render loop | Complete, including composition animations, custom visuals and the import of external GPU objects; the render loop runs on its own thread on the desktop |
| Controls | The control set, including items controls, text input, menus, pickers, calendar, pages, the colour picker, the managed dialogs and automation peers |
| XAML | The run-time loader with its test suites, and compilation of markup to Rust source in build scripts (used by the themes, the dialogs and the ControlCatalog sample); hot reload and parts of the build integration are open |
| Themes | [Android Material 3 Expressive](docs/porting/material-theme.md), [macOS 26](docs/porting/macos26-theme.md), Fluent, Simple and WinUI 3, for every control (WinUI 3: [progress](docs/porting/winui-theme/PROGRESS.md), [deviations](docs/porting/winui-theme/DEVIATIONS.md), [comparison with native WinUI 3](docs/porting/winui-theme-gallery.md)) |
| Skia and HarfBuzz backends | Complete; Skia is the default and reference renderer |
| Developer tools | `ferroui-diagnostics`, attached with F12, with the TreeDataGrid as the property grid |
| Behaviors | The object model of Xaml.Behaviors, the classic triggers and actions, about 330 custom behaviors, events, drag and drop, responsive classes and animations (`ferroui-xaml-behaviors`, [plan and progress](docs/porting/behaviors.md)) |
| Vello backend | Experimental: CPU, hybrid and GPU modes, measured against Skia; open work in [vello-backend.md](docs/porting/vello-backend.md), section 13 |

### Platforms

| Platform | What works | Verified |
|---|---|---|
| macOS | Windows, input, input methods, clipboard, drag and drop, menus, tray icon, storage pickers, native control host, accessibility; Metal (default), OpenGL (with Skia built with `--cfg ferro_skia_apple_ganesh`) and software rendering | CI and the development machine; the storage pickers and a screen reader not exercised |
| Windows | Windows, input, input methods and the input pane, clipboard and drag and drop over OLE, file dialogs, tray icon, native control host, extended client area, UI Automation; rendering in software, through ANGLE, WGL, DirectComposition, Windows.UI.Composition (with blur, acrylic and Mica) and a DXGI swap chain; Vulkan behind the feature `vulkan` | CI (x64 and ARM64) and a Windows 11 ARM64 virtual machine; screen readers and the look of acrylic and Mica on a real desktop not verified |
| WinUI 3 hosting (`ferroui-winui`) | The content in a swap chain panel of a WinUI 3 window, with input, text input, cursors, drag and drop and automation | The smoke run of its sample (rendering, the automation tree, closing) in a virtual machine; input, drag and drop and a UI Automation client not verified |
| Linux, X11 | Windows, input, input methods (XIM, IBus, Fcitx), clipboard, drag and drop, desktop portals, GTK file dialogs, menus and tray icon over D-Bus, session management, native control host, accessibility over AT-SPI; rendering in software, through GLX, EGL and Vulkan | CI under Xvfb and an Ubuntu virtual machine; no screen reader |
| Linux, Wayland | Opt-in, as upstream (platform detection chooses X11): toplevels with server-side or drawn decorations, popups, pointer, keyboard, touch and text input, clipboard and drag and drop, fractional scaling; rendering through shared memory, EGL or a dmabuf swap chain | CI under headless sway and a virtual machine (sway, headless Mutter); a desktop compositor with input and the dmabuf swap chain on a GPU not verified |
| Linux framebuffer | One full-screen view on `/dev/fb0` (software) or on a KMS output (OpenGL through EGL on GBM), with input through `libinput` or the event devices | Virtual devices only (`vkms`, `uinput`) in CI and a virtual machine; not on a board |
| iOS | A view over Metal or OpenGL ES, touch, keyboard and text input, clipboard, storage, native control host, accessibility | The simulator; no signed device build, no VoiceOver |
| Android | A view over EGL, software or Vulkan (feature `vulkan`), touch, keyboard and the input method, lifecycle, clipboard, storage, native control host, accessibility; builds with stable Rust | The emulator (API 36); no device, no TalkBack |
| Browser (WebAssembly) | A view in a web page, rendered with WebGL 2 or a 2D canvas, input, clipboard, storage, native control host; an opt-in build renders from a worker thread | Headless Chrome in CI; other browsers not verified |
| Headless | Windows without a screen for tests, and a VNC server (`ferroui-headless-vnc`) to see and drive an application remotely | Tests; the VNC server with a test client, not with real viewers |

## Requirements

- Rust 1.89 or later (the browser needs 1.93 or later).
- Python 3 for the maintenance scripts (not needed to build).
- The first build downloads a prebuilt Skia for the target, or builds it from source where no prebuilt binary matches (Vulkan on Windows), and builds HarfBuzz from source with a C++ compiler; it can take a while.

Per platform:

| Platform | Needs | Details |
|---|---|---|
| macOS | macOS 11 or later and the Xcode command line tools (the platform compiles an Objective-C++ library) | [apple-opengl.md](docs/porting/apple-opengl.md) for the OpenGL configuration |
| Windows | x64 or ARM64, the MSVC build tools; `libclang` for ANGLE (the default feature `angle`); the feature `vulkan` builds Skia from source. Hosting in WinUI 3 needs the Windows App SDK 1.6 runtime and its bootstrap library beside the executable | [win32-platform.md](docs/porting/win32-platform.md), [winui.md](docs/porting/winui.md) |
| Linux | The development packages of fontconfig and FreeType; the system libraries (Xlib, GTK, GLib, EGL, Vulkan, `libwayland-client`, `libxkbcommon`, `libinput`, `libdrm`, `libgbm`) are opened at run time, none is linked | [x11-platform.md](docs/porting/x11-platform.md), [wayland-platform.md](docs/porting/wayland-platform.md), [linux-framebuffer-platform.md](docs/porting/linux-framebuffer-platform.md) |
| iOS | Xcode with the iOS SDK and the targets `aarch64-apple-ios` and `aarch64-apple-ios-sim`; an application is bundled without an Xcode project (`scripts/ios/bundle.sh`) | [ios-platform.md](docs/porting/ios-platform.md) |
| Android | The Android SDK and NDK, stable Rust with the target `aarch64-linux-android`, API level 26 or later; packaged without Gradle (`scripts/android/apk.sh`) | [android-platform.md](docs/porting/android-platform.md) |
| Browser | The target `wasm32-unknown-emscripten`, Emscripten and the pinned `wasm-bindgen` command-line tool (`scripts/browser/setup.sh` installs them); the opt-in build with threads also needs the pinned nightly toolchain | [browser-platform.md](docs/porting/browser-platform.md) |

## Installation

FerroUI is a set of crates that are released together at one version. A desktop application names the base library, the controls, the desktop entry point and a theme:

```toml
[dependencies]
ferroui-base = "=0.6.0"
ferroui-controls = "=0.6.0"
ferroui-desktop = "=0.6.0"
ferroui-themes-fluent = "=0.6.0"
```

The WinUI 3 theme is the crate `ferroui-themes-winui` (`WinUITheme`), used in place of `ferroui-themes-fluent` or beside it; the facade crate has it as the feature `winui-theme`.

The Android Material 3 Expressive theme is `ferroui-themes-material` (`MaterialTheme`),
available through the facade's `material-theme` feature. Add `.with_material_fonts()`
to the application builder for bundled Roboto, then add `MaterialTheme::new().as_style()`
to the application styles. It provides light/dark color schemes, HCT dynamic palettes,
Material component templates, spring motion, bounded ripples and reduced-motion support.
See the [implementation and fidelity guide](docs/porting/material-theme.md).
Run the gallery with `cargo run -p material-theme-gallery --bin material-theme-gallery`.

An application can also name one dependency instead: the facade crate `ferroui`. It re-exports the common crates under short names (`ferroui::base`, `ferroui::controls`, ...) with a prelude of the types of a minimal application; its default features are the desktop platforms and the Fluent theme, and further features add the Simple theme, XAML loading at run time, the colour picker, Charts, the TreeDataGrid, the dialogs, the Ribbon (`ribbon`), the FerroBoard on-screen keyboard (`board`), the browser platform, the WinUI 3 theme, the Vello backend, the headless platform and the graphics contracts ([docs/release.md](docs/release.md), section 2.1). The facade is MIT; the crates of `board` are Apache-2.0, and `ferroribbon` is MIT with Apache-2.0 portions. In the repository it is used already: `cargo run -p ferroui --example hello`.

The libraries for MVVM applications (Rx, DynamicData, ReactiveUI and their integration with the controls) are crates of the release as well: `ferroui-reactiveui-controls = "=0.6.0"` beside the crates above, or the facade crate with its feature `reactiveui` ([docs/mvvm.md](docs/mvvm.md)).

The declarative API (`ferroui-view` with `ferroui-view-macros`, [docs/declarative-ui.md](docs/declarative-ui.md)) and the developer tools (`ferroui-diagnostics`) are crates of the release too: `ferroui-view = "=0.6.0"` and `ferroui-diagnostics = "=0.6.0"` beside the crates above (the facade has the developer tools as its feature `diagnostics`).

The crates of a release depend on one another at exactly its version, so name the same version for every FerroUI crate, as above. `0.1.0` followed four previews (`0.1.0-preview.1` to `0.1.0-preview.4`), pre-releases in the sense of semantic versioning, which Cargo selects only when they are named, `0.2.0`, `0.3.0`, `0.4.0`, `0.5.0` and `0.6.0` are the next minor versions, and `0.3.0` and `0.4.0` each followed one preview (`0.3.0-preview.1`, `0.4.0-preview.1`). The work towards the next version is published as previews of it; a preview may change any part of the public API. No `0.5.x` release followed `0.5.0`: the work towards it was released in `0.6.0`. The release process is described in [docs/release.md](docs/release.md) and the changes of each release in [CHANGELOG.md](CHANGELOG.md).

The platforms that are not part of platform detection are named by their own crates beside the others: `ferroui-wayland`, `ferroui-linuxframebuffer`, `ferroui-ios`, `ferroui-android`, `ferroui-browser`, `ferroui-winui` and `ferroui-headless-vnc`.

Markup is loaded at run time with `ferroui-markup-xaml-loader` (the feature `xaml` of the facade), or compiled by the build script of the application with `ferroui-build` (a build dependency) against `ferroui-markup-xaml`. The code the markup compiler writes names the crates it calls by their own names, so an application that compiles its markup depends on those crates directly, beside or instead of the facade.

### Crates

<!-- crates-table:begin (generated by scripts/release/readme-crates-table.sh; do not edit) -->

**Core**

| Crate | Description | Version | Downloads | Documentation |
|---|---|---|---|---|
| [`ferroui-ident-macros`](https://crates.io/crates/ferroui-ident-macros) | The macro that joins identifiers inside the declarative macros of FerroUI | [![version](https://img.shields.io/crates/v/ferroui-ident-macros.svg)](https://crates.io/crates/ferroui-ident-macros) | [![downloads](https://img.shields.io/crates/d/ferroui-ident-macros.svg)](https://crates.io/crates/ferroui-ident-macros) | [![docs.rs](https://img.shields.io/docsrs/ferroui-ident-macros)](https://docs.rs/ferroui-ident-macros) |
| [`ferroui-protranslate-core`](https://crates.io/crates/ferroui-protranslate-core) | Framework-independent translation, culture and globalization services for FerroUI | [![version](https://img.shields.io/crates/v/ferroui-protranslate-core.svg)](https://crates.io/crates/ferroui-protranslate-core) | [![downloads](https://img.shields.io/crates/d/ferroui-protranslate-core.svg)](https://crates.io/crates/ferroui-protranslate-core) | [![docs.rs](https://img.shields.io/docsrs/ferroui-protranslate-core)](https://docs.rs/ferroui-protranslate-core) |
| [`ferroui-protranslate-formats`](https://crates.io/crates/ferroui-protranslate-formats) | Loss-aware localization catalog import and export for ProTranslate | [![version](https://img.shields.io/crates/v/ferroui-protranslate-formats.svg)](https://crates.io/crates/ferroui-protranslate-formats) | [![downloads](https://img.shields.io/crates/d/ferroui-protranslate-formats.svg)](https://crates.io/crates/ferroui-protranslate-formats) | [![docs.rs](https://img.shields.io/docsrs/ferroui-protranslate-formats)](https://docs.rs/ferroui-protranslate-formats) |
| [`ferroui-system`](https://crates.io/crates/ferroui-system) | The parts of the .NET base class library that FerroUI and its reusable libraries share: thread-local variables for every target, events, property and collection change notification, cancellation | [![version](https://img.shields.io/crates/v/ferroui-system.svg)](https://crates.io/crates/ferroui-system) | [![downloads](https://img.shields.io/crates/d/ferroui-system.svg)](https://crates.io/crates/ferroui-system) | [![docs.rs](https://img.shields.io/docsrs/ferroui-system)](https://docs.rs/ferroui-system) |
| [`ferroui-base`](https://crates.io/crates/ferroui-base) | The base library of FerroUI: the property system, layout, input, styling, media, text, animation, data binding and the compositor | [![version](https://img.shields.io/crates/v/ferroui-base.svg)](https://crates.io/crates/ferroui-base) | [![downloads](https://img.shields.io/crates/d/ferroui-base.svg)](https://crates.io/crates/ferroui-base) | [![docs.rs](https://img.shields.io/docsrs/ferroui-base)](https://docs.rs/ferroui-base) |
| [`ferroui-media`](https://crates.io/crates/ferroui-media) | Shared frame, event and renderer-host contracts for portable media | [![version](https://img.shields.io/crates/v/ferroui-media.svg)](https://crates.io/crates/ferroui-media) | [![downloads](https://img.shields.io/crates/d/ferroui-media.svg)](https://crates.io/crates/ferroui-media) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media)](https://docs.rs/ferroui-media) |
| [`ferroui-media-camera`](https://crates.io/crates/ferroui-media-camera) | Portable camera discovery, capture sessions and owned photos | [![version](https://img.shields.io/crates/v/ferroui-media-camera.svg)](https://crates.io/crates/ferroui-media-camera) | [![downloads](https://img.shields.io/crates/d/ferroui-media-camera.svg)](https://crates.io/crates/ferroui-media-camera) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-camera)](https://docs.rs/ferroui-media-camera) |
| [`ferroui-media-qr`](https://crates.io/crates/ferroui-media-qr) | Optional offline QR analysis of shared camera frames | [![version](https://img.shields.io/crates/v/ferroui-media-qr.svg)](https://crates.io/crates/ferroui-media-qr) | [![downloads](https://img.shields.io/crates/d/ferroui-media-qr.svg)](https://crates.io/crates/ferroui-media-qr) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-qr)](https://docs.rs/ferroui-media-qr) |
| [`ferroui-media-video`](https://crates.io/crates/ferroui-media-video) | Portable video playback sources, players and playback sessions | [![version](https://img.shields.io/crates/v/ferroui-media-video.svg)](https://crates.io/crates/ferroui-media-video) | [![downloads](https://img.shields.io/crates/d/ferroui-media-video.svg)](https://crates.io/crates/ferroui-media-video) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-video)](https://docs.rs/ferroui-media-video) |
| [`ferroui-reactive`](https://crates.io/crates/ferroui-reactive) | A port of Rx.NET (System.Reactive) for FerroUI: observable sequences, their operators, schedulers, disposables and subjects, independent of the user interface | [![version](https://img.shields.io/crates/v/ferroui-reactive.svg)](https://crates.io/crates/ferroui-reactive) | [![downloads](https://img.shields.io/crates/d/ferroui-reactive.svg)](https://crates.io/crates/ferroui-reactive) | [![docs.rs](https://img.shields.io/docsrs/ferroui-reactive)](https://docs.rs/ferroui-reactive) |
| [`ferroui-dynamic-data`](https://crates.io/crates/ferroui-dynamic-data) | A port of DynamicData for FerroUI: reactive collections, change sets, observable caches and lists with their operators, independent of the user interface | [![version](https://img.shields.io/crates/v/ferroui-dynamic-data.svg)](https://crates.io/crates/ferroui-dynamic-data) | [![downloads](https://img.shields.io/crates/d/ferroui-dynamic-data.svg)](https://crates.io/crates/ferroui-dynamic-data) | [![docs.rs](https://img.shields.io/docsrs/ferroui-dynamic-data)](https://docs.rs/ferroui-dynamic-data) |
| [`ferroui-reactive-testing`](https://crates.io/crates/ferroui-reactive-testing) | A port of Microsoft.Reactive.Testing for ferroui-reactive: the virtual-time test scheduler, recorded notifications, hot and cold test observables and their assertions | [![version](https://img.shields.io/crates/v/ferroui-reactive-testing.svg)](https://crates.io/crates/ferroui-reactive-testing) | [![downloads](https://img.shields.io/crates/d/ferroui-reactive-testing.svg)](https://crates.io/crates/ferroui-reactive-testing) | [![docs.rs](https://img.shields.io/docsrs/ferroui-reactive-testing)](https://docs.rs/ferroui-reactive-testing) |
| [`ferroui-splat`](https://crates.io/crates/ferroui-splat) | A port of Splat for FerroUI: the service locator with its dependency resolvers, logging, mode detection, feature usage tracking and the application builder, independent of the user interface | [![version](https://img.shields.io/crates/v/ferroui-splat.svg)](https://crates.io/crates/ferroui-splat) | [![downloads](https://img.shields.io/crates/d/ferroui-splat.svg)](https://crates.io/crates/ferroui-splat) | [![docs.rs](https://img.shields.io/docsrs/ferroui-splat)](https://docs.rs/ferroui-splat) |
| [`ferroui-dependency-injection`](https://crates.io/crates/ferroui-dependency-injection) | Microsoft.Extensions.DependencyInjection for Rust: thread-local services, scopes, keyed resolution and constructor factories, independent of the user interface | [![version](https://img.shields.io/crates/v/ferroui-dependency-injection.svg)](https://crates.io/crates/ferroui-dependency-injection) | [![downloads](https://img.shields.io/crates/d/ferroui-dependency-injection.svg)](https://crates.io/crates/ferroui-dependency-injection) | [![docs.rs](https://img.shields.io/docsrs/ferroui-dependency-injection)](https://docs.rs/ferroui-dependency-injection) |
| [`ferroui-reactiveui`](https://crates.io/crates/ferroui-reactiveui) | A port of ReactiveUI for FerroUI, in its System.Reactive flavour with the run time of ReactiveUI.Binding: reactive objects, commands, property observation, bindings, view location, activation and routing for MVVM, independent of the user interface | [![version](https://img.shields.io/crates/v/ferroui-reactiveui.svg)](https://crates.io/crates/ferroui-reactiveui) | [![downloads](https://img.shields.io/crates/d/ferroui-reactiveui.svg)](https://crates.io/crates/ferroui-reactiveui) | [![docs.rs](https://img.shields.io/docsrs/ferroui-reactiveui)](https://docs.rs/ferroui-reactiveui) |
| [`ferroui-reactiveui-testing`](https://crates.io/crates/ferroui-reactiveui-testing) | A port of ReactiveUI.Testing for ferroui-reactiveui: running code with test schedulers, the builders of test data and the helpers of tests of view models | [![version](https://img.shields.io/crates/v/ferroui-reactiveui-testing.svg)](https://crates.io/crates/ferroui-reactiveui-testing) | [![downloads](https://img.shields.io/crates/d/ferroui-reactiveui-testing.svg)](https://crates.io/crates/ferroui-reactiveui-testing) | [![docs.rs](https://img.shields.io/docsrs/ferroui-reactiveui-testing)](https://docs.rs/ferroui-reactiveui-testing) |
| [`ferroui-media3d`](https://crates.io/crates/ferroui-media3d) | WPF-style 3D for FerroUI: the Media3D values, and the scene model of Viewport3D | [![version](https://img.shields.io/crates/v/ferroui-media3d.svg)](https://crates.io/crates/ferroui-media3d) | [![downloads](https://img.shields.io/crates/d/ferroui-media3d.svg)](https://crates.io/crates/ferroui-media3d) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media3d)](https://docs.rs/ferroui-media3d) |
| [`ferroui`](https://crates.io/crates/ferroui) | FerroUI in one dependency: the facade crate that re-exports the common crates under short names, with a prelude and features that choose the platform, the theme and the backends | [![version](https://img.shields.io/crates/v/ferroui.svg)](https://crates.io/crates/ferroui) | [![downloads](https://img.shields.io/crates/d/ferroui.svg)](https://crates.io/crates/ferroui) | [![docs.rs](https://img.shields.io/docsrs/ferroui)](https://docs.rs/ferroui) |

**Controls and themes**

| Crate | Description | Version | Downloads | Documentation |
|---|---|---|---|---|
| [`ferroui-fonts-web-core`](https://crates.io/crates/ferroui-fonts-web-core) | The standards of web fonts for FerroUI: @font-face, font matching, WOFF, WOFF2 and sanitizing | [![version](https://img.shields.io/crates/v/ferroui-fonts-web-core.svg)](https://crates.io/crates/ferroui-fonts-web-core) | [![downloads](https://img.shields.io/crates/d/ferroui-fonts-web-core.svg)](https://crates.io/crates/ferroui-fonts-web-core) | [![docs.rs](https://img.shields.io/docsrs/ferroui-fonts-web-core)](https://docs.rs/ferroui-fonts-web-core) |
| [`ferroui-static-view-locator-macros`](https://crates.io/crates/ferroui-static-view-locator-macros) | The attributes #[static_view_locator] and #[static_view_mapping] of ferroui-static-view-locator | [![version](https://img.shields.io/crates/v/ferroui-static-view-locator-macros.svg)](https://crates.io/crates/ferroui-static-view-locator-macros) | [![downloads](https://img.shields.io/crates/d/ferroui-static-view-locator-macros.svg)](https://crates.io/crates/ferroui-static-view-locator-macros) | [![docs.rs](https://img.shields.io/docsrs/ferroui-static-view-locator-macros)](https://docs.rs/ferroui-static-view-locator-macros) |
| [`ferroboard-core`](https://crates.io/crates/ferroboard-core) | The engine of the FerroBoard on-screen keyboard for FerroUI: layouts, composers, suggestions, glide typing and settings, without controls | [![version](https://img.shields.io/crates/v/ferroboard-core.svg)](https://crates.io/crates/ferroboard-core) | [![downloads](https://img.shields.io/crates/d/ferroboard-core.svg)](https://crates.io/crates/ferroboard-core) | [![docs.rs](https://img.shields.io/docsrs/ferroboard-core)](https://docs.rs/ferroboard-core) |
| [`ferroboard-core-ferro`](https://crates.io/crates/ferroboard-core-ferro) | The FerroUI type metadata of the FerroBoard keyboard engine, for binding and markup over its objects | [![version](https://img.shields.io/crates/v/ferroboard-core-ferro.svg)](https://crates.io/crates/ferroboard-core-ferro) | [![downloads](https://img.shields.io/crates/d/ferroboard-core-ferro.svg)](https://crates.io/crates/ferroboard-core-ferro) | [![docs.rs](https://img.shields.io/docsrs/ferroboard-core-ferro)](https://docs.rs/ferroboard-core-ferro) |
| [`ferroribbon-platform`](https://crates.io/crates/ferroribbon-platform) | The text services of the FerroUI Ribbon: collation and number formatting from ICU, Windows or the browser's Intl | [![version](https://img.shields.io/crates/v/ferroribbon-platform.svg)](https://crates.io/crates/ferroribbon-platform) | [![downloads](https://img.shields.io/crates/d/ferroribbon-platform.svg)](https://crates.io/crates/ferroribbon-platform) | [![docs.rs](https://img.shields.io/docsrs/ferroribbon-platform)](https://docs.rs/ferroribbon-platform) |
| [`ferroui-edit-core`](https://crates.io/crates/ferroui-edit-core) | FerroEdit's UTF-16 document, persistent snapshots, undo, editing, search, folding, completion and snippets | [![version](https://img.shields.io/crates/v/ferroui-edit-core.svg)](https://crates.io/crates/ferroui-edit-core) | [![downloads](https://img.shields.io/crates/d/ferroui-edit-core.svg)](https://crates.io/crates/ferroui-edit-core) | [![docs.rs](https://img.shields.io/docsrs/ferroui-edit-core)](https://docs.rs/ferroui-edit-core) |
| [`ferroui-livecharts`](https://crates.io/crates/ferroui-livecharts) | LiveCharts2 chart calculation, geometry, interaction and animation for FerroUI | [![version](https://img.shields.io/crates/v/ferroui-livecharts.svg)](https://crates.io/crates/ferroui-livecharts) | [![downloads](https://img.shields.io/crates/d/ferroui-livecharts.svg)](https://crates.io/crates/ferroui-livecharts) | [![docs.rs](https://img.shields.io/docsrs/ferroui-livecharts)](https://docs.rs/ferroui-livecharts) |
| [`ferroui-controls`](https://crates.io/crates/ferroui-controls) | The controls of FerroUI: the application model, top levels, the control set and automation peers | [![version](https://img.shields.io/crates/v/ferroui-controls.svg)](https://crates.io/crates/ferroui-controls) | [![downloads](https://img.shields.io/crates/d/ferroui-controls.svg)](https://crates.io/crates/ferroui-controls) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls)](https://docs.rs/ferroui-controls) |
| [`ferroui-animated-visuals`](https://crates.io/crates/ferroui-animated-visuals) | Animated visuals for FerroUI: a Lottie runtime drawn on the GPU of every backend, AnimatedVisualPlayer and the animated visual sources of WinUI | [![version](https://img.shields.io/crates/v/ferroui-animated-visuals.svg)](https://crates.io/crates/ferroui-animated-visuals) | [![downloads](https://img.shields.io/crates/d/ferroui-animated-visuals.svg)](https://crates.io/crates/ferroui-animated-visuals) | [![docs.rs](https://img.shields.io/docsrs/ferroui-animated-visuals)](https://docs.rs/ferroui-animated-visuals) |
| [`ferroui-controls-icons`](https://crates.io/crates/ferroui-controls-icons) | The bitmap icons of FerroUI: BitmapIcon and ImageIcon of WinUI, in a crate an application links only when it uses them | [![version](https://img.shields.io/crates/v/ferroui-controls-icons.svg)](https://crates.io/crates/ferroui-controls-icons) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-icons.svg)](https://crates.io/crates/ferroui-controls-icons) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-icons)](https://docs.rs/ferroui-controls-icons) |
| [`ferroui-controls-motion`](https://crates.io/crates/ferroui-controls-motion) | The motion controls of FerroUI: ParallaxView of WinUI, on the composition API | [![version](https://img.shields.io/crates/v/ferroui-controls-motion.svg)](https://crates.io/crates/ferroui-controls-motion) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-motion.svg)](https://crates.io/crates/ferroui-controls-motion) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-motion)](https://docs.rs/ferroui-controls-motion) |
| [`ferroui-controls-password-box`](https://crates.io/crates/ferroui-controls-password-box) | The PasswordBox of FerroUI, a port of the control of WinUI on TextBox | [![version](https://img.shields.io/crates/v/ferroui-controls-password-box.svg)](https://crates.io/crates/ferroui-controls-password-box) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-password-box.svg)](https://crates.io/crates/ferroui-controls-password-box) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-password-box)](https://docs.rs/ferroui-controls-password-box) |
| [`ferroui-controls-split-menu`](https://crates.io/crates/ferroui-controls-split-menu) | The SplitMenuFlyoutItem of FerroUI, a menu item with a primary action and a submenu, after the control of WinUI | [![version](https://img.shields.io/crates/v/ferroui-controls-split-menu.svg)](https://crates.io/crates/ferroui-controls-split-menu) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-split-menu.svg)](https://crates.io/crates/ferroui-controls-split-menu) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-split-menu)](https://docs.rs/ferroui-controls-split-menu) |
| [`ferroui-fonts-inter`](https://crates.io/crates/ferroui-fonts-inter) | The Inter font family as an embedded font collection of FerroUI | [![version](https://img.shields.io/crates/v/ferroui-fonts-inter.svg)](https://crates.io/crates/ferroui-fonts-inter) | [![downloads](https://img.shields.io/crates/d/ferroui-fonts-inter.svg)](https://crates.io/crates/ferroui-fonts-inter) | [![docs.rs](https://img.shields.io/docsrs/ferroui-fonts-inter)](https://docs.rs/ferroui-fonts-inter) |
| [`ferroui-media-controls`](https://crates.io/crates/ferroui-media-controls) | Composited shared-texture presenters for FerroUI | [![version](https://img.shields.io/crates/v/ferroui-media-controls.svg)](https://crates.io/crates/ferroui-media-controls) | [![downloads](https://img.shields.io/crates/d/ferroui-media-controls.svg)](https://crates.io/crates/ferroui-media-controls) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-controls)](https://docs.rs/ferroui-media-controls) |
| [`ferroui-media-camera-controls`](https://crates.io/crates/ferroui-media-camera-controls) | Portable composited camera preview, independently of video controls | [![version](https://img.shields.io/crates/v/ferroui-media-camera-controls.svg)](https://crates.io/crates/ferroui-media-camera-controls) | [![downloads](https://img.shields.io/crates/d/ferroui-media-camera-controls.svg)](https://crates.io/crates/ferroui-media-camera-controls) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-camera-controls)](https://docs.rs/ferroui-media-camera-controls) |
| [`ferroui-media-video-controls`](https://crates.io/crates/ferroui-media-video-controls) | Composited video presentation and accessible playback controls | [![version](https://img.shields.io/crates/v/ferroui-media-video-controls.svg)](https://crates.io/crates/ferroui-media-video-controls) | [![downloads](https://img.shields.io/crates/d/ferroui-media-video-controls.svg)](https://crates.io/crates/ferroui-media-video-controls) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-video-controls)](https://docs.rs/ferroui-media-video-controls) |
| [`ferroribbon-core`](https://crates.io/crates/ferroribbon-core) | The models of the FerroUI Ribbon without controls: commands, adaptive layout, KeyTips, search, customization and state | [![version](https://img.shields.io/crates/v/ferroribbon-core.svg)](https://crates.io/crates/ferroribbon-core) | [![downloads](https://img.shields.io/crates/d/ferroribbon-core.svg)](https://crates.io/crates/ferroribbon-core) | [![docs.rs](https://img.shields.io/docsrs/ferroribbon-core)](https://docs.rs/ferroribbon-core) |
| [`ferroui-reactiveui-controls`](https://crates.io/crates/ferroui-reactiveui-controls) | The integration of ReactiveUI with FerroUI: the scheduler of the dispatcher, property observation and command binding for FerroUI objects, activation, the reactive views and view hosts, the data-template hook, suspension and use_reactive_ui on the application builder | [![version](https://img.shields.io/crates/v/ferroui-reactiveui-controls.svg)](https://crates.io/crates/ferroui-reactiveui-controls) | [![downloads](https://img.shields.io/crates/d/ferroui-reactiveui-controls.svg)](https://crates.io/crates/ferroui-reactiveui-controls) | [![docs.rs](https://img.shields.io/docsrs/ferroui-reactiveui-controls)](https://docs.rs/ferroui-reactiveui-controls) |
| [`ferroui-static-view-locator`](https://crates.io/crates/ferroui-static-view-locator) | View locators generated at build time for FerroUI: view models mapped to views by naming convention, contracts and explicit mappings, without reflection | [![version](https://img.shields.io/crates/v/ferroui-static-view-locator.svg)](https://crates.io/crates/ferroui-static-view-locator) | [![downloads](https://img.shields.io/crates/d/ferroui-static-view-locator.svg)](https://crates.io/crates/ferroui-static-view-locator) | [![docs.rs](https://img.shields.io/docsrs/ferroui-static-view-locator)](https://docs.rs/ferroui-static-view-locator) |
| [`ferroui-textmate-grammars`](https://crates.io/crates/ferroui-textmate-grammars) | Optional language packages, TextMate grammars and themes for FerroUI | [![version](https://img.shields.io/crates/v/ferroui-textmate-grammars.svg)](https://crates.io/crates/ferroui-textmate-grammars) | [![downloads](https://img.shields.io/crates/d/ferroui-textmate-grammars.svg)](https://crates.io/crates/ferroui-textmate-grammars) | [![docs.rs](https://img.shields.io/docsrs/ferroui-textmate-grammars)](https://docs.rs/ferroui-textmate-grammars) |
| [`ferroui-textmate`](https://crates.io/crates/ferroui-textmate) | TextMate grammar execution, incremental tokenization and themes for FerroUI | [![version](https://img.shields.io/crates/v/ferroui-textmate.svg)](https://crates.io/crates/ferroui-textmate) | [![downloads](https://img.shields.io/crates/d/ferroui-textmate.svg)](https://crates.io/crates/ferroui-textmate) | [![docs.rs](https://img.shields.io/docsrs/ferroui-textmate)](https://docs.rs/ferroui-textmate) |
| [`ferroui-treedatagrid-core`](https://crates.io/crates/ferroui-treedatagrid-core) | The framework-neutral part of FerroUI's TreeDataGrid: flat and hierarchical sources, columns, rows, sorting, expansion, and row and cell selection | [![version](https://img.shields.io/crates/v/ferroui-treedatagrid-core.svg)](https://crates.io/crates/ferroui-treedatagrid-core) | [![downloads](https://img.shields.io/crates/d/ferroui-treedatagrid-core.svg)](https://crates.io/crates/ferroui-treedatagrid-core) | [![docs.rs](https://img.shields.io/docsrs/ferroui-treedatagrid-core)](https://docs.rs/ferroui-treedatagrid-core) |
| [`ferroui-view-macros`](https://crates.io/crates/ferroui-view-macros) | The rsx! and #[component] macros of ferroui-view, the declarative Rust API of FerroUI | [![version](https://img.shields.io/crates/v/ferroui-view-macros.svg)](https://crates.io/crates/ferroui-view-macros) | [![downloads](https://img.shields.io/crates/d/ferroui-view-macros.svg)](https://crates.io/crates/ferroui-view-macros) | [![docs.rs](https://img.shields.io/docsrs/ferroui-view-macros)](https://docs.rs/ferroui-view-macros) |
| [`ferroui-xaml-behaviors-animations`](https://crates.io/crates/ferroui-xaml-behaviors-animations) | Reusable animations of the FerroUI behaviors: key-frame animation factories and runners, composition animation catalogs (entrance, exit, attention and motion presets), fade, scale, rotate, slide, tilt, orbit and parallax effects, the selection indicator animation and transition helpers | [![version](https://img.shields.io/crates/v/ferroui-xaml-behaviors-animations.svg)](https://crates.io/crates/ferroui-xaml-behaviors-animations) | [![downloads](https://img.shields.io/crates/d/ferroui-xaml-behaviors-animations.svg)](https://crates.io/crates/ferroui-xaml-behaviors-animations) | [![docs.rs](https://img.shields.io/docsrs/ferroui-xaml-behaviors-animations)](https://docs.rs/ferroui-xaml-behaviors-animations) |
| [`ferroui-controls-charts`](https://crates.io/crates/ferroui-controls-charts) | Native FerroUI charts: line, area and bar series, category and calendar axes, legends, markers and labels | [![version](https://img.shields.io/crates/v/ferroui-controls-charts.svg)](https://crates.io/crates/ferroui-controls-charts) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-charts.svg)](https://crates.io/crates/ferroui-controls-charts) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-charts)](https://docs.rs/ferroui-controls-charts) |
| [`ferroui-controls-keytips`](https://crates.io/crates/ferroui-controls-keytips) | WinUI access keys for FerroUI: Key Tips, scopes and invoking a control by its key. | [![version](https://img.shields.io/crates/v/ferroui-controls-keytips.svg)](https://crates.io/crates/ferroui-controls-keytips) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-keytips.svg)](https://crates.io/crates/ferroui-controls-keytips) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-keytips)](https://docs.rs/ferroui-controls-keytips) |
| [`ferroui-controls-livecharts`](https://crates.io/crates/ferroui-controls-livecharts) | Native FerroUI chart controls using the LiveCharts2 Rust chart engines | [![version](https://img.shields.io/crates/v/ferroui-controls-livecharts.svg)](https://crates.io/crates/ferroui-controls-livecharts) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-livecharts.svg)](https://crates.io/crates/ferroui-controls-livecharts) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-livecharts)](https://docs.rs/ferroui-controls-livecharts) |
| [`ferroui-controls-markdown`](https://crates.io/crates/ferroui-controls-markdown) | The Markdown control of FerroUI: CommonMark with the GitHub extensions, shown with the rich text elements | [![version](https://img.shields.io/crates/v/ferroui-controls-markdown.svg)](https://crates.io/crates/ferroui-controls-markdown) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-markdown.svg)](https://crates.io/crates/ferroui-controls-markdown) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-markdown)](https://docs.rs/ferroui-controls-markdown) |
| [`ferroui-controls-repeater`](https://crates.io/crates/ferroui-controls-repeater) | The ItemsRepeater of FerroUI, a port of the Repeater of WinUI: virtualizing stack, uniform grid, flow and lined-flow layouts, element factories, recycling, phasing, transitions and selection | [![version](https://img.shields.io/crates/v/ferroui-controls-repeater.svg)](https://crates.io/crates/ferroui-controls-repeater) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-repeater.svg)](https://crates.io/crates/ferroui-controls-repeater) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-repeater)](https://docs.rs/ferroui-controls-repeater) |
| [`ferroui-dialogs`](https://crates.io/crates/ferroui-dialogs) | The managed dialogs of FerroUI: the managed file chooser, the managed storage provider and the about dialog | [![version](https://img.shields.io/crates/v/ferroui-dialogs.svg)](https://crates.io/crates/ferroui-dialogs) | [![downloads](https://img.shields.io/crates/d/ferroui-dialogs.svg)](https://crates.io/crates/ferroui-dialogs) | [![docs.rs](https://img.shields.io/docsrs/ferroui-dialogs)](https://docs.rs/ferroui-dialogs) |
| [`ferroui-edit`](https://crates.io/crates/ferroui-edit) | FerroUI code editor control with virtualized text layout, document services and TextMate highlighting | [![version](https://img.shields.io/crates/v/ferroui-edit.svg)](https://crates.io/crates/ferroui-edit) | [![downloads](https://img.shields.io/crates/d/ferroui-edit.svg)](https://crates.io/crates/ferroui-edit) | [![docs.rs](https://img.shields.io/docsrs/ferroui-edit)](https://docs.rs/ferroui-edit) |
| [`ferroui-fonts-web`](https://crates.io/crates/ferroui-fonts-web) | Web fonts for FerroUI: @font-face, the CSS Font Loading API, WOFF and WOFF2 | [![version](https://img.shields.io/crates/v/ferroui-fonts-web.svg)](https://crates.io/crates/ferroui-fonts-web) | [![downloads](https://img.shields.io/crates/d/ferroui-fonts-web.svg)](https://crates.io/crates/ferroui-fonts-web) | [![docs.rs](https://img.shields.io/docsrs/ferroui-fonts-web)](https://docs.rs/ferroui-fonts-web) |
| [`ferroui-protranslate`](https://crates.io/crates/ferroui-protranslate) | Native FerroUI bindings, attached properties and XAML extensions for ProTranslate localization | [![version](https://img.shields.io/crates/v/ferroui-protranslate.svg)](https://crates.io/crates/ferroui-protranslate) | [![downloads](https://img.shields.io/crates/d/ferroui-protranslate.svg)](https://crates.io/crates/ferroui-protranslate) | [![docs.rs](https://img.shields.io/docsrs/ferroui-protranslate)](https://docs.rs/ferroui-protranslate) |
| [`ferroui-themes-fluent`](https://crates.io/crates/ferroui-themes-fluent) | The FerroUI Fluent theme: control themes, colour palettes and resources for the control set, in light and dark variants | [![version](https://img.shields.io/crates/v/ferroui-themes-fluent.svg)](https://crates.io/crates/ferroui-themes-fluent) | [![downloads](https://img.shields.io/crates/d/ferroui-themes-fluent.svg)](https://crates.io/crates/ferroui-themes-fluent) | [![docs.rs](https://img.shields.io/docsrs/ferroui-themes-fluent)](https://docs.rs/ferroui-themes-fluent) |
| [`ferroui-controls-treedatagrid`](https://crates.io/crates/ferroui-controls-treedatagrid) | The TreeDataGrid control of FerroUI: hierarchical and tabular data in one virtualizing view, with sorting, selection, editing, drag and drop and its control themes | [![version](https://img.shields.io/crates/v/ferroui-controls-treedatagrid.svg)](https://crates.io/crates/ferroui-controls-treedatagrid) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-treedatagrid.svg)](https://crates.io/crates/ferroui-controls-treedatagrid) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-treedatagrid)](https://docs.rs/ferroui-controls-treedatagrid) |
| [`ferroui-themes-macos`](https://crates.io/crates/ferroui-themes-macos) | The FerroUI macOS 26 theme: compiled control templates, semantic materials and accessible motion | [![version](https://img.shields.io/crates/v/ferroui-themes-macos.svg)](https://crates.io/crates/ferroui-themes-macos) | [![downloads](https://img.shields.io/crates/d/ferroui-themes-macos.svg)](https://crates.io/crates/ferroui-themes-macos) | [![docs.rs](https://img.shields.io/docsrs/ferroui-themes-macos)](https://docs.rs/ferroui-themes-macos) |
| [`ferroui-themes-material`](https://crates.io/crates/ferroui-themes-material) | Android Material 3 Expressive theme for FerroUI with compiled XAML, light and dark color schemes, expressive motion and touch-first control templates | [![version](https://img.shields.io/crates/v/ferroui-themes-material.svg)](https://crates.io/crates/ferroui-themes-material) | [![downloads](https://img.shields.io/crates/d/ferroui-themes-material.svg)](https://crates.io/crates/ferroui-themes-material) | [![docs.rs](https://img.shields.io/docsrs/ferroui-themes-material)](https://docs.rs/ferroui-themes-material) |
| [`ferroui-themes-simple`](https://crates.io/crates/ferroui-themes-simple) | The FerroUI Simple theme: control themes and resources for the control set, in light and dark variants | [![version](https://img.shields.io/crates/v/ferroui-themes-simple.svg)](https://crates.io/crates/ferroui-themes-simple) | [![downloads](https://img.shields.io/crates/d/ferroui-themes-simple.svg)](https://crates.io/crates/ferroui-themes-simple) | [![docs.rs](https://img.shields.io/docsrs/ferroui-themes-simple)](https://docs.rs/ferroui-themes-simple) |
| [`ferroui-controls-color-picker`](https://crates.io/crates/ferroui-controls-color-picker) | The colour picker library of FerroUI: ColorPicker, ColorView, ColorSpectrum, ColorSlider, ColorPreviewer, the colour palettes and their control themes | [![version](https://img.shields.io/crates/v/ferroui-controls-color-picker.svg)](https://crates.io/crates/ferroui-controls-color-picker) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-color-picker.svg)](https://crates.io/crates/ferroui-controls-color-picker) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-color-picker)](https://docs.rs/ferroui-controls-color-picker) |
| [`ferroboard-controls`](https://crates.io/crates/ferroboard-controls) | FerroBoard, an on-screen keyboard for FerroUI: the OnScreenKeyboard and ScreenKeyboardHost controls with their themes | [![version](https://img.shields.io/crates/v/ferroboard-controls.svg)](https://crates.io/crates/ferroboard-controls) | [![downloads](https://img.shields.io/crates/d/ferroboard-controls.svg)](https://crates.io/crates/ferroboard-controls) | [![docs.rs](https://img.shields.io/docsrs/ferroboard-controls)](https://docs.rs/ferroboard-controls) |
| [`ferroribbon`](https://crates.io/crates/ferroribbon) | A ribbon for FerroUI: adaptive layout, command controls, Quick Access, menus, backstage, search, customization and persistence, from Rust and XAML | [![version](https://img.shields.io/crates/v/ferroribbon.svg)](https://crates.io/crates/ferroribbon) | [![downloads](https://img.shields.io/crates/d/ferroribbon.svg)](https://crates.io/crates/ferroribbon) | [![docs.rs](https://img.shields.io/docsrs/ferroribbon)](https://docs.rs/ferroribbon) |
| [`ferroui-devtools`](https://crates.io/crates/ferroui-devtools) | Opt-in Chrome DevTools Protocol target for FerroUI applications | [![version](https://img.shields.io/crates/v/ferroui-devtools.svg)](https://crates.io/crates/ferroui-devtools) | [![downloads](https://img.shields.io/crates/d/ferroui-devtools.svg)](https://crates.io/crates/ferroui-devtools) | [![docs.rs](https://img.shields.io/docsrs/ferroui-devtools)](https://docs.rs/ferroui-devtools) |
| [`ferroui-themes-winui`](https://crates.io/crates/ferroui-themes-winui) | The FerroUI WinUI theme: the control styles, templates and theme resources of WinUI 3, in light, dark and high contrast variants | [![version](https://img.shields.io/crates/v/ferroui-themes-winui.svg)](https://crates.io/crates/ferroui-themes-winui) | [![downloads](https://img.shields.io/crates/d/ferroui-themes-winui.svg)](https://crates.io/crates/ferroui-themes-winui) | [![docs.rs](https://img.shields.io/docsrs/ferroui-themes-winui)](https://docs.rs/ferroui-themes-winui) |
| [`ferroui-controls-flip-view`](https://crates.io/crates/ferroui-controls-flip-view) | The FlipView of FerroUI, a port of the control of WinUI on Carousel, with its navigation buttons and its own control theme | [![version](https://img.shields.io/crates/v/ferroui-controls-flip-view.svg)](https://crates.io/crates/ferroui-controls-flip-view) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-flip-view.svg)](https://crates.io/crates/ferroui-controls-flip-view) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-flip-view)](https://docs.rs/ferroui-controls-flip-view) |
| [`ferroui-controls-items-view`](https://crates.io/crates/ferroui-controls-items-view) | The ItemsView of FerroUI, a port of WinUI's ItemsView and ItemContainer, with its own control themes | [![version](https://img.shields.io/crates/v/ferroui-controls-items-view.svg)](https://crates.io/crates/ferroui-controls-items-view) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-items-view.svg)](https://crates.io/crates/ferroui-controls-items-view) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-items-view)](https://docs.rs/ferroui-controls-items-view) |
| [`ferroui-controls-teaching-tip`](https://crates.io/crates/ferroui-controls-teaching-tip) | The TeachingTip of FerroUI, a port of the control of WinUI on a popup, with its own control theme | [![version](https://img.shields.io/crates/v/ferroui-controls-teaching-tip.svg)](https://crates.io/crates/ferroui-controls-teaching-tip) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-teaching-tip.svg)](https://crates.io/crates/ferroui-controls-teaching-tip) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-teaching-tip)](https://docs.rs/ferroui-controls-teaching-tip) |
| [`ferroui-diagnostics`](https://crates.io/crates/ferroui-diagnostics) | The developer tools of FerroUI: the logical and visual trees, the properties and their value sources, routed events, the layout explorer and screenshots of a running application | [![version](https://img.shields.io/crates/v/ferroui-diagnostics.svg)](https://crates.io/crates/ferroui-diagnostics) | [![downloads](https://img.shields.io/crates/d/ferroui-diagnostics.svg)](https://crates.io/crates/ferroui-diagnostics) | [![docs.rs](https://img.shields.io/docsrs/ferroui-diagnostics)](https://docs.rs/ferroui-diagnostics) |
| [`ferroui-svg`](https://crates.io/crates/ferroui-svg) | SVG images for FerroUI: untrusted documents converted to geometry and brushes drawn as vectors on every backend | [![version](https://img.shields.io/crates/v/ferroui-svg.svg)](https://crates.io/crates/ferroui-svg) | [![downloads](https://img.shields.io/crates/d/ferroui-svg.svg)](https://crates.io/crates/ferroui-svg) | [![docs.rs](https://img.shields.io/docsrs/ferroui-svg)](https://docs.rs/ferroui-svg) |
| [`ferroui-controls-inking`](https://crates.io/crates/ferroui-controls-inking) | The inking controls of FerroUI, a port of WinUI's: InkCanvas, the InkPresenter services, stencils, custom drying, InkToolbar with its WinUI theme, the portable ink format and the clipboard, and the ink services of Windows | [![version](https://img.shields.io/crates/v/ferroui-controls-inking.svg)](https://crates.io/crates/ferroui-controls-inking) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-inking.svg)](https://crates.io/crates/ferroui-controls-inking) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-inking)](https://docs.rs/ferroui-controls-inking) |
| [`ferroui-controls-webview`](https://crates.io/crates/ferroui-controls-webview) | The WebView2 control of FerroUI: a native web engine of each platform as a child of the window | [![version](https://img.shields.io/crates/v/ferroui-controls-webview.svg)](https://crates.io/crates/ferroui-controls-webview) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-webview.svg)](https://crates.io/crates/ferroui-controls-webview) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-webview)](https://docs.rs/ferroui-controls-webview) |
| [`ferroui-view`](https://crates.io/crates/ferroui-view) | A declarative Rust API for FerroUI user interfaces without XAML: element builders generated for every control, an rsx! macro, signals that properties follow, components that run again with hooks and a reconciler | [![version](https://img.shields.io/crates/v/ferroui-view.svg)](https://crates.io/crates/ferroui-view) | [![downloads](https://img.shields.io/crates/d/ferroui-view.svg)](https://crates.io/crates/ferroui-view) | [![docs.rs](https://img.shields.io/docsrs/ferroui-view)](https://docs.rs/ferroui-view) |
| [`ferroui-controls-context-help`](https://crates.io/crates/ferroui-controls-context-help) | Contextual help for FerroUI: a validated help catalog with search and history, callout placement around a control, and the HelpCard and HelpOverlay controls with their control themes | [![version](https://img.shields.io/crates/v/ferroui-controls-context-help.svg)](https://crates.io/crates/ferroui-controls-context-help) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-context-help.svg)](https://crates.io/crates/ferroui-controls-context-help) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-context-help)](https://docs.rs/ferroui-controls-context-help) |
| [`ferroui-controls-wizard`](https://crates.io/crates/ferroui-controls-wizard) | Guided workflows for FerroUI: a validated wizard definition and session with explicit completion evidence and scoped action receipts, and the Wizard control with its header, step and footer parts and their control themes | [![version](https://img.shields.io/crates/v/ferroui-controls-wizard.svg)](https://crates.io/crates/ferroui-controls-wizard) | [![downloads](https://img.shields.io/crates/d/ferroui-controls-wizard.svg)](https://crates.io/crates/ferroui-controls-wizard) | [![docs.rs](https://img.shields.io/docsrs/ferroui-controls-wizard)](https://docs.rs/ferroui-controls-wizard) |
| [`ferroui-printing`](https://crates.io/crates/ferroui-printing) | Printing for FerroUI: the print provider of a top level, print tickets and capabilities, print jobs, the document model, page rendering, print to PDF and the PrintPreview control with its control themes | [![version](https://img.shields.io/crates/v/ferroui-printing.svg)](https://crates.io/crates/ferroui-printing) | [![downloads](https://img.shields.io/crates/d/ferroui-printing.svg)](https://crates.io/crates/ferroui-printing) | [![docs.rs](https://img.shields.io/docsrs/ferroui-printing)](https://docs.rs/ferroui-printing) |
| [`ferroui-xaml-interactivity`](https://crates.io/crates/ferroui-xaml-interactivity) | The behaviors object model of FerroUI: attached behavior collections, behaviors, triggers and actions on objects and styled elements, their lifecycle, and the templates that let styles set them | [![version](https://img.shields.io/crates/v/ferroui-xaml-interactivity.svg)](https://crates.io/crates/ferroui-xaml-interactivity) | [![downloads](https://img.shields.io/crates/d/ferroui-xaml-interactivity.svg)](https://crates.io/crates/ferroui-xaml-interactivity) | [![docs.rs](https://img.shields.io/docsrs/ferroui-xaml-interactivity)](https://docs.rs/ferroui-xaml-interactivity) |
| [`ferroui-xaml-interactions`](https://crates.io/crates/ferroui-xaml-interactions) | The classic triggers and actions of the FerroUI behaviors: event, data and timer triggers, property, method and command actions, clipboard actions and storage pickers | [![version](https://img.shields.io/crates/v/ferroui-xaml-interactions.svg)](https://crates.io/crates/ferroui-xaml-interactions) | [![downloads](https://img.shields.io/crates/d/ferroui-xaml-interactions.svg)](https://crates.io/crates/ferroui-xaml-interactions) | [![docs.rs](https://img.shields.io/docsrs/ferroui-xaml-interactions)](https://docs.rs/ferroui-xaml-interactions) |
| [`ferroui-xaml-interactions-custom`](https://crates.io/crates/ferroui-xaml-interactions-custom) | The custom behaviors, triggers and actions of FerroUI: about 330 behaviors for specific controls, input, focus, validation, commands, windows, dialogs and services | [![version](https://img.shields.io/crates/v/ferroui-xaml-interactions-custom.svg)](https://crates.io/crates/ferroui-xaml-interactions-custom) | [![downloads](https://img.shields.io/crates/d/ferroui-xaml-interactions-custom.svg)](https://crates.io/crates/ferroui-xaml-interactions-custom) | [![docs.rs](https://img.shields.io/docsrs/ferroui-xaml-interactions-custom)](https://docs.rs/ferroui-xaml-interactions-custom) |
| [`ferroui-xaml-interactions-draganddrop`](https://crates.io/crates/ferroui-xaml-interactions-draganddrop) | Drag and drop behaviors of FerroUI: dragging context data, typed data, panels and files between controls and with the system, drop targets with handlers and commands, file and text drops, tree view drop handling, and an in-process managed drag with a preview window | [![version](https://img.shields.io/crates/v/ferroui-xaml-interactions-draganddrop.svg)](https://crates.io/crates/ferroui-xaml-interactions-draganddrop) | [![downloads](https://img.shields.io/crates/d/ferroui-xaml-interactions-draganddrop.svg)](https://crates.io/crates/ferroui-xaml-interactions-draganddrop) | [![docs.rs](https://img.shields.io/docsrs/ferroui-xaml-interactions-draganddrop)](https://docs.rs/ferroui-xaml-interactions-draganddrop) |
| [`ferroui-xaml-interactions-draggable`](https://crates.io/crates/ferroui-xaml-interactions-draggable) | Draggable behaviors of FerroUI: moving elements in a canvas, in a grid or by a translation, reordering the items of an items control with an optional placeholder, scrolling a scroll viewer while dragging, and the styles that make tab controls, list boxes, canvases and grids draggable | [![version](https://img.shields.io/crates/v/ferroui-xaml-interactions-draggable.svg)](https://crates.io/crates/ferroui-xaml-interactions-draggable) | [![downloads](https://img.shields.io/crates/d/ferroui-xaml-interactions-draggable.svg)](https://crates.io/crates/ferroui-xaml-interactions-draggable) | [![docs.rs](https://img.shields.io/docsrs/ferroui-xaml-interactions-draggable)](https://docs.rs/ferroui-xaml-interactions-draggable) |
| [`ferroui-xaml-interactions-events`](https://crates.io/crates/ferroui-xaml-interactions-events) | Behaviors and triggers of the input events of FerroUI: a trigger and an abstract behavior per pointer, key, focus, gesture, text input and drag-and-drop routed event | [![version](https://img.shields.io/crates/v/ferroui-xaml-interactions-events.svg)](https://crates.io/crates/ferroui-xaml-interactions-events) | [![downloads](https://img.shields.io/crates/d/ferroui-xaml-interactions-events.svg)](https://crates.io/crates/ferroui-xaml-interactions-events) | [![docs.rs](https://img.shields.io/docsrs/ferroui-xaml-interactions-events)](https://docs.rs/ferroui-xaml-interactions-events) |
| [`ferroui-xaml-interactions-reactiveui`](https://crates.io/crates/ferroui-xaml-interactions-reactiveui) | The ReactiveUI behaviors of FerroUI: actions that navigate a ReactiveUI router (navigate, navigate back, navigate and reset, clear the stack, navigate to a view model the service locator resolves) and the trigger that runs its actions when a ReactiveUI interaction is handled | [![version](https://img.shields.io/crates/v/ferroui-xaml-interactions-reactiveui.svg)](https://crates.io/crates/ferroui-xaml-interactions-reactiveui) | [![downloads](https://img.shields.io/crates/d/ferroui-xaml-interactions-reactiveui.svg)](https://crates.io/crates/ferroui-xaml-interactions-reactiveui) | [![docs.rs](https://img.shields.io/docsrs/ferroui-xaml-interactions-reactiveui)](https://docs.rs/ferroui-xaml-interactions-reactiveui) |
| [`ferroui-xaml-interactions-responsive`](https://crates.io/crates/ferroui-xaml-interactions-responsive) | Responsive behaviors of FerroUI: style classes switched by the width, the height and the aspect ratio of a control | [![version](https://img.shields.io/crates/v/ferroui-xaml-interactions-responsive.svg)](https://crates.io/crates/ferroui-xaml-interactions-responsive) | [![downloads](https://img.shields.io/crates/d/ferroui-xaml-interactions-responsive.svg)](https://crates.io/crates/ferroui-xaml-interactions-responsive) | [![docs.rs](https://img.shields.io/docsrs/ferroui-xaml-interactions-responsive)](https://docs.rs/ferroui-xaml-interactions-responsive) |
| [`ferroui-xaml-behaviors`](https://crates.io/crates/ferroui-xaml-behaviors) | The behaviors, triggers and actions of FerroUI in one crate: the object model, the classic interactions, the custom behaviors, events, drag and drop, responsive classes and animations, each behind a feature | [![version](https://img.shields.io/crates/v/ferroui-xaml-behaviors.svg)](https://crates.io/crates/ferroui-xaml-behaviors) | [![downloads](https://img.shields.io/crates/d/ferroui-xaml-behaviors.svg)](https://crates.io/crates/ferroui-xaml-behaviors) | [![docs.rs](https://img.shields.io/docsrs/ferroui-xaml-behaviors)](https://docs.rs/ferroui-xaml-behaviors) |

**Markup and build**

| Crate | Description | Version | Downloads | Documentation |
|---|---|---|---|---|
| [`ferroui-build-scan`](https://crates.io/crates/ferroui-build-scan) | The build-time type model of FerroUI and the source scanner that fills it: what a build script exports of a crate, linking nothing of the framework | [![version](https://img.shields.io/crates/v/ferroui-build-scan.svg)](https://crates.io/crates/ferroui-build-scan) | [![downloads](https://img.shields.io/crates/d/ferroui-build-scan.svg)](https://crates.io/crates/ferroui-build-scan) | [![docs.rs](https://img.shields.io/docsrs/ferroui-build-scan)](https://docs.rs/ferroui-build-scan) |
| [`ferroui-static-view-locator-build`](https://crates.io/crates/ferroui-static-view-locator-build) | The generator of ferroui-static-view-locator: the build-script part that maps the view models of a crate to its views and writes the locators | [![version](https://img.shields.io/crates/v/ferroui-static-view-locator-build.svg)](https://crates.io/crates/ferroui-static-view-locator-build) | [![downloads](https://img.shields.io/crates/d/ferroui-static-view-locator-build.svg)](https://crates.io/crates/ferroui-static-view-locator-build) | [![docs.rs](https://img.shields.io/docsrs/ferroui-static-view-locator-build)](https://docs.rs/ferroui-static-view-locator-build) |
| [`ferroui-protranslate-build`](https://crates.io/crates/ferroui-protranslate-build) | Deterministic typed translation catalog generation and localization diagnostics for FerroUI | [![version](https://img.shields.io/crates/v/ferroui-protranslate-build.svg)](https://crates.io/crates/ferroui-protranslate-build) | [![downloads](https://img.shields.io/crates/d/ferroui-protranslate-build.svg)](https://crates.io/crates/ferroui-protranslate-build) | [![docs.rs](https://img.shields.io/docsrs/ferroui-protranslate-build)](https://docs.rs/ferroui-protranslate-build) |
| [`ferroui-markup`](https://crates.io/crates/ferroui-markup) | The markup support of FerroUI: binding path parsing and reflection-style bindings | [![version](https://img.shields.io/crates/v/ferroui-markup.svg)](https://crates.io/crates/ferroui-markup) | [![downloads](https://img.shields.io/crates/d/ferroui-markup.svg)](https://crates.io/crates/ferroui-markup) | [![docs.rs](https://img.shields.io/docsrs/ferroui-markup)](https://docs.rs/ferroui-markup) |
| [`ferroui-markup-xaml`](https://crates.io/crates/ferroui-markup-xaml) | The FerroUI XAML runtime library: markup extensions, templates, includes, converters and the runtime helpers of compiled XAML | [![version](https://img.shields.io/crates/v/ferroui-markup-xaml.svg)](https://crates.io/crates/ferroui-markup-xaml) | [![downloads](https://img.shields.io/crates/d/ferroui-markup-xaml.svg)](https://crates.io/crates/ferroui-markup-xaml) | [![docs.rs](https://img.shields.io/docsrs/ferroui-markup-xaml)](https://docs.rs/ferroui-markup-xaml) |
| [`xamlx`](https://crates.io/crates/xamlx) | Rust port of the backend-independent part of XamlX (XAML compiler library) | [![version](https://img.shields.io/crates/v/xamlx.svg)](https://crates.io/crates/xamlx) | [![downloads](https://img.shields.io/crates/d/xamlx.svg)](https://crates.io/crates/xamlx) | [![docs.rs](https://img.shields.io/docsrs/xamlx)](https://docs.rs/xamlx) |
| [`ferroui-markup-xaml-loader`](https://crates.io/crates/ferroui-markup-xaml-loader) | The FerroUI XAML language definition and compiler extensions built on xamlx | [![version](https://img.shields.io/crates/v/ferroui-markup-xaml-loader.svg)](https://crates.io/crates/ferroui-markup-xaml-loader) | [![downloads](https://img.shields.io/crates/d/ferroui-markup-xaml-loader.svg)](https://crates.io/crates/ferroui-markup-xaml-loader) | [![docs.rs](https://img.shields.io/docsrs/ferroui-markup-xaml-loader)](https://docs.rs/ferroui-markup-xaml-loader) |
| [`ferroui-build`](https://crates.io/crates/ferroui-build) | Build-script support of FerroUI: compiles the markup documents of a crate to Rust source and embeds its assets | [![version](https://img.shields.io/crates/v/ferroui-build.svg)](https://crates.io/crates/ferroui-build) | [![downloads](https://img.shields.io/crates/d/ferroui-build.svg)](https://crates.io/crates/ferroui-build) | [![docs.rs](https://img.shields.io/docsrs/ferroui-build)](https://docs.rs/ferroui-build) |
| [`ferroui-markup-xaml-winui`](https://crates.io/crates/ferroui-markup-xaml-winui) | WinUI XAML compatibility of FerroUI: an opt-in importer from WinUI XAML and its run-time loading entry points | [![version](https://img.shields.io/crates/v/ferroui-markup-xaml-winui.svg)](https://crates.io/crates/ferroui-markup-xaml-winui) | [![downloads](https://img.shields.io/crates/d/ferroui-markup-xaml-winui.svg)](https://crates.io/crates/ferroui-markup-xaml-winui) | [![docs.rs](https://img.shields.io/docsrs/ferroui-markup-xaml-winui)](https://docs.rs/ferroui-markup-xaml-winui) |

**Render backends and text**

| Crate | Description | Version | Downloads | Documentation |
|---|---|---|---|---|
| [`ferroui-pretext-contracts`](https://crates.io/crates/ferroui-pretext-contracts) | Backend contracts for prepared text and glyph output | [![version](https://img.shields.io/crates/v/ferroui-pretext-contracts.svg)](https://crates.io/crates/ferroui-pretext-contracts) | [![downloads](https://img.shields.io/crates/d/ferroui-pretext-contracts.svg)](https://crates.io/crates/ferroui-pretext-contracts) | [![docs.rs](https://img.shields.io/docsrs/ferroui-pretext-contracts)](https://docs.rs/ferroui-pretext-contracts) |
| [`ferroui-pretext`](https://crates.io/crates/ferroui-pretext) | Reusable text preparation, Unicode wrapping and rich inline layout | [![version](https://img.shields.io/crates/v/ferroui-pretext.svg)](https://crates.io/crates/ferroui-pretext) | [![downloads](https://img.shields.io/crates/d/ferroui-pretext.svg)](https://crates.io/crates/ferroui-pretext) | [![docs.rs](https://img.shields.io/docsrs/ferroui-pretext)](https://docs.rs/ferroui-pretext) |
| [`ferroui-pretext-layout`](https://crates.io/crates/ferroui-pretext-layout) | Platform-neutral wrap metrics and obstacle-aware column flow for prepared text | [![version](https://img.shields.io/crates/v/ferroui-pretext-layout.svg)](https://crates.io/crates/ferroui-pretext-layout) | [![downloads](https://img.shields.io/crates/d/ferroui-pretext-layout.svg)](https://crates.io/crates/ferroui-pretext-layout) | [![docs.rs](https://img.shields.io/docsrs/ferroui-pretext-layout)](https://docs.rs/ferroui-pretext-layout) |
| [`ferroui-pretext-media`](https://crates.io/crates/ferroui-pretext-media) | FerroUI font and shaping services for prepared text | [![version](https://img.shields.io/crates/v/ferroui-pretext-media.svg)](https://crates.io/crates/ferroui-pretext-media) | [![downloads](https://img.shields.io/crates/d/ferroui-pretext-media.svg)](https://crates.io/crates/ferroui-pretext-media) | [![docs.rs](https://img.shields.io/docsrs/ferroui-pretext-media)](https://docs.rs/ferroui-pretext-media) |
| [`ferroui-harfbuzz`](https://crates.io/crates/ferroui-harfbuzz) | The HarfBuzz text shaping backend of FerroUI | [![version](https://img.shields.io/crates/v/ferroui-harfbuzz.svg)](https://crates.io/crates/ferroui-harfbuzz) | [![downloads](https://img.shields.io/crates/d/ferroui-harfbuzz.svg)](https://crates.io/crates/ferroui-harfbuzz) | [![docs.rs](https://img.shields.io/docsrs/ferroui-harfbuzz)](https://docs.rs/ferroui-harfbuzz) |
| [`ferroui-direct2d`](https://crates.io/crates/ferroui-direct2d) | Windows system GPU rendering and text with Direct2D, Direct3D 11, DirectWrite and WIC | [![version](https://img.shields.io/crates/v/ferroui-direct2d.svg)](https://crates.io/crates/ferroui-direct2d) | [![downloads](https://img.shields.io/crates/d/ferroui-direct2d.svg)](https://crates.io/crates/ferroui-direct2d) | [![docs.rs](https://img.shields.io/docsrs/ferroui-direct2d)](https://docs.rs/ferroui-direct2d) |
| [`ferroui-render3d`](https://crates.io/crates/ferroui-render3d) | The renderer of FerroUI's 3D scenes: the CPU reference rasterizer, the shader and the wgpu executor, the shared uniform layouts and the output cache of Viewport3D | [![version](https://img.shields.io/crates/v/ferroui-render3d.svg)](https://crates.io/crates/ferroui-render3d) | [![downloads](https://img.shields.io/crates/d/ferroui-render3d.svg)](https://crates.io/crates/ferroui-render3d) | [![docs.rs](https://img.shields.io/docsrs/ferroui-render3d)](https://docs.rs/ferroui-render3d) |
| [`ferroui-metal`](https://crates.io/crates/ferroui-metal) | The Metal platform contracts of FerroUI: the device, the surface of a top-level and the import of external objects | [![version](https://img.shields.io/crates/v/ferroui-metal.svg)](https://crates.io/crates/ferroui-metal) | [![downloads](https://img.shields.io/crates/d/ferroui-metal.svg)](https://crates.io/crates/ferroui-metal) | [![docs.rs](https://img.shields.io/docsrs/ferroui-metal)](https://docs.rs/ferroui-metal) |
| [`ferroui-opengl`](https://crates.io/crates/ferroui-opengl) | The OpenGL platform contracts of FerroUI: contexts, surfaces and the entry points the framework itself uses | [![version](https://img.shields.io/crates/v/ferroui-opengl.svg)](https://crates.io/crates/ferroui-opengl) | [![downloads](https://img.shields.io/crates/d/ferroui-opengl.svg)](https://crates.io/crates/ferroui-opengl) | [![docs.rs](https://img.shields.io/docsrs/ferroui-opengl)](https://docs.rs/ferroui-opengl) |
| [`ferroui-quartz`](https://crates.io/crates/ferroui-quartz) | Apple native renderer using Metal, Core Graphics, Core Text and ImageIO on macOS and iOS | [![version](https://img.shields.io/crates/v/ferroui-quartz.svg)](https://crates.io/crates/ferroui-quartz) | [![downloads](https://img.shields.io/crates/d/ferroui-quartz.svg)](https://crates.io/crates/ferroui-quartz) | [![docs.rs](https://img.shields.io/docsrs/ferroui-quartz)](https://docs.rs/ferroui-quartz) |
| [`ferroui-vulkan`](https://crates.io/crates/ferroui-vulkan) | The Vulkan platform contracts of FerroUI: the instance, the device, the graphics context, the swap chain render target of a surface and the import of external objects | [![version](https://img.shields.io/crates/v/ferroui-vulkan.svg)](https://crates.io/crates/ferroui-vulkan) | [![downloads](https://img.shields.io/crates/d/ferroui-vulkan.svg)](https://crates.io/crates/ferroui-vulkan) | [![docs.rs](https://img.shields.io/docsrs/ferroui-vulkan)](https://docs.rs/ferroui-vulkan) |
| [`ferroui-skia`](https://crates.io/crates/ferroui-skia) | The Skia render backend of FerroUI: Graphite on Metal, Ganesh on WebGL and raster | [![version](https://img.shields.io/crates/v/ferroui-skia.svg)](https://crates.io/crates/ferroui-skia) | [![downloads](https://img.shields.io/crates/d/ferroui-skia.svg)](https://crates.io/crates/ferroui-skia) | [![docs.rs](https://img.shields.io/docsrs/ferroui-skia)](https://docs.rs/ferroui-skia) |
| [`ferroui-vello`](https://crates.io/crates/ferroui-vello) | The Vello render backend: the render contracts of the base library on kurbo, peniko and the renderers of the Vello project | [![version](https://img.shields.io/crates/v/ferroui-vello.svg)](https://crates.io/crates/ferroui-vello) | [![downloads](https://img.shields.io/crates/d/ferroui-vello.svg)](https://crates.io/crates/ferroui-vello) | [![docs.rs](https://img.shields.io/docsrs/ferroui-vello)](https://docs.rs/ferroui-vello) |

**Platforms**

| Crate | Description | Version | Downloads | Documentation |
|---|---|---|---|---|
| [`ferroui-microcom`](https://crates.io/crates/ferroui-microcom) | The COM-style interop runtime of FerroUI, which its native platform backend is built on | [![version](https://img.shields.io/crates/v/ferroui-microcom.svg)](https://crates.io/crates/ferroui-microcom) | [![downloads](https://img.shields.io/crates/d/ferroui-microcom.svg)](https://crates.io/crates/ferroui-microcom) | [![docs.rs](https://img.shields.io/docsrs/ferroui-microcom)](https://docs.rs/ferroui-microcom) |
| [`ferroui-freedesktop`](https://crates.io/crates/ferroui-freedesktop) | The FreeDesktop services of FerroUI for Linux desktops: D-Bus input methods, portals, menus, tray icons and accessibility over AT-SPI | [![version](https://img.shields.io/crates/v/ferroui-freedesktop.svg)](https://crates.io/crates/ferroui-freedesktop) | [![downloads](https://img.shields.io/crates/d/ferroui-freedesktop.svg)](https://crates.io/crates/ferroui-freedesktop) | [![docs.rs](https://img.shields.io/docsrs/ferroui-freedesktop)](https://docs.rs/ferroui-freedesktop) |
| [`ferroui-media-opengl`](https://crates.io/crates/ferroui-media-opengl) | Render-thread immutable native GL frame production and presentation | [![version](https://img.shields.io/crates/v/ferroui-media-opengl.svg)](https://crates.io/crates/ferroui-media-opengl) | [![downloads](https://img.shields.io/crates/d/ferroui-media-opengl.svg)](https://crates.io/crates/ferroui-media-opengl) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-opengl)](https://docs.rs/ferroui-media-opengl) |
| [`ferroui-media-apple`](https://crates.io/crates/ferroui-media-apple) | CoreVideo ownership and IOSurface imports shared by media producers | [![version](https://img.shields.io/crates/v/ferroui-media-apple.svg)](https://crates.io/crates/ferroui-media-apple) | [![downloads](https://img.shields.io/crates/d/ferroui-media-apple.svg)](https://crates.io/crates/ferroui-media-apple) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-apple)](https://docs.rs/ferroui-media-apple) |
| [`ferroui-media-camera-apple`](https://crates.io/crates/ferroui-media-camera-apple) | AVFoundation camera capture with shared CoreVideo frames | [![version](https://img.shields.io/crates/v/ferroui-media-camera-apple.svg)](https://crates.io/crates/ferroui-media-camera-apple) | [![downloads](https://img.shields.io/crates/d/ferroui-media-camera-apple.svg)](https://crates.io/crates/ferroui-media-camera-apple) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-camera-apple)](https://docs.rs/ferroui-media-camera-apple) |
| [`ferroui-media-linux`](https://crates.io/crates/ferroui-media-linux) | GStreamer DMA-BUF sessions and native EGL frame ownership | [![version](https://img.shields.io/crates/v/ferroui-media-linux.svg)](https://crates.io/crates/ferroui-media-linux) | [![downloads](https://img.shields.io/crates/d/ferroui-media-linux.svg)](https://crates.io/crates/ferroui-media-linux) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-linux)](https://docs.rs/ferroui-media-linux) |
| [`ferroui-media-camera-linux`](https://crates.io/crates/ferroui-media-camera-linux) | Portal PipeWire and explicit V4L2 camera profiles | [![version](https://img.shields.io/crates/v/ferroui-media-camera-linux.svg)](https://crates.io/crates/ferroui-media-camera-linux) | [![downloads](https://img.shields.io/crates/d/ferroui-media-camera-linux.svg)](https://crates.io/crates/ferroui-media-camera-linux) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-camera-linux)](https://docs.rs/ferroui-media-camera-linux) |
| [`ferroui-media-metal`](https://crates.io/crates/ferroui-media-metal) | Independent Metal texture production and renderer-host encoding on the active device | [![version](https://img.shields.io/crates/v/ferroui-media-metal.svg)](https://crates.io/crates/ferroui-media-metal) | [![downloads](https://img.shields.io/crates/d/ferroui-media-metal.svg)](https://crates.io/crates/ferroui-media-metal) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-metal)](https://docs.rs/ferroui-media-metal) |
| [`ferroui-media-qr-apple`](https://crates.io/crates/ferroui-media-qr-apple) | Optional offline Vision QR recognition of retained CoreVideo frames | [![version](https://img.shields.io/crates/v/ferroui-media-qr-apple.svg)](https://crates.io/crates/ferroui-media-qr-apple) | [![downloads](https://img.shields.io/crates/d/ferroui-media-qr-apple.svg)](https://crates.io/crates/ferroui-media-qr-apple) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-qr-apple)](https://docs.rs/ferroui-media-qr-apple) |
| [`ferroui-media-video-apple`](https://crates.io/crates/ferroui-media-video-apple) | AVFoundation video playback with shared CoreVideo frames | [![version](https://img.shields.io/crates/v/ferroui-media-video-apple.svg)](https://crates.io/crates/ferroui-media-video-apple) | [![downloads](https://img.shields.io/crates/d/ferroui-media-video-apple.svg)](https://crates.io/crates/ferroui-media-video-apple) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-video-apple)](https://docs.rs/ferroui-media-video-apple) |
| [`ferroui-media-video-linux`](https://crates.io/crates/ferroui-media-video-linux) | GStreamer native audio and video playback | [![version](https://img.shields.io/crates/v/ferroui-media-video-linux.svg)](https://crates.io/crates/ferroui-media-video-linux) | [![downloads](https://img.shields.io/crates/d/ferroui-media-video-linux.svg)](https://crates.io/crates/ferroui-media-video-linux) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-video-linux)](https://docs.rs/ferroui-media-video-linux) |
| [`ferroui-android`](https://crates.io/crates/ferroui-android) | The Android platform of FerroUI: a view in an activity, rendered through EGL or to the native window | [![version](https://img.shields.io/crates/v/ferroui-android.svg)](https://crates.io/crates/ferroui-android) | [![downloads](https://img.shields.io/crates/d/ferroui-android.svg)](https://crates.io/crates/ferroui-android) | [![docs.rs](https://img.shields.io/docsrs/ferroui-android)](https://docs.rs/ferroui-android) |
| [`ferroui-media-android`](https://crates.io/crates/ferroui-media-android) | Shared Android SurfaceTexture frame production without preview readback | [![version](https://img.shields.io/crates/v/ferroui-media-android.svg)](https://crates.io/crates/ferroui-media-android) | [![downloads](https://img.shields.io/crates/d/ferroui-media-android.svg)](https://crates.io/crates/ferroui-media-android) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-android)](https://docs.rs/ferroui-media-android) |
| [`ferroui-media-camera-android`](https://crates.io/crates/ferroui-media-camera-android) | CameraX photo and silent video capture with shared Android GPU preview | [![version](https://img.shields.io/crates/v/ferroui-media-camera-android.svg)](https://crates.io/crates/ferroui-media-camera-android) | [![downloads](https://img.shields.io/crates/d/ferroui-media-camera-android.svg)](https://crates.io/crates/ferroui-media-camera-android) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-camera-android)](https://docs.rs/ferroui-media-camera-android) |
| [`ferroui-media-qr-android`](https://crates.io/crates/ferroui-media-qr-android) | Optional bundled offline Android QR analysis of CameraX images | [![version](https://img.shields.io/crates/v/ferroui-media-qr-android.svg)](https://crates.io/crates/ferroui-media-qr-android) | [![downloads](https://img.shields.io/crates/d/ferroui-media-qr-android.svg)](https://crates.io/crates/ferroui-media-qr-android) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-qr-android)](https://docs.rs/ferroui-media-qr-android) |
| [`ferroui-media-video-android`](https://crates.io/crates/ferroui-media-video-android) | Android native playback and audio with shared GPU frame output | [![version](https://img.shields.io/crates/v/ferroui-media-video-android.svg)](https://crates.io/crates/ferroui-media-video-android) | [![downloads](https://img.shields.io/crates/d/ferroui-media-video-android.svg)](https://crates.io/crates/ferroui-media-video-android) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-video-android)](https://docs.rs/ferroui-media-video-android) |
| [`ferroui-native`](https://crates.io/crates/ferroui-native) | The macOS platform of FerroUI: windows, input, clipboard, drag and drop, menus and Metal and OpenGL graphics over a native library | [![version](https://img.shields.io/crates/v/ferroui-native.svg)](https://crates.io/crates/ferroui-native) | [![downloads](https://img.shields.io/crates/d/ferroui-native.svg)](https://crates.io/crates/ferroui-native) | [![docs.rs](https://img.shields.io/docsrs/ferroui-native)](https://docs.rs/ferroui-native) |
| [`ferroui-headless`](https://crates.io/crates/ferroui-headless) | The headless platform of FerroUI: windows without a screen, driven by simulated input, for tests | [![version](https://img.shields.io/crates/v/ferroui-headless.svg)](https://crates.io/crates/ferroui-headless) | [![downloads](https://img.shields.io/crates/d/ferroui-headless.svg)](https://crates.io/crates/ferroui-headless) | [![docs.rs](https://img.shields.io/docsrs/ferroui-headless)](https://docs.rs/ferroui-headless) |
| [`ferroui-headless-vnc`](https://crates.io/crates/ferroui-headless-vnc) | The VNC server of the headless platform of FerroUI: an application runs without a screen and is seen and driven through a VNC viewer | [![version](https://img.shields.io/crates/v/ferroui-headless-vnc.svg)](https://crates.io/crates/ferroui-headless-vnc) | [![downloads](https://img.shields.io/crates/d/ferroui-headless-vnc.svg)](https://crates.io/crates/ferroui-headless-vnc) | [![docs.rs](https://img.shields.io/docsrs/ferroui-headless-vnc)](https://docs.rs/ferroui-headless-vnc) |
| [`ferroui-ios`](https://crates.io/crates/ferroui-ios) | The iOS platform of FerroUI: a UIKit view, touch input and Metal and OpenGL ES graphics | [![version](https://img.shields.io/crates/v/ferroui-ios.svg)](https://crates.io/crates/ferroui-ios) | [![downloads](https://img.shields.io/crates/d/ferroui-ios.svg)](https://crates.io/crates/ferroui-ios) | [![docs.rs](https://img.shields.io/docsrs/ferroui-ios)](https://docs.rs/ferroui-ios) |
| [`ferroui-linuxframebuffer`](https://crates.io/crates/ferroui-linuxframebuffer) | The Linux framebuffer platform of FerroUI: one full-screen top-level on a framebuffer device or a KMS output, with input from the kernel's input devices | [![version](https://img.shields.io/crates/v/ferroui-linuxframebuffer.svg)](https://crates.io/crates/ferroui-linuxframebuffer) | [![downloads](https://img.shields.io/crates/d/ferroui-linuxframebuffer.svg)](https://crates.io/crates/ferroui-linuxframebuffer) | [![docs.rs](https://img.shields.io/docsrs/ferroui-linuxframebuffer)](https://docs.rs/ferroui-linuxframebuffer) |
| [`ferroui-browser`](https://crates.io/crates/ferroui-browser) | The browser platform of FerroUI: a top-level in an element of a web page, rendered with WebGL or to a 2D canvas | [![version](https://img.shields.io/crates/v/ferroui-browser.svg)](https://crates.io/crates/ferroui-browser) | [![downloads](https://img.shields.io/crates/d/ferroui-browser.svg)](https://crates.io/crates/ferroui-browser) | [![docs.rs](https://img.shields.io/docsrs/ferroui-browser)](https://docs.rs/ferroui-browser) |
| [`ferroui-media-browser`](https://crates.io/crates/ferroui-media-browser) | Page-owned WebGL frame storage and direct texture presentation | [![version](https://img.shields.io/crates/v/ferroui-media-browser.svg)](https://crates.io/crates/ferroui-media-browser) | [![downloads](https://img.shields.io/crates/d/ferroui-media-browser.svg)](https://crates.io/crates/ferroui-media-browser) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-browser)](https://docs.rs/ferroui-media-browser) |
| [`ferroui-media-camera-browser`](https://crates.io/crates/ferroui-media-camera-browser) | Explicit browser camera acquisition and shared WebGL preview | [![version](https://img.shields.io/crates/v/ferroui-media-camera-browser.svg)](https://crates.io/crates/ferroui-media-camera-browser) | [![downloads](https://img.shields.io/crates/d/ferroui-media-camera-browser.svg)](https://crates.io/crates/ferroui-media-camera-browser) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-camera-browser)](https://docs.rs/ferroui-media-camera-browser) |
| [`ferroui-media-video-browser`](https://crates.io/crates/ferroui-media-video-browser) | Native browser playback with shared WebGL frame output | [![version](https://img.shields.io/crates/v/ferroui-media-video-browser.svg)](https://crates.io/crates/ferroui-media-video-browser) | [![downloads](https://img.shields.io/crates/d/ferroui-media-video-browser.svg)](https://crates.io/crates/ferroui-media-video-browser) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-video-browser)](https://docs.rs/ferroui-media-video-browser) |
| [`ferroui-win32`](https://crates.io/crates/ferroui-win32) | The Windows platform backend: windows, the message loop, input, screens and the software surface over the Win32 API | [![version](https://img.shields.io/crates/v/ferroui-win32.svg)](https://crates.io/crates/ferroui-win32) | [![downloads](https://img.shields.io/crates/d/ferroui-win32.svg)](https://crates.io/crates/ferroui-win32) | [![docs.rs](https://img.shields.io/docsrs/ferroui-win32)](https://docs.rs/ferroui-win32) |
| [`ferroui-media-windows`](https://crates.io/crates/ferroui-media-windows) | Media Foundation DXGI storage and compatible ANGLE device interop | [![version](https://img.shields.io/crates/v/ferroui-media-windows.svg)](https://crates.io/crates/ferroui-media-windows) | [![downloads](https://img.shields.io/crates/d/ferroui-media-windows.svg)](https://crates.io/crates/ferroui-media-windows) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-windows)](https://docs.rs/ferroui-media-windows) |
| [`ferroui-media-camera-windows`](https://crates.io/crates/ferroui-media-camera-windows) | Explicit Media Foundation camera acquisition and JPEG snapshots | [![version](https://img.shields.io/crates/v/ferroui-media-camera-windows.svg)](https://crates.io/crates/ferroui-media-camera-windows) | [![downloads](https://img.shields.io/crates/d/ferroui-media-camera-windows.svg)](https://crates.io/crates/ferroui-media-camera-windows) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-camera-windows)](https://docs.rs/ferroui-media-camera-windows) |
| [`ferroui-media-video-windows`](https://crates.io/crates/ferroui-media-video-windows) | Media Foundation playback with native WASAPI audio timing | [![version](https://img.shields.io/crates/v/ferroui-media-video-windows.svg)](https://crates.io/crates/ferroui-media-video-windows) | [![downloads](https://img.shields.io/crates/d/ferroui-media-video-windows.svg)](https://crates.io/crates/ferroui-media-video-windows) | [![docs.rs](https://img.shields.io/docsrs/ferroui-media-video-windows)](https://docs.rs/ferroui-media-video-windows) |
| [`ferroui-winui`](https://crates.io/crates/ferroui-winui) | FerroUI content inside a WinUI 3 (Windows App SDK) application: a swap chain panel with pointer, keyboard and text input, cursors, drag and drop and automation | [![version](https://img.shields.io/crates/v/ferroui-winui.svg)](https://crates.io/crates/ferroui-winui) | [![downloads](https://img.shields.io/crates/d/ferroui-winui.svg)](https://crates.io/crates/ferroui-winui) | [![docs.rs](https://img.shields.io/docsrs/ferroui-winui)](https://docs.rs/ferroui-winui) |
| [`ferroui-x11`](https://crates.io/crates/ferroui-x11) | The X11 windowing platform of FerroUI for Linux | [![version](https://img.shields.io/crates/v/ferroui-x11.svg)](https://crates.io/crates/ferroui-x11) | [![downloads](https://img.shields.io/crates/d/ferroui-x11.svg)](https://crates.io/crates/ferroui-x11) | [![docs.rs](https://img.shields.io/docsrs/ferroui-x11)](https://docs.rs/ferroui-x11) |
| [`ferroui-desktop`](https://crates.io/crates/ferroui-desktop) | The desktop entry point of FerroUI: platform detection with the default render and text shaping backends | [![version](https://img.shields.io/crates/v/ferroui-desktop.svg)](https://crates.io/crates/ferroui-desktop) | [![downloads](https://img.shields.io/crates/d/ferroui-desktop.svg)](https://crates.io/crates/ferroui-desktop) | [![docs.rs](https://img.shields.io/docsrs/ferroui-desktop)](https://docs.rs/ferroui-desktop) |
| [`ferroui-wayland`](https://crates.io/crates/ferroui-wayland) | The Wayland platform of FerroUI for Linux: toplevels and popups over xdg-shell, pointer, keyboard, touch and text input, clipboard and drag and drop, rendered through shared memory, EGL or a dmabuf swap chain | [![version](https://img.shields.io/crates/v/ferroui-wayland.svg)](https://crates.io/crates/ferroui-wayland) | [![downloads](https://img.shields.io/crates/d/ferroui-wayland.svg)](https://crates.io/crates/ferroui-wayland) | [![docs.rs](https://img.shields.io/docsrs/ferroui-wayland)](https://docs.rs/ferroui-wayland) |

**Tools and designer support**

| Crate | Description | Version | Downloads | Documentation |
|---|---|---|---|---|
| [`ferroui-designer-core`](https://crates.io/crates/ferroui-designer-core) | Source-preserving XAML document, syntax, transactions and history for FerroUI visual designers | [![version](https://img.shields.io/crates/v/ferroui-designer-core.svg)](https://crates.io/crates/ferroui-designer-core) | [![downloads](https://img.shields.io/crates/d/ferroui-designer-core.svg)](https://crates.io/crates/ferroui-designer-core) | [![docs.rs](https://img.shields.io/docsrs/ferroui-designer-core)](https://docs.rs/ferroui-designer-core) |
| [`ferroui-designer-animation`](https://crates.io/crates/ferroui-designer-animation) | Portable timeline authoring, deterministic animation sampling and XAML animation interchange for FerroUI designers | [![version](https://img.shields.io/crates/v/ferroui-designer-animation.svg)](https://crates.io/crates/ferroui-designer-animation) | [![downloads](https://img.shields.io/crates/d/ferroui-designer-animation.svg)](https://crates.io/crates/ferroui-designer-animation) | [![docs.rs](https://img.shields.io/docsrs/ferroui-designer-animation)](https://docs.rs/ferroui-designer-animation) |
| [`ferroui-designer-collaboration`](https://crates.io/crates/ferroui-designer-collaboration) | Transport-independent replicated XAML designer model, synchronization and presence | [![version](https://img.shields.io/crates/v/ferroui-designer-collaboration.svg)](https://crates.io/crates/ferroui-designer-collaboration) | [![downloads](https://img.shields.io/crates/d/ferroui-designer-collaboration.svg)](https://crates.io/crates/ferroui-designer-collaboration) | [![docs.rs](https://img.shields.io/docsrs/ferroui-designer-collaboration)](https://docs.rs/ferroui-designer-collaboration) |
| [`ferroui-designer-project`](https://crates.io/crates/ferroui-designer-project) | Portable FerroUI solution discovery, document buffers, resource URIs and cancellable build tasks | [![version](https://img.shields.io/crates/v/ferroui-designer-project.svg)](https://crates.io/crates/ferroui-designer-project) | [![downloads](https://img.shields.io/crates/d/ferroui-designer-project.svg)](https://crates.io/crates/ferroui-designer-project) | [![docs.rs](https://img.shields.io/docsrs/ferroui-designer-project)](https://docs.rs/ferroui-designer-project) |
| [`ferroui-designer-language`](https://crates.io/crates/ferroui-designer-language) | XAML language services and stdio language server for FerroUI visual designers | [![version](https://img.shields.io/crates/v/ferroui-designer-language.svg)](https://crates.io/crates/ferroui-designer-language) | [![downloads](https://img.shields.io/crates/d/ferroui-designer-language.svg)](https://crates.io/crates/ferroui-designer-language) | [![docs.rs](https://img.shields.io/docsrs/ferroui-designer-language)](https://docs.rs/ferroui-designer-language) |
| [`ferroui-designer-tools`](https://crates.io/crates/ferroui-designer-tools) | Portable panel layout adapters, property metadata, selection geometry and manipulation plans for FerroUI designers | [![version](https://img.shields.io/crates/v/ferroui-designer-tools.svg)](https://crates.io/crates/ferroui-designer-tools) | [![downloads](https://img.shields.io/crates/d/ferroui-designer-tools.svg)](https://crates.io/crates/ferroui-designer-tools) | [![docs.rs](https://img.shields.io/docsrs/ferroui-designer-tools)](https://docs.rs/ferroui-designer-tools) |
| [`ferroui-hot-patch`](https://crates.io/crates/ferroui-hot-patch) | Development-only FerroUI hot-patch support | [![version](https://img.shields.io/crates/v/ferroui-hot-patch.svg)](https://crates.io/crates/ferroui-hot-patch) | [![downloads](https://img.shields.io/crates/d/ferroui-hot-patch.svg)](https://crates.io/crates/ferroui-hot-patch) | [![docs.rs](https://img.shields.io/docsrs/ferroui-hot-patch)](https://docs.rs/ferroui-hot-patch) |
| [`ferroui-protranslate-studio`](https://crates.io/crates/ferroui-protranslate-studio) | Portable localization catalog editing, persistence and AI translation workflow | [![version](https://img.shields.io/crates/v/ferroui-protranslate-studio.svg)](https://crates.io/crates/ferroui-protranslate-studio) | [![downloads](https://img.shields.io/crates/d/ferroui-protranslate-studio.svg)](https://crates.io/crates/ferroui-protranslate-studio) | [![docs.rs](https://img.shields.io/docsrs/ferroui-protranslate-studio)](https://docs.rs/ferroui-protranslate-studio) |
| [`ferroui-remote-protocol`](https://crates.io/crates/ferroui-remote-protocol) | The remote protocol of FerroUI: the messages of the previewer and of remote rendering, their BSON serialization and the transports that carry them | [![version](https://img.shields.io/crates/v/ferroui-remote-protocol.svg)](https://crates.io/crates/ferroui-remote-protocol) | [![downloads](https://img.shields.io/crates/d/ferroui-remote-protocol.svg)](https://crates.io/crates/ferroui-remote-protocol) | [![docs.rs](https://img.shields.io/docsrs/ferroui-remote-protocol)](https://docs.rs/ferroui-remote-protocol) |
| [`microcom-codegen`](https://crates.io/crates/microcom-codegen) | Code generator of the FerroUI interop runtime: a C++ header and Rust bindings from an interface definition file | [![version](https://img.shields.io/crates/v/microcom-codegen.svg)](https://crates.io/crates/microcom-codegen) | [![downloads](https://img.shields.io/crates/d/microcom-codegen.svg)](https://crates.io/crates/microcom-codegen) | [![docs.rs](https://img.shields.io/docsrs/microcom-codegen)](https://docs.rs/microcom-codegen) |
| [`ferroui-hot-reload`](https://crates.io/crates/ferroui-hot-reload) | Development-only FerroUI hot-reload support | [![version](https://img.shields.io/crates/v/ferroui-hot-reload.svg)](https://crates.io/crates/ferroui-hot-reload) | [![downloads](https://img.shields.io/crates/d/ferroui-hot-reload.svg)](https://crates.io/crates/ferroui-hot-reload) | [![docs.rs](https://img.shields.io/docsrs/ferroui-hot-reload)](https://docs.rs/ferroui-hot-reload) |
| [`ferroui-inspect`](https://crates.io/crates/ferroui-inspect) | Opt-in application inspection core for FerroUI, shared by its MCP server and its Chrome DevTools Protocol endpoint | [![version](https://img.shields.io/crates/v/ferroui-inspect.svg)](https://crates.io/crates/ferroui-inspect) | [![downloads](https://img.shields.io/crates/d/ferroui-inspect.svg)](https://crates.io/crates/ferroui-inspect) | [![docs.rs](https://img.shields.io/docsrs/ferroui-inspect)](https://docs.rs/ferroui-inspect) |
| [`ferroui-mcp`](https://crates.io/crates/ferroui-mcp) | Opt-in application inspection MCP server for FerroUI | [![version](https://img.shields.io/crates/v/ferroui-mcp.svg)](https://crates.io/crates/ferroui-mcp) | [![downloads](https://img.shields.io/crates/d/ferroui-mcp.svg)](https://crates.io/crates/ferroui-mcp) | [![docs.rs](https://img.shields.io/docsrs/ferroui-mcp)](https://docs.rs/ferroui-mcp) |
| [`ferroui-designer-collaboration-host`](https://crates.io/crates/ferroui-designer-collaboration-host) | Durable authenticated designer rooms, reconnecting clients and an MCP collaboration service | [![version](https://img.shields.io/crates/v/ferroui-designer-collaboration-host.svg)](https://crates.io/crates/ferroui-designer-collaboration-host) | [![downloads](https://img.shields.io/crates/d/ferroui-designer-collaboration-host.svg)](https://crates.io/crates/ferroui-designer-collaboration-host) | [![docs.rs](https://img.shields.io/docsrs/ferroui-designer-collaboration-host)](https://docs.rs/ferroui-designer-collaboration-host) |
| [`ferroui-designer-support`](https://crates.io/crates/ferroui-designer-support) | Designer support of FerroUI: the loader of the previewed window and the previewer that talks to an IDE over the remote protocol | [![version](https://img.shields.io/crates/v/ferroui-designer-support.svg)](https://crates.io/crates/ferroui-designer-support) | [![downloads](https://img.shields.io/crates/d/ferroui-designer-support.svg)](https://crates.io/crates/ferroui-designer-support) | [![docs.rs](https://img.shields.io/docsrs/ferroui-designer-support)](https://docs.rs/ferroui-designer-support) |
| [`ferroui-capi`](https://crates.io/crates/ferroui-capi) | The universal C ABI of FerroUI: opaque integer handles, interned type, property and event IDs, scalar setters and getters, callbacks with integer tokens and the UI thread rule, with a generated C header that every language binds to | [![version](https://img.shields.io/crates/v/ferroui-capi.svg)](https://crates.io/crates/ferroui-capi) | [![downloads](https://img.shields.io/crates/d/ferroui-capi.svg)](https://crates.io/crates/ferroui-capi) | [![docs.rs](https://img.shields.io/docsrs/ferroui-capi)](https://docs.rs/ferroui-capi) |
| [`ferroui-osprey-native`](https://crates.io/crates/ferroui-osprey-native) | An Osprey Native host on FerroUI: an Osprey application compiled as a C library runs unchanged, its regions drawn with FerroUI controls and its scenes with FerroUI's drawing context | [![version](https://img.shields.io/crates/v/ferroui-osprey-native.svg)](https://crates.io/crates/ferroui-osprey-native) | [![downloads](https://img.shields.io/crates/d/ferroui-osprey-native.svg)](https://crates.io/crates/ferroui-osprey-native) | [![docs.rs](https://img.shields.io/docsrs/ferroui-osprey-native)](https://docs.rs/ferroui-osprey-native) |
| [`ferroui-designer`](https://crates.io/crates/ferroui-designer) | Embeddable FerroUI visual XAML designer with native workspace, transactional preview and timeline | [![version](https://img.shields.io/crates/v/ferroui-designer.svg)](https://crates.io/crates/ferroui-designer) | [![downloads](https://img.shields.io/crates/d/ferroui-designer.svg)](https://crates.io/crates/ferroui-designer) | [![docs.rs](https://img.shields.io/docsrs/ferroui-designer)](https://docs.rs/ferroui-designer) |

<!-- crates-table:end -->

Two components are crates of the release with their own licences: the [Ribbon](components/FerroRibbon/README.md) (`ferroribbon`, `ferroribbon-core`, `ferroribbon-platform`; MIT, with Apache-2.0 portions in `ferroribbon`) and the [FerroBoard on-screen keyboard](components/FerroBoard/README.md) (`ferroboard-core`, `ferroboard-core-ferro`, `ferroboard-controls`; **Apache-2.0**), with a compiled test page in ControlCatalog under **Text → FerroBoard**. The facade names them with its features `ribbon` and `board`.

## Getting started

Clone the repository and build the workspace:

```sh
git clone https://github.com/wieslawsoltes/FerroUI.git
cd FerroUI
cargo build --workspace
```

Run the examples:

```sh
# A minimal application through the facade crate and its prelude, with the Fluent theme
cargo run -p ferroui --example hello

# The same with the crates named one by one
cargo run -p ferroui-desktop --example hello_window

# Themed controls, Simple theme (add -- --fluent for the Fluent theme)
cargo run -p ferroui-themes-simple --example themed_window

# Hello, World! in the WinUI 3 theme, in XAML (samples/HelloWorld), and in each style of the
# declarative Rust API: builders, rsx!, a component with hooks, a component in XAML
cargo run -p hello-world
cargo run -p hello-world-builders
cargo run -p hello-world-macros
cargo run -p hello-world-hooks
cargo run -p hello-world-component-host

# The ControlCatalog sample application
cargo run -p control-catalog-desktop

# The TreeDataGrid demo (its pages are also the page TreeDataGrid of the ControlCatalog)
cargo run -p treedatagrid-demo

# The custom effects gallery: the effects of the library on Visual.Effect, one section per
# family (its sections are also the pages of the section Custom effects of the ControlCatalog)
cargo run -p custom-effects

# A sales report across pages with headers, footers and a table, in a print preview, printed
# through the print dialog or saved as PDF (its report is also the Printing page of the
# ControlCatalog; docs/printing.md)
cargo run -p print-report

# Charts: compiled XAML, line/area/bar series, shared live data and light/dark resources
cargo run -p charts-demo --features desktop

# LiveCharts: Cartesian and pie charts of the LiveCharts2 port, compiled XAML and live data
cargo run -p livecharts-demo --features desktop --bin livecharts-demo

# ReactiveDemo, the getting-started sample of ReactiveUI: a crates.io browser on the WinUI 3
# theme (add --no-default-features to search an in-memory catalogue instead of crates.io)
cargo run -p reactive-demo

# The example of the ReactiveUI integration, with a DynamicData page, on the WinUI 3 theme
cargo run -p reactiveui-example

# The gallery of the WinUI theme (its capture mode and its comparison with WinUI 3 on Windows:
# docs/porting/winui-theme-gallery.md)
cargo run -p winui-theme-gallery --bin winui-theme-gallery
```

The ControlCatalog runs on the other platforms too: on Linux it takes the Wayland backend when a compositor is reachable, as the original sample does (`FERROUI_CATALOG_WAYLAND=0` keeps X11), on the framebuffer with `--fbdev` or `--drm`, and on the headless platform behind a VNC server with `--vnc`; in the browser through `scripts/build-browser.sh control-catalog-browser`; on iOS through `scripts/ios/sim-catalog.sh` and on Android through `scripts/android/emu-catalog.sh`. The platform documents under [docs/porting](docs/porting) have the details.

Run the tests:

```sh
cargo test --workspace
```

### A minimal application

An application is a class derived from `Application` that creates its main window when the framework has finished initialising. With the facade crate everything it names comes from `ferroui::prelude`:

```rust
use ferroui::prelude::*;
use std::rc::Rc;

#[repr(C)]
pub struct App {
    base: Application,
}

ferro_class!(App: Application);
ferro_impl_classes!(App: FerroObjectImpl);

impl NewApplication for App {
    fn new_application() -> Ref<Self> {
        instantiate(Self { base: Application::construct() })
    }
}

impl ApplicationImpl for App {
    fn initialize(this: &Self) {
        Self::parent_initialize(this);
        this.styles().add(FluentTheme::new().as_style());
    }

    fn on_framework_initialization_completed(this: &Self) {
        let lifetime = this.application_lifetime();
        if let Some(desktop) =
            lifetime.as_ref().and_then(|lifetime| lifetime.as_classic_desktop_style_application_lifetime())
        {
            desktop.set_main_window(Some(create_main_window()));
        }
        Self::parent_on_framework_initialization_completed(this);
    }
}

fn create_main_window() -> Ref<Window> {
    let text = TextBlock::new();
    text.set_text(Some("Hello from FerroUI"));
    text.set_font_size(24.0);

    let button = Button::new();
    button.set_content(Some(Rc::new("Click me".to_string())));
    button.click(|_, _| println!("Button clicked"));

    let panel = StackPanel::new();
    panel.set_spacing(12.0);
    panel.children().add(text);
    panel.children().add(button);

    let window = Window::new();
    window.set_title(Some("Hello".to_string()));
    window.set_content(Some(Control::boxed(panel)));
    window
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let exit_code = AppBuilder::configure::<App>()
        .use_platform_detect()
        .start_with_classic_desktop_lifetime(&args);
    std::process::ExitCode::from(exit_code as u8)
}
```

The complete programs are [`hello.rs`](src/FerroUI/examples/hello.rs) (the facade) and [`hello_window.rs`](src/FerroUI.Desktop/examples/hello_window.rs) (the crates one by one). The API is still changing; those examples are kept building and are the authoritative reference.

### Declarative Rust UI

`ferroui-view` writes user interfaces in Rust, on the same controls, themes, styles and bindings as markup. A component can run once and let its properties follow signals (the model of SolidJS and Leptos), or run again when its state changes and let a reconciler patch the controls (the model of React):

```rust
use ferroui_base::layout::Orientation;
use ferroui_view::prelude::*;

#[component(rerender)]
fn Counter() -> Element {
    let count = use_signal(|| 0);
    rsx! {
        StackPanel { orientation: Orientation::Horizontal, spacing: 8.0,
            TextBlock { text: format!("Clicked {} times", count.get()) }
            Button { class: "accent", on_click: move |_| count.update(|c| *c += 1), "Click" }
        }
    }
}

fn main() {
    ferroui_view::launch(|| rsx! { Window { title: "Counter", Counter {} } });
}
```

| The gallery of the API (light and dark, a TreeDataGrid and a colour view from their builders) | CRUD of 7GUIs as a component with hooks |
|---|---|
| ![The ViewGallery sample](docs/images/declarative-ui/view-gallery.png) | ![CRUD with hooks](docs/images/seven-guis/hooks-crud.png) |

| Area | What it gives | API |
|---|---|---|
| Builders | A builder per control and setter per property and routed event, generated from the sources of the controls; the TreeDataGrid, the colour picker, the dialogs and the ReactiveUI controls behind features | `button()`, `stack_panel().child(..)`, `.set(property, value)`, `.bind(property, binding)` |
| Markup in Rust | Elements, attributes, attached properties, text, conditions and loops | `rsx! { Grid { Grid.row: 1, Button { on_click: f, "Go" } } }` |
| Fine-grained state | Signals, memos, effects and owners; a property follows a signal or a closure; two-way values | `signal`, `memo`, `effect`, `text: count`, `text: name.two_way()` |
| Children that follow state | Keyed lists, conditions, computed children | `for_each`, `show`, `show_else`, `dynamic` |
| Components | Run once, or run again; a component that runs again with comparable parameters is memoized by default (its parent's run skips it when they are equal) | `#[component]`, `#[component(rerender)]`, `#[component(rerender, always)]`, `rerender(..)` |
| Hooks and context | State and effects of a component that runs again; values provided to the components below | `use_signal`, `use_memo`, `use_effect`, `use_effect_with`, `use_hook`, `provide_context`, `use_context` |
| Reconciler | Siblings matched by key and by place, equal values left alone, handlers swapped in place, values following the same signal kept, keyed lists reordered with the fewest moves | automatic |
| XAML together | A component in XAML, XAML (run time or compiled) in a component, the data context of a view model | `ComponentHost`, `register_component`, `use_xaml`, `use_data_context` |
| Virtualized lists | Data templates whose items are components, recycled as the list scrolls | `template(\|item: T\| ..)` |
| Styles and themes | Styles with XAML selectors, the theme variant and resources followed live | `style("Button.accent").set(..)`, `styles: [..]`, `use_theme_variant`, `use_resource_as`, `ThemeVariantScope` |
| Motion | Transitions and key-frame animations of the port | `transition(property, ms(200))`, `transitions([..])`, `animation(..)`, `use_animation` |
| Popups | A popup's child and a context menu as elements | `Popup { .. }`, `context_menu: rsx! { ContextMenu { .. } }` |
| Tools | Hot reload of the literals of `rsx!`, diagnostics (keys, runaway components), an inspector of components on Shift+F12 | feature `hot-reload`, `set_diagnostics_handler`, `open_inspector` |
| Asynchronous data | A future run by a component on the dispatcher of the thread, started again when its dependencies change; its state shown pending, ready or failed; a timer for debouncing | `use_future(deps, \|deps\| future)`, `suspense(..)`, `AsyncState`, `sleep` |
| Error boundaries | A panic of a component below shows a fallback instead of ending the application; the child can be mounted again | `error_boundary(\|\| child, \|info\| fallback)`, `info.reset()` |
| Navigation | A router of views modelled on the routing of ReactiveUI: a stack of paths, routes with parameters | `router("/", vec![route("/people/:id", \|m\| ..)])`, `use_router().navigate(..)`, `navigate_back`, `navigate_and_reset` |
| Samples | Hello, World! in each style; the 7GUIs in builders, `rsx!` and hooks versions; XAML interoperation; the gallery; TodoMVC; ReactiveDemo as components | `samples/HelloWorld.Builders`, `.Macros`, `.Hooks`, `.ComponentHost`, `samples/SevenGuis`, `samples/ViewInterop`, `samples/ViewGallery`, `samples/TodoMvc`, `samples/ReactiveDemoComponents` |

For React developers, in short:

| React | FerroUI |
|---|---|
| JSX | `rsx!`, or the builders |
| function component | `#[component(rerender)]`, or `#[component]` that runs once |
| `useState`, `useReducer` | `use_signal` (a `Copy` signal: `get`, `set`, `update`) |
| `useEffect`, `useLayoutEffect` | `use_effect_with(deps, ..)` with `on_cleanup`; `use_effect` follows the signals it reads |
| `useMemo`, `useCallback` | `use_memo` (follows signals, no dependency list); handlers need no memoizing |
| `useContext` | `provide_context`, `use_context::<T>()` |
| `React.memo`, `key` | the default for comparable parameters (`always` opts out), `key: ..` |
| portals | `Popup` with a child element |
| react-window | a virtualized `ListBox` with `item_template: template(..)` |
| Fast Refresh, React DevTools | feature `hot-reload` (literals), the inspector (Shift+F12) |
| error boundaries, `Suspense` with data, React Router | `error_boundary`, `use_future` with `suspense`, `router` with `route` |
| no counterpart | a property that follows a signal updates without running anything; typed setters checked at compile time; two-way values; XAML and components inside each other |

The design is in [docs/declarative-ui.md](docs/declarative-ui.md), and the comparison with React in [docs/declarative-ui-react.md](docs/declarative-ui-react.md).

### Markup

Views can also be written in XAML, which the build compiles to Rust. FerroUI uses its own XML namespace:

```xml
<Window xmlns="https://github.com/ferroui"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="Hello">
  <StackPanel Margin="16" Spacing="8">
    <TextBlock Text="{Binding Greeting}" />
    <Button Content="Click" Command="{Binding ClickCommand}" />
  </StackPanel>
</Window>
```

### MVVM with ReactiveUI

FerroUI has ports of System.Reactive, DynamicData, Splat and ReactiveUI, one crate each, and an integration of ReactiveUI with the controls (`ferroui-reactiveui-controls`) that is set up with `use_reactive_ui` on the application builder. Only the integration depends on the user interface, so view models can be tested without a window. The guide [docs/mvvm.md](docs/mvvm.md) covers view models, property paths, commands, views, routing, reactive collections, threading and testing, with the two samples, `samples/ReactiveDemo` and `samples/ReactiveUIExample`.

| ReactiveDemo | The DynamicData page of the ReactiveUI example |
|---|---|
| ![ReactiveDemo, the getting-started sample of ReactiveUI as a crate browser, with the WinUI 3 theme on macOS](docs/porting/images/reactive_demo_winui_macos.png) | ![The DynamicData page of the ReactiveUI example: a searchable list of features with favourites sorted first](docs/porting/images/reactiveui_example_dynamicdata_winui_macos.png) |

### C and other languages

The crate `ferroui-capi` is a C ABI for every language: integer handles, type, property and event IDs looked up once by name, scalar setters and getters, callbacks with an integer token or user data, and the UI thread rule, with a C header generated from its sources. The guide [docs/c-abi.md](docs/c-abi.md) has the rules and a hello world in C (`make -C samples/CApi run`), and [docs/c-abi-languages.md](docs/c-abi-languages.md) how to use it from your language (the fastest path for each kind of work, callbacks, the signal table, controls written in your language); bindings for C++, Go, Dart, C# and other languages are built on it (#636).

### Developer tools

AI agents can inspect and drive a running application through the optional [MCP server](docs/mcp.md): visual, logical and automation trees, properties, styles, resources, input, screenshots and condition waits. ControlCatalog supports `--features mcp` with stdio or authenticated loopback HTTP, including headless runs.

Press F12 in a window of an application that attaches the developer tools to inspect it: its logical and visual trees, and a combined tree (the default view) that shows the parts of each template greyed out below the element, the properties of the selected control with where each value comes from and an editor for it, the styles and setters that apply, its layout, and the routed events as they travel. The tools are `ferroui-diagnostics`, a port of upstream's last open-source developer tools, in the WinUI 3 theme with TreeDataGrids for the trees and the property grid: a header in the title bar with a command bar for the common commands, a button that collapses the tree pane, and the views in a tab view. The desktop ControlCatalog attaches them when it is built with its `diagnostics` feature: `cargo run -p control-catalog-desktop --features diagnostics`.

![The developer tools on the ControlCatalog on macOS: the header and command bar in the title bar, the combined tree with the parts of the templates greyed out, the properties of a text block with their priorities, its layout and its value frames](docs/images/diagnostics/devtools.png)

Attach them once the application is set up (the ControlCatalog does it in `samples/ControlCatalog.Desktop/program.rs`), or use the feature `diagnostics` of the facade:

```rust
use ferroui_diagnostics::DevToolsExtensions;

let builder = builder.after_setup(|builder| {
    #[cfg(debug_assertions)]
    if let Some(application) = builder.instance() {
        application.attach_dev_tools();
    }
});
```

Remote inspection and automation are available through the opt-in [Chrome DevTools Protocol endpoint](docs/devtools-cdp.md):

```sh
FERROUI_CDP_PORT=9222 cargo run -p control-catalog-desktop --features cdp
```

Connect Chrome DevTools through `chrome://inspect`, or use a Playwright CDP session. The facade
feature is `devtools`; `ferroui-inspect` provides the shared inspection core. Browser builds can
opt into a JavaScript transport bridge. See the guide for supported commands and limitations.

## Repository layout

The crate of each directory is in the table of crates above.

| Path | Contents |
|---|---|
| `components/FerroRibbon` | The Ribbon: its libraries, the gallery for the desktop and the browser, and consumer tests |
| `components/FerroBoard` | The FerroBoard on-screen keyboard (Apache-2.0): its libraries, samples for the desktop, the browser, iOS and Android, and tests; try Text → FerroBoard in ControlCatalog |
| `src` | The crates of the framework, one directory per crate (`src/FerroUI.Base`, `src/FerroUI.Controls`, `src/Markup/...`, `src/Skia/...`, `src/Windows/...`, ...) |
| `native/FerroUI.Native` | The Objective-C++ library of the macOS platform |
| `external/XamlX` | The XAML compiler front end (`xamlx`) |
| `samples` | The sample applications: the ControlCatalog with its hosts for the desktop, the browser, iOS and Android, the WinUI gallery, the gallery of the WinUI theme with its comparison against WinUI 3, and the smaller samples |
| `tests` | Test crates: the XAML suites, the render tests, the leak tests, the benchmarks, the Windows integration tests and the comparison of the render backends |
| `docs` | The guides (declarative UI, themes, bindings, MVVM, size, performance); under `docs/porting` the design and verification documents of each platform and subsystem, and the tracking against the projects FerroUI grew from |
| `scripts` | Code generators, the status tooling, the release scripts and the build and run scripts of each platform |

## Documentation

Using the framework:

- [Declarative Rust UI](docs/declarative-ui.md): `ferroui-view`, its builders, `rsx!`, signals, components, hooks, the reconciler, XAML interoperation, tools and the phases of the work; [compared with React](docs/declarative-ui-react.md).
- [XAML design](docs/porting/xaml.md): the markup pipeline, the run-time loader and the compiler of markup to Rust.
- [x:Bind](docs/porting/x-bind.md): compiled `{x:Bind}`, one core for FerroUI XAML and WinUI XAML in the run-time loader and the Rust emitter, its lifecycle, hot reload and the migration from `{Binding}` and the former WinUI adapter.
- [Compiled XAML themes](docs/xaml-themes.md): how themes are compiled and trimmed, and the rules for writing or porting theme markup without reflection, extra size or start-up cost (compiled bindings, units, tables).
- [The C ABI](docs/c-abi.md): `ferroui-capi` and its generated header, the rules of handles, IDs, values, errors, threads and callbacks, and a hello world in C.
- [Using FerroUI from your language](docs/c-abi-languages.md): the fastest path for each kind of work, the FFI and the callbacks of each language, the signal table, and controls written in your language.
- [MVVM on FerroUI](docs/mvvm.md): ReactiveUI, DynamicData and System.Reactive on FerroUI, with the samples ReactiveDemo and ReactiveUIExample.
- [Developer tools](docs/porting/tracking/diagnostics/TRACKING.md): the developer tools attached with F12, member by member.
- [Binary size](docs/binary-size.md): what an executable is made of, the `dist` profile to ship with, and the settings that make it smaller.
- [Build performance](docs/build-performance.md): measured Cargo-compatible build options, compiler caching, browser work reuse, and reproducible CI comparisons.
- [Compiler cache (sccache)](docs/compiler-cache.md): installing and enabling sccache, cache location and size, what it caches, and its interplay with incremental compilation.
- Platforms: [Windows](docs/porting/win32-platform.md), [WinUI](docs/porting/winui.md), [Linux on X11](docs/porting/x11-platform.md) with [AT-SPI](docs/porting/atspi.md), [Wayland](docs/porting/wayland-platform.md), [Linux framebuffer](docs/porting/linux-framebuffer-platform.md), [OpenGL on macOS and iOS](docs/porting/apple-opengl.md), [iOS](docs/porting/ios-platform.md), [Android](docs/porting/android-platform.md), [browser](docs/porting/browser-platform.md) with its [render worker](docs/porting/browser-render-worker.md), [headless VNC](docs/porting/headless-vnc.md), [Vulkan](docs/porting/vulkan.md).
- Rendering: [render thread](docs/porting/render-thread.md), [Vello backend](docs/porting/vello-backend.md), [render tests](docs/porting/render-tests.md), [WPF-style 3D (Viewport3D and Media3D)](docs/porting/media3d.md).
- [Releasing](docs/release.md): the published crates, the version scheme and the release workflow; [changelog](CHANGELOG.md).

Design, state and compatibility:

- [Critical path](docs/porting/CRITICAL-PATH.md): the state of each subsystem and what is open.
- [Porting guide](docs/porting/PORTING-GUIDE.md): the class model, naming and mapping rules, and the conventions every ported file follows.
- [Text editor and TextMate port](docs/porting/editor-textmate.md): pinned upstreams, source and asset inventories, implementation contracts and remaining work; [EditorDemo](samples/EditorDemo) exercises the native controls and runtime XAML.
- [Tracking](docs/porting/TRACKING.md) and [what is left](docs/porting/REMAINING.md): generated per-file, per-type and per-member status.
- [Deviations](docs/porting/DEVIATIONS.md): every place where FerroUI differs from the projects it follows, and why.
- [Idiomatic Rust under the .NET-named API](docs/idiomatic-rust.md): the names that stay .NET-like, the std and chosen-crate types that replace the ports of `System.*` types, the deprecation policy for 0.5 and the inventory of the work (#423).
- [WinUI controls](docs/porting/winui-controls.md): the plan, inventory and rules of the native ports of WinUI 3 controls (icons, InfoBar, NumberBox, NavigationView and others), the WinUI-only templates, the symbol font and the two navigation models.
- [Windows Calculator framework gaps](docs/porting/winui-calculator-gaps.md): the inventory, design and plan of VisualStateManager with state triggers and storyboards, ListView and GridView, SwipeControl, Pivot and system high contrast, the framework features the Calculator port found missing.
- [LiveCharts2 port](docs/porting/livecharts2.md): the landing plan, the accounting of every upstream source, API member and test, and the [compiled sample](samples/LiveChartsDemo/README.md).
- [WinUI Charts port](docs/porting/winui-charts.md): the published-contract boundary, native implementation, complete source/test mapping, adaptations and [compiled sample](samples/ChartsDemo/README.md).

## Contributing

Please open an issue to discuss a change before sending a pull request. Contributions follow the conventions of the code base (the class model, naming and mapping rules of the [guide](docs/porting/PORTING-GUIDE.md)), come with tests, record a change of behaviour that the framework shares with a reference implementation in [DEVIATIONS.md](docs/porting/DEVIATIONS.md), and keep `cargo test --workspace` green. A large change can be sent as a [stack of pull requests](docs/stacked-pull-requests.md).

## Origins

FerroUI started as a port of the Avalonia UI framework to Rust, and its object model, styling, layout, input and composition architecture follow that design; the XAML compiler front end comes from XamlX. Applications, themes and markup written against that model carry over with their structure. Other parts are native ports of their own sources: the WinUI 3 controls, theme and composition API, Xaml.Behaviors, the TreeDataGrid, LiveCharts2, Rx.NET, DynamicData, ReactiveUI and Splat. The declarative Rust layer, compiled `{x:Bind}`, theme trimming, the Material 3 and macOS 26 themes, the portable media stack, 3D and the performance work are FerroUI's own.

What follows a source is tracked against it: the state per member in [docs/porting/TRACKING.md](docs/porting/TRACKING.md), the test suites per project in [docs/porting/TESTS.md](docs/porting/TESTS.md), what is not carried over in [docs/porting/REMAINING.md](docs/porting/REMAINING.md), and every difference in [docs/porting/DEVIATIONS.md](docs/porting/DEVIATIONS.md). Of the source projects in scope, every member has a counterpart or is waived with a reason (30354 present, 5856 waived, none missing), except 67 members, three types and one file that the idiomatic Rust cleanup (#423) renamed or made concrete and that the tracking data does not map yet.

## License

FerroUI is licensed under the [MIT License](LICENSE).

It is derived from other open source projects, and some files are carried under their original licenses. See [NOTICE.md](NOTICE.md) and the component-level notices it refers to for the full attributions and license texts.

Two published crates state another licence beside or instead of MIT: `ferroribbon` (MIT AND Apache-2.0) and `ferroui-themes-material` (MIT AND Apache-2.0 AND OFL-1.1, for the fonts and icons it embeds). The FerroBoard crates (`ferroboard-*`) are licensed under the [Apache License 2.0](components/FerroBoard/LICENSE), the licence of the keyboard they derive from, with its [NOTICE](components/FerroBoard/NOTICE).

### Experimental hot reload

The development reload engine and sample are described in
[Hot reload development engine](docs/development/hot-reload.md), including the
supported edits and release gates. Runtime XAML reload preserves supported live
components through transactional adapters. Explicit Rust functions can be patched
with the pinned Subsecond toolchain; the sample supervisor coordinates combined
updates and stateful restart.
