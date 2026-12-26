# NOTICE

FerroUI is a Rust port of the Avalonia UI framework. Its architecture, public API shape, algorithms and a large part of its behaviour are derived from the Avalonia sources, and some components contain directly imported upstream code. This file records the upstream projects and their licenses. Component-level notices with file mappings live next to the code they cover.

## Avalonia

- Project: <https://github.com/AvaloniaUI/Avalonia>
- License: MIT
- Used for: the whole framework design and implementation that the crates under `src/` port (base library, controls, markup, rendering and platform backends), the unit tests ported alongside them, and the native macOS backend imported under `native/FerroUI.Native/` (see `native/FerroUI.Native/NOTICE.md`). The assemblies of the `FerroUI.DotNet` packages contain files of its source compiled unchanged: those that `bindings/dotnet/links.props` lists.

```
The MIT License (MIT)

Copyright (c) AvaloniaUI OÜ
All Rights Reserved

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Avalonia itself incorporates code from other projects (for example WPF-derived layout and text code under the MIT license from the .NET Foundation, and Chromium-derived snippets in the native macOS backend); those notices are carried in the upstream `NOTICE.md` and, where the corresponding code is ported or imported here, in the component-level notices.

Files that `bindings/dotnet/links.props` lists come from these projects through Avalonia:

- Collections.Pooled, <https://github.com/jtmueller/Collections.Pooled>, License: MIT, Copyright (c) Joel Mueller, and Copyright (c) .NET Foundation and Contributors: the pooled collections of `Avalonia.Base`.
- The .NET runtime, WPF and the Reactive Extensions (see below for the first and the last), <https://github.com/dotnet/wpf>, License: MIT, Copyright (c) .NET Foundation and Contributors: `StringBuilderCache` and the observable operators of `Avalonia.Base`, `BorderGapMaskConverter` of `Avalonia.Controls`.
- Metsys.Bson, <https://github.com/elaberge/Metsys.Bson>, License: BSD 3-Clause: the messages of `Avalonia.Remote.Protocol`.

```
Copyright (c) 2010, Karl Seguin - http://www.openmymind.net/
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:
    * Redistributions of source code must retain the above copyright
      notice, this list of conditions and the following disclaimer.
    * Redistributions in binary form must reproduce the above copyright
      notice, this list of conditions and the following disclaimer in the
      documentation and/or other materials provided with the distribution.
    * Neither the name of the <organization> nor the
      names of its contributors may be used to endorse or promote products
      derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL <COPYRIGHT HOLDER> BE LIABLE FOR ANY
DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## AvaloniaEdit, AvalonEdit and TextMateSharp

- Projects: <https://github.com/AvaloniaUI/AvaloniaEdit>, <https://github.com/icsharpcode/AvalonEdit> and <https://github.com/danipen/TextMateSharp>.
- Licenses: MIT; the full upstream copyright notices and license texts are retained in `src/FerroUI.Edit.Core/NOTICE.md`, `src/FerroUI.Edit/NOTICE.md` and `src/FerroUI.TextMate/NOTICE.md`.
- Used for: the document and editor services, editor controls, XSHD definitions, TextMate grammar engine, language packages and themes. The source pins, exact mappings and asset hashes are recorded in `docs/porting/editor-textmate.md` and its linked inventories.
- Bundled language packages retain their individual license files. The browser Oniguruma scanner and reference fixtures retain their component notices, pinned versions and binary/source hashes under `src/FerroUI.TextMate/resources` and `src/FerroUI.TextMate/tests/oracle`.

## XamlX

- Project: <https://github.com/kekekeks/XamlX>
- License: MIT, Copyright (c) 2019 Nikita Tsukanov
- Used for: the XAML compiler front end ported under `external/XamlX/` (see `external/XamlX/NOTICE.md`).

## MicroCom

- Project: <https://github.com/kekekeks/MicroCom>
- License: MIT
- Used for: the design of the COM-style interop runtime and IDL code generator under `src/FerroUI.MicroCom/` and `src/tools/MicroCom.CodeGenerator/` (see the `NOTICE.md` files there).

## .NET runtime

- Project: <https://github.com/dotnet/runtime>
- License: MIT, Copyright (c) .NET Foundation and Contributors
- Used for: the masked text engine `src/FerroUI.Controls/utils/masked_text_provider.rs`, derived from `System.ComponentModel.MaskedTextProvider` (the class the upstream masked text box is built on); and `src/FerroUI.DependencyInjection` plus `tests/FerroUI.DependencyInjection.Tests`, derived from Microsoft.Extensions.DependencyInjection, its abstractions and specification tests at `v10.0.13` (`6aa72daa24f66c01c3d7b6a32519e9d21396deec`). See `src/FerroUI.DependencyInjection/NOTICE.md` and `docs/porting/dependency-injection.md`.

## microsoft-ui-xaml (WinUI 3)

- Project: <https://github.com/microsoft/microsoft-ui-xaml> (branch `winui3/main`, commit `7e4b0c2096be402f51cc8f7d203ebf67cff183d0`)
- License: MIT, Copyright (c) Microsoft Corporation
- Used for: the WinUI theme `src/FerroUI.Themes.WinUI`, whose resource and control theme documents are ported from the theme of WinUI 3 (`generic.xaml` and the theme resources of the controls library; see `src/FerroUI.Themes.WinUI/NOTICE.md`, which holds the license text, and `docs/porting/winui-theme.md`). Also for the Charts library `src/FerroUI.Controls.Charts`, whose conformance tests and the ChartsDemo scenarios are adapted from the public Charts tests and ChartApp samples at commit `9427b7216337ea3d7b19ac32d48c327286ee7138` (see `src/FerroUI.Controls.Charts/NOTICE.md` and `docs/porting/winui-charts.md`). Also for the inking crate `src/FerroUI.Controls.Inking`, ported from `controls/dev/InkCanvas` and `controls/dev/InkToolbar` at the same commit, with the WinUI styles of its toolbar (see `src/FerroUI.Controls.Inking/NOTICE.md` and `docs/porting/winui-inking.md`). Also for the ItemsRepeater crate `src/FerroUI.Controls.Repeater`, ported from `controls/dev/Repeater` at the same commit (see `src/FerroUI.Controls.Repeater/NOTICE.md` and `docs/porting/winui-repeater/README.md`). Also the materials and lights of WinUI in `src/FerroUI.Base` and `src/FerroUI.Controls` (`AcrylicBrush`, `XamlCompositionBrushBase`, `XamlLight`, the material policy and its noise texture `src/FerroUI.Base/media/assets/noise_asset_256x256_png.png`, the Reveal brushes and lights, and the system backdrops with their controllers), ported from `controls/dev/Materials` and the system backdrop sources of WinUI 3 (`docs/porting/winui-materials.md`). Also for the rich text of `src/FerroUI.Base` and `src/FerroUI.Controls` (RichTextBlock, RichEditBox, the document model, the text object model), ported from `dxaml/xcp/core/text`, `dxaml/xcp/core/native/text` and `dxaml/xcp/components/text` at the same commit (see `src/FerroUI.Base/NOTICE.md`, `src/FerroUI.Controls/NOTICE.md`, `src/FerroUI.Controls/documents/NOTICE.md` and `docs/porting/winui-rich-text.md`).

## Reactive Extensions for .NET (Rx.NET)

- Project: <https://github.com/dotnet/reactive> (`Rx.NET/Source`, commit `89e05b8`)
- License: MIT, Copyright (c) .NET Foundation and Contributors
- Used for: `src/FerroUI.Reactive` (a port of System.Reactive), `src/FerroUI.Reactive.Testing` (a port of Microsoft.Reactive.Testing) and their unit tests in `tests/FerroUI.Reactive.Tests`, ported from `Tests.System.Reactive` (`docs/porting/reactive.md`).

## Splat

- Project: <https://github.com/reactiveui/splat> (commit `39466de`)
- License: MIT, Copyright (c) ReactiveUI 2018 - 2025
- Used for: the optional `src/FerroUI.DependencyInjection/splat.rs` adapter from Splat.Microsoft.Extensions.DependencyInjection (same commit), and `src/FerroUI.Splat` (a port of Splat.Core, Splat.Logging, Splat.Builder, and the mode detection and feature usage tracking of Splat) and its unit tests in `tests/FerroUI.Splat.Tests`, ported from Splat.Tests, Splat.Logging.Tests and Splat.Builder.Tests (`docs/porting/reactive.md`).

## DynamicData

- Project: <https://github.com/reactivemarbles/DynamicData> (`src`, commit `65016e5`)
- License: MIT, Copyright (c) Roland Pheasant 2011-2022
- Used for: `src/FerroUI.DynamicData` (a port of DynamicData) and its unit tests in `tests/FerroUI.DynamicData.Tests`, ported from `DynamicData.Tests` (`docs/porting/reactive.md`).

## ReactiveUI

- Project: <https://github.com/reactiveui/ReactiveUI> (`src/ReactiveUI.Core`, `src/ReactiveUI.Shared`, `src/Shared`, `src/ReactiveUI.Testing`, `src/ReactiveUI.Testing.Reactive`, commit `721f544`)
- License: MIT, Copyright (c) .NET Foundation and Contributors
- Used for: `src/FerroUI.ReactiveUI` (a port of ReactiveUI in its System.Reactive flavour), `src/FerroUI.ReactiveUI.Testing` (a port of ReactiveUI.Testing) and their unit tests in `tests/FerroUI.ReactiveUI.Tests` and `tests/FerroUI.ReactiveUI.Testing.Tests`, ported from ReactiveUI.Tests, ReactiveUI.Builder.Tests, ReactiveUI.Splat.Tests and ReactiveUI.Testing.Tests (`docs/porting/reactive.md`).

## ReactiveUI.Binding

- Project: <https://github.com/reactiveui/ReactiveUI.Binding.SourceGenerators> (`src/ReactiveUI.Binding.Shared`, commit `d1e1b65`)
- License: MIT, Copyright (c) ReactiveUI Association Incorporated 2019 - 2026
- Used for: the run time of the property observation, output properties, bindings, converters, interactions and view location in `src/FerroUI.ReactiveUI/binding`, and their unit tests in `tests/FerroUI.ReactiveUI.Tests/tests/binding`, ported from ReactiveUI.Binding.Tests and ReactiveUI.Binding.GeneratedCode.Tests (`docs/porting/reactive.md`).

## ReactiveUI.Primitives

- Project: <https://github.com/reactiveui/Primitives> (`src/ReactiveUI.Primitives.Reactive`, `src/Primitives.Platform.Reactive.Shared`, `src/Primitives.Core`, commit `18e8a85`)
- License: MIT, Copyright (c) 2019-2026 ReactiveUI Association Incorporated
- Used for: the System.Reactive extras that ReactiveUI calls, in `src/FerroUI.ReactiveUI/primitives` and in the delayed notifications of `src/FerroUI.ReactiveUI/reactive_object`.

## ReactiveUI.Avalonia

- Project: <https://github.com/reactiveui/ReactiveUI.Avalonia> (`src/ReactiveUI.Avalonia`, `src/Shared`, commit `26f23b5`), with `ReactiveUI.Binding.Avalonia.Shared` of ReactiveUI.Binding (commit `d1e1b65`) and the scheduler of `ReactiveUI.Primitives.Avalonia.Reactive` (commit `18e8a85`)
- License: MIT, Copyright (c) 2019-2026 ReactiveUI and Avalonia Teams, and Contributors
- Used for: `src/FerroUI.ReactiveUI.Controls` (the integration of ReactiveUI with FerroUI) and its unit tests, ported from ReactiveUI.Avalonia.Tests and ReactiveUI.Binding.Avalonia.Tests (`docs/porting/reactive.md`); and `samples/ReactiveUIExample` (the port of its example application, `src/examples`, and its tests).

## ReactiveUI.Samples

- Project: <https://github.com/reactiveui/ReactiveUI.Samples> (`wpf/getting-started/ReactiveDemo`, commit `8e7ca27`)
- License: MIT, Copyright (c) .NET Foundation and Contributors
- Used for: `samples/ReactiveDemo` (the port of `ReactiveDemo`, the getting-started sample of the ReactiveUI documentation; see `samples/ReactiveDemo/NOTICE.md`).

## RemoteViewing

- Project: <https://github.com/quamotion/remoteviewing> (package `Quamotion.RemoteViewing` 1.1.211)
- License: BSD-2-Clause, Copyright (c) 2013 James F. Bellinger
- Used for: the RFB (VNC) server of the VNC server of the headless platform, ported under `src/Headless/FerroUI.Headless.Vnc/remote_viewing/`: the parts of the library the upstream project uses (see `src/Headless/FerroUI.Headless.Vnc/NOTICE.md`, which holds the license text).

## Code under other licenses

Some ported files derive from sources that the upstream project took from third parties under licenses other than MIT. They keep their original header lines, and the component-level notice lists them with the full license text:

- Silverlight Toolkit, Microsoft Public License (Ms-PL): the `AutoCompleteBox` sources and the selection adapters under `src/FerroUI.Controls/` (see `src/FerroUI.Controls/NOTICE.md`). Ms-PL requires that source distributions of those portions stay under Ms-PL.
- WPF and WinUI (MIT, .NET Foundation / Microsoft Corporation): see `src/FerroUI.Controls/NOTICE.md`, `src/FerroUI.Controls.ColorPicker/NOTICE.md` and the file headers in `src/FerroUI.Base/media/`.
- Inter typeface (SIL Open Font License 1.1): the font files embedded by `src/FerroUI.Fonts.Inter` (see `src/FerroUI.Fonts.Inter/NOTICE.md`).
- Roboto typeface (Apache License 2.0, Copyright 2011 Google Inc.): the font file of the about dialog embedded by `src/FerroUI.Dialogs` (see `src/FerroUI.Dialogs/NOTICE.md`).
- Test fonts of `ferroui-base` (SIL Open Font License 1.1: Inter, Adobe Blank 2; Apache License 2.0: two files derived from WenQuanYi Micro Hei): used by its tests only (see `src/FerroUI.Base/NOTICE.md`).
- wayland-protocols (MIT-style): popup positioner documentation and flag names, see `src/FerroUI.Controls/NOTICE.md`.

## Third-party crates

Rust dependencies are used under their own licenses as declared in their crate metadata; they are not vendored in this repository. Direct dependencies: `skia-safe` (MIT), `harfbuzz-sys` (MIT), `bitflags`, `cc`, `roxmltree`, `time` (MIT OR Apache-2.0), `rust_decimal` (MIT) and `sysinfo` (MIT); for the VNC server of the headless platform `flate2`, `jpeg-encoder`, `des` and `getrandom` (MIT OR Apache-2.0). With the feature `rtf-codepages` of `ferroui-controls`, `encoding_rs` 0.8.42 (`(Apache-2.0 OR MIT) AND BSD-3-Clause`) decodes the legacy code pages of RTF. `ferroui-ident-macros` is written for this project; its bracket syntax and token rules follow those of the `paste` crate by David Tolnay (MIT OR Apache-2.0), which it replaces, and it contains none of its code.

The Vello render backend (`src/Vello/FerroUI.Vello`) links crates of the Vello project and their companions: `kurbo`, `peniko`, `vello_cpu` (with `vello_common`), `linesweeper` and `png`, each under the Apache License 2.0 or the MIT license at the choice of the user. The versions, what each is used for and the copyright lines are in `src/Vello/FerroUI.Vello/NOTICE.md`.

The Vulkan platform contracts (`src/FerroUI.Vulkan`) use `ash` 0.38.0 (MIT OR Apache-2.0, Copyright (c) 2016 ASH contributors) for the types, constants and function tables of Vulkan, with `libloading` (ISC) to open the Vulkan loader of the system at run time.

## LiveCharts2

- Project: <https://github.com/Live-Charts/LiveCharts2> (commit `8537b90ffb100a947cd0b1f6be49f896ae6050eb`)
- License: MIT, Copyright (c) 2021 Alberto Rodriguez Orozco.
- Used for: the chart calculation, geometry, motion and paints of `src/FerroUI.LiveCharts` (`ferroui-livecharts`), ported from LiveCharts2's `LiveChartsCore`, and the chart controls of `src/FerroUI.Controls.LiveCharts` (`ferroui-controls-livecharts`), the native counterpart of its UI packages; each crate's `NOTICE.md` holds the licence text, and `docs/porting/livecharts2.md` records the port.

## ProTranslate

- Project: <https://github.com/wieslawsoltes/ProTranslate> (commit `b088669a22c8979d54dd81098991f8d16f880156`)
- License: MIT, Copyright (c) 2026 Wiesław Šoltés.
- Used for: the translation/globalization services, catalog formats, build-time generation, native UI integration and portable Translation Studio authoring engine under `src/ProTranslate/`, with the corresponding source license in each package's `NOTICE.md`.

## Pretext text preparation and layout

The crates under `src/Pretext/` derive from
[PretextSharp](https://github.com/wieslawsoltes/PretextSharp), commit
`e70a544e43f7ecffee76d2d22a0224213d7fbba3`, copyright (c) 2026 Wiesław Šoltés,
licensed under MIT. The source project credits Cheng Lou's original
[pretext](https://github.com/chenglou/pretext). Each Pretext crate includes the
full source MIT notice in its own `NOTICE.md`. Source mappings, native service
adaptations and validation are documented in `docs/porting/pretext.md`.

## FerroBoard on-screen keyboard

`components/FerroBoard` derives from Wieslaw Soltes's ScreenKeyboardControl at
`3694995fabbebc45a801a455880e3d31888367f1`, under Apache-2.0. The component retains
its own LICENSE, NOTICE, THIRD-PARTY-NOTICES.md, FlorisBoard/Unicode attribution
and resource licenses; the framework's MIT license does not replace them.

## Osprey Native

- Project: <https://github.com/Nimblesite/osprey> (release v0.29.0, commit `19ab5d4f231fcd20b016704606d9527645aa288f`)
- License: MIT, Copyright (c) 2025-2026 NIMBLESITE PTY LTD, Australia.
- Used for: the protocol of Osprey Native applications (envelope, node kinds, scene primitives, events, capabilities) and the design of its GPUI host, which `src/FerroUI.OspreyNative` (`ferroui-osprey-native`) implements from their specifications and sources; no Osprey source is copied. The crate's `NOTICE.md` holds the licence text, and `docs/osprey-native-host.md` records the host.

## Lean 4 Formal Verification (`formal/`)

- Project: [Lean 4](https://github.com/leanprover/lean4) (toolchain pinned in `formal/lean-toolchain` to `leanprover/lean4:v4.36.0`), verified in CI with [lean-action](https://github.com/leanprover/lean-action), the bundled `leanchecker` kernel verifier, and [axiom-audit](https://github.com/leanprover-community/axiom-audit).
- License: Apache-2.0, Copyright (c) Lean FRO, LLC and contributors.
- Used for: the `formal/` machine-checked formal verification suite (`FerroLean`), built solely on the Lean 4 core and standard library with zero external Lake packages (`"packages": []` in `formal/lake-manifest.json`). No Lean 4 runtime code is linked into shipped Rust crates or binaries.

## Google Dawn (WebGPU)

- Project: [Dawn](https://dawn.googlesource.com/dawn) (commit `f91da75afe31d4d6f47a6da307e1fbabd1b1691a`), including its Tint WGSL shader compiler and `emdawnwebgpu` Emscripten WebGPU port.
- License: BSD-3-Clause, Copyright The Dawn & Tint Authors.
- Used for: optional Skia Graphite Dawn / WebGPU backend builds (`external/rust-skia-bindings` `dawn` feature, synced via `scripts/release/sync_dawn_deps.py`, with symbol-isolation patches under `external/rust-skia-bindings/patches/`). Native Dawn source builds also compile Google Abseil (Apache-2.0) and Khronos SPIRV-Headers / SPIRV-Tools / Vulkan-Headers / Vulkan-Utility-Libraries / EGL-Registry / OpenGL-Registry (Apache-2.0 / MIT). Dawn sources are not vendored in this repository.

## Google VROOOM (Optional CI / Test-Environment Software Vulkan 1.4 ICD)

- Project: [Google VROOOM](https://github.com/google/vrooom) (pinned commit `cf2c4ab843e73f35e0e6b9fbb77a34255262ed87` in `scripts/ci/vrooom-linux.version.json`).
- License: Apache-2.0, Copyright Google LLC.
- Used for: optional 64-bit Linux CI and AOSP/Cuttlefish Android 18 SP-HAL software Vulkan 1.4.369 verification alongside Mesa Lavapipe as a dual-oracle testbed (`scripts/ci/build-vrooom-linux.sh`). Consumed strictly across the external Khronos Vulkan Loader ICD v7 (`libvulkan_vrooom.so` via `VK_DRIVER_FILES` / `VK_ADD_DRIVER_FILES`) and Android SP-HAL (`vulkan.vrooom.so` via `ro.hardware.vulkan=vrooom`) ABI boundaries. No `vrooom-*` Cargo crates are linked into workspace crates or shipped binaries, and VROOOM sources are not vendored in this repository.
