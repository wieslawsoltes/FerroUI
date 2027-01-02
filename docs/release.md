# Releasing FerroUI

How the crates of the workspace are published to crates.io: which crates, in which order, at which version, what each package holds, how the release workflow runs and what has to be true before it is run. Four previews (`0.1.0-preview.1` to `0.1.0-preview.4`), the first release that is not a preview, `0.1.0` (tag `v0.1.0`, 38 crates), `0.2.0` (tag `v0.2.0`, 40 crates: the two crates of the TreeDataGrid joined), the preview `0.3.0-preview.1` (tag `v0.3.0-preview.1`, 48 crates: the eight crates of the reactive foundation joined) `0.3.0` (tag `v0.3.0`, the same 48 crates) the preview `0.4.0-preview.1` (tag `v0.4.0-preview.1`, 50 crates: the two crates of the declarative API joined), `0.4.0` (tag `v0.4.0`, 87 crates) and `0.5.0` (tag `v0.5.0`, 125 crates: the Designer Studio crates, the portable media crates, the 3D crates and the two native renderers joined) and `0.6.0` (tag `v0.6.0`, 138 crates: the crates of the WinUI controls `FlipView`, `ItemsView`, `PasswordBox`, `SplitMenuFlyoutItem` and `TeachingTip` and of the icons, the two web font crates, `ferroui-ident-macros` and the four crates of the code editor joined) are published; the workspace carries the next version. Section 12 records the decisions the owner made before the first release.

Publishing cannot be taken back. A version of a crate can be yanked (Cargo then no longer selects it for new builds) but never removed or replaced, and the name of a crate belongs to the account that published it first. Everything below is arranged so that a release is rehearsed completely before anything is uploaded.

## 1. What is published

**The rule.** A member of the workspace is published unless its manifest says `publish = false`. No list of crates is kept anywhere: the scripts, the release workflow, the check of the continuous integration and the crate table of the README derive the set and its order from `cargo metadata` (`scripts/release/crates.py`).

```sh
scripts/release/crates.py order         # the published crates, in the order they are published
scripts/release/crates.py unpublished   # the crates that are never published
scripts/release/crates.py check         # what a published crate has to state
```

### 1.1 The published crates

**Now (2026-10-16): 38 crates**, every one with code; `scripts/release/crates.py order` prints them in the order of publication, and the crate table of the README lists them by group. The table below is the state on 2026-10-10, the first 26; the paragraphs after it say how the others joined.

The state on 2026-10-10, in the order of publication. The size is the size of the package (`.crate`, compressed); crates.io accepts 10 MiB. The dry run prints the current table.

| # | Crate | Directory | Group | Package |
|---|---|---|---|---|
| 1 | `ferroui-build-scan` | `src/FerroUI.Build.Scan` | Markup and build | 138 KiB |
| 2 | `ferroui-base` | `src/FerroUI.Base` | Core | 2389 KiB |
| 3 | `ferroui-metal` | `src/FerroUI.Metal` | Render backends and text | 12 KiB |
| 4 | `ferroui-microcom` | `src/FerroUI.MicroCom` | Platforms | 15 KiB |
| 5 | `ferroui-remote-protocol` | `src/FerroUI.Remote.Protocol` | Tools and designer support | 77 KiB |
| 6 | `ferroui-controls` | `src/FerroUI.Controls` | Controls and themes | 1611 KiB |
| 7 | `ferroui-fonts-inter` | `src/FerroUI.Fonts.Inter` | Controls and themes | 932 KiB |
| 8 | `ferroui-harfbuzz` | `src/HarfBuzz/FerroUI.HarfBuzz` | Render backends and text | 17 KiB |
| 9 | `ferroui-markup` | `src/Markup/FerroUI.Markup` | Markup and build | 56 KiB |
| 10 | `ferroui-markup-xaml` | `src/Markup/FerroUI.Markup.Xaml` | Markup and build | 133 KiB |
| 11 | `ferroui-opengl` | `src/FerroUI.OpenGL` | Render backends and text | 78 KiB |
| 12 | `ferroui-skia` | `src/Skia/FerroUI.Skia` | Render backends and text | 234 KiB |
| 13 | `microcom-codegen` | `src/tools/MicroCom.CodeGenerator` | Tools and designer support | 42 KiB |
| 14 | `xamlx` | `external/XamlX/src/XamlX` | Markup and build | 127 KiB |
| 15 | `ferroui-markup-xaml-loader` | `src/Markup/FerroUI.Markup.Xaml.Loader` | Markup and build | 465 KiB |
| 16 | `ferroui-build` | `src/FerroUI.Build.Tasks` | Markup and build | 81 KiB |
| 17 | `ferroui-designer-support` | `src/FerroUI.DesignerSupport` | Tools and designer support | 74 KiB |
| 18 | `ferroui-dialogs` | `src/FerroUI.Dialogs` | Controls and themes | 136 KiB |
| 19 | `ferroui-native` | `src/FerroUI.Native` | Platforms | 207 KiB |
| 20 | `ferroui-desktop` | `src/FerroUI.Desktop` | Platforms | 20 KiB |
| 21 | `ferroui-themes-fluent` | `src/FerroUI.Themes.Fluent` | Controls and themes | 550 KiB |
| 22 | `ferroui-browser` | `src/Browser/FerroUI.Browser` | Platforms | 231 KiB |
| 23 | `ferroui-themes-simple` | `src/FerroUI.Themes.Simple` | Controls and themes | 349 KiB |
| 24 | `ferroui-controls-color-picker` | `src/FerroUI.Controls.ColorPicker` | Controls and themes | 114 KiB |
| 25 | `ferroui-headless` | `src/Headless/FerroUI.Headless` | Platforms | 66 KiB |
| 26 | `ferroui-ios` | `[package.metadata.docs.rs]` sets the iOS targets (the crate is empty elsewhere). The first preview failed there: the build script of `harfbuzz-sys` (through `ferroui-harfbuzz`) compiles HarfBuzz with `cc`, which for an Apple target asks `xcrun` for the iOS SDK, and the Linux host has neither; `harfbuzz-sys` has no `DOCS_RS` handling, and Skia's documentation bindings (which `skia-bindings` uses when `DOCS_RS` is set) have neither Graphite nor Metal, which `ferroui-skia` builds with on Apple targets. The crate needs neither for its documentation, so since 0.1.0-preview.2 the metadata sets the configuration `ferroui_docsrs` (`rustc-args` for Cargo and the compiler, `rustdoc-args` for the sources): the manifest declares `ferroui-harfbuzz` and `ferroui-skia` under `cfg(not(ferroui_docsrs))`, and `use_ios` selects them under the same configuration. Every other build is unchanged. Verified on Linux (Ubuntu 24.04 ARM64, `DOCS_RS=1`, the configuration `docsrs` for rustdoc): `cargo doc -p ferroui-ios --target aarch64-apple-ios` fails before the change with the error of docs.rs (stable and nightly, with and without the dependencies documented) and builds after it with the arguments of the metadata (stable and nightly, with and without the dependencies documented, and for `aarch64-apple-ios-sim`): 289 pages, the platform and `use_ios` among them. |
| `ferroui-vello` | `src/Vello/FerroUI.Vello` | Render backends and text | 319 KiB |

The build-time crates are part of the set because published crates name them: `ferroui-build-scan` is a build dependency of the base library, the controls, the XAML run-time library and the OpenGL contracts (it exports the type model of a crate); `ferroui-build` is a build dependency of every crate with compiled markup (the dialogs, the themes, the colour picker) and of an application that compiles its markup; `microcom-codegen` is a build dependency of the macOS platform. `xamlx`, the port of an external library under `external/XamlX`, is a dependency of the loader, the build crate and the designer support. The workspace has no procedural macro crate.

Joined since the table was made (2026-10-10): `ferroui-win32` (`src/Windows/FerroUI.Win32`, Platforms, 155 KiB), packaged by the dry run with the others; with `ferroui-x11` (`src/FerroUI.X11`, Platforms), which joined the same day, the dry run packages 28, and with `ferroui-freedesktop` (`src/FerroUI.FreeDesktop`, Platforms; the FreeDesktop services the Linux platforms share, a dependency of `ferroui-x11`) 29. Its default feature `angle` brings a dependency of Windows targets only (the crate `mozangle`), so the package builds on the hosts of the release like the rest. `ferroui-android` (`src/Android/FerroUI.Android`, Platforms) joined the same day (the dry run packages 31 with it, `ferroui-ios` and `ferroui-freedesktop`). Its dependencies on the renderer, the text shaper, `jni-sys` and `libc` are dependencies of Android targets only, and its package carries the Java sources of the backend (`java/`), which an application compiles with the SDK (`scripts/android/apk.sh`).

`ferroui-wayland` (`src/FerroUI.Wayland`, Platforms; the Wayland platform backend, 135 KiB) joined on 2026-10-10 as well: the dry run packages 32 with it.

The first preview added the five other names of section 2.2 as placeholders (37 packages). Each of the six placeholders is a real crate since 2026-10-15, at the same path and name: `ferroui` (the facade, section 2.1), `ferroui-wayland`, `ferroui-vulkan`, `ferroui-linuxframebuffer`, `ferroui-winui` and `ferroui-headless-vnc`. The set is still 37 crates. Its dependencies on the Wayland crates, `xkbcommon-dl` and `libc` are dependencies of Linux targets only, and none of them links a system library (they are opened at run time), so the package builds on the hosts of the release like the rest.

`ferroui-themes-winui` (`src/FerroUI.Themes.WinUI`, Controls and themes; the WinUI 3 theme, docs/porting/winui-theme.md) joined on 2026-10-16: 38 crates. It is an optional theme of the facade (`winui-theme`).

`ferroui-system` (`src/FerroUI.System`, Core; the parts of the .NET base class library that FerroUI and its reusable libraries share, docs/porting/reactive.md) joined on 2026-10-18 for `0.3.0-preview.1`: it has no dependency on the framework, `ferroui-base` depends on it and re-exports its items at the paths they had in the base library. It holds `ferro_thread_local!`, so it is published before every crate that declares thread-local variables. `ferroui-reactive` (`src/FerroUI.Reactive`, Core; the port of System.Reactive) and `ferroui-reactive-testing` (`src/FerroUI.Reactive.Testing`, Core; the port of Microsoft.Reactive.Testing) joined the same day; the unit tests of the port are the unpublished crate `ferroui-reactive-tests`.

`ferroui-splat` (`src/FerroUI.Splat`, Core; the port of Splat) and `ferroui-dynamic-data` (`src/FerroUI.DynamicData`, Core; the port of DynamicData) joined on 2026-10-19, and so did `ferroui-reactiveui` (`src/FerroUI.ReactiveUI`, Core; the port of ReactiveUI with the run time of ReactiveUI.Binding) and `ferroui-reactiveui-testing` (`src/FerroUI.ReactiveUI.Testing`, Core; the port of ReactiveUI.Testing). None of them depends on the framework. `ferroui-reactiveui-controls` (`src/FerroUI.ReactiveUI.Controls`, Controls; the integration of ReactiveUI with FerroUI) joined the same day; its unit tests are in the crate. Their unit tests are the unpublished crates `ferroui-splat-tests`, `ferroui-dynamic-data-tests`, `ferroui-reactiveui-tests` and `ferroui-reactiveui-testing-tests`.

`ferroui-view` (`src/FerroUI.View`, Controls and themes; the declarative API, docs/declarative-ui.md) and `ferroui-view-macros` (`src/FerroUI.View.Macros`, Controls and themes; its procedural macros `rsx!` and `#[component]`) joined on 2026-10-20 for `0.4.0-preview.1`; their tests are in `ferroui-view`, and the 7GUIs samples that use them are not published.

`ferroui-diagnostics` (`src/FerroUI.Diagnostics`, Controls and themes; the developer tools) joined on 2026-10-22. It compiles its markup in its build script (`links = "ferroui_diagnostics_xaml"`) and depends on the simple theme, the colour picker and the TreeDataGrid, so it is published after them; it is an optional part of the facade (`diagnostics`).

`ferroui-dependency-injection` (`src/FerroUI.DependencyInjection`, Core; the port of Microsoft.Extensions.DependencyInjection, docs/porting/dependency-injection.md) joined on 2026-10-22. It does not depend on the framework; its optional feature `splat` adds the adapter to Splat's resolver. Its unit tests are the unpublished crate `ferroui-dependency-injection-tests`.

`ferroui-inspect` (`src/FerroUI.Inspect`, Tools; the inspection core, docs/mcp.md) and `ferroui-mcp` (`src/FerroUI.Mcp`, Tools; the opt-in MCP server over it) joined on 2026-10-22. They are not part of the facade; an application depends on `ferroui-mcp` directly, as the ControlCatalog's `mcp` feature does. Their unit tests are in the crates.

`ferroui-automation` (`src/FerroUI.Automation`, Tools; the opt-in cross-platform UI automation, 100% W3C WebDriver 1/2 & Appium 2/3 server/client, 6-platform native OS drivers, Golden visual regression testing & 4-mode Review Workbench, multi-modal input simulation, visual annotation, lossless APNG video recording, and scriptable integration testing crate with its `ferroui-auto` CLI, docs/automation.md) joined for `0.7.0`. It builds on `ferroui-inspect`, has modular feature-gated `protocol`, `golden`, `host`, `server`, `browser-bridge`, `client`, `headless`, `os`, `appium`, `cli`, and `full` targets so production applications pay zero cost unless they opt into its features, carries 100%-coverage Lean 4 formal verification (`FerroLean.Src.FerroUIAutomation`), and its ControlCatalog integration suite is the unpublished crate `ferroui-integration-tests-control-catalog`.

`ferroui-devtools` (`src/FerroUI.DevTools`, Controls and themes; the opt-in Chrome DevTools Protocol endpoint, docs/devtools-cdp.md) joined the same day. It is built on the `target` module of `ferroui-inspect`, so the core is published before it and it before the facade, where it is the optional feature `devtools`. The native endpoint is its default feature `server`; the browser bridge is the feature `browser`, with the default features off. Its unit tests are in the crate.

`ferroui-controls-charts` (`src/FerroUI.Controls.Charts`, Controls and themes; the port of the public contract of WinUI Charts, docs/porting/winui-charts.md) joined with #282. It is an optional part of the facade (`charts`), and its sample `samples/ChartsDemo` is not published.
`ferroui-controls-flip-view` (`src/FerroUI.Controls.FlipView`, Controls and themes; the port of WinUI's `FlipView` on `Carousel` with its WinUI control theme) joined with #418. It compiles its theme document in its build script (`links = "ferroui_controls_flip_view_xaml"`) and is not part of the facade.
`ferroui-controls-icons` (`src/FerroUI.Controls.Icons`, Controls and themes; `BitmapIcon` and `ImageIcon` of WinUI) joined with #418. It exports its type model in its build script (`links = "ferroui_controls_icons_xaml"`), has no theme documents and is not part of the facade.
`ferroui-controls-inking` (`src/FerroUI.Controls.Inking`, Controls and themes; the port of the inking controls of WinUI with the WinUI styles of the toolbar, docs/porting/winui-inking.md) joined with #283. It compiles its theme documents in its build script (`links = "ferroui_controls_inking_xaml"`) and depends on the WinUI theme, so it is published after it; it is an optional part of the facade (`inking`).
`ferroui-controls-items-view` (`src/FerroUI.Controls.ItemsView`, Controls and themes; the port of `ItemsView` and `ItemContainer` of WinUI with their control themes) joined with #418 for `0.6.0`. It is an optional part of the framework: an application that does not depend on it links none of it.
`ferroui-controls-markdown` (`src/FerroUI.Controls.Markdown`, Controls and themes; `MarkdownTextBlock`, Markdown on the rich text elements, with pulldown-cmark, docs/markdown.md) joined with #284. It compiles its theme documents in its build script (`links = "ferroui_controls_markdown_xaml"`), one for each theme of FerroUI, and is not part of the facade; `ferroui-view` has its builders behind the feature `markdown`.
`ferroui-controls-pdf` (`src/FerroUI.Controls.Pdf`, Controls and themes; `PdfView` and the conversion of PDF page objects to drawing commands, docs/pdf.md) joined with #285. It compiles its theme documents in its build script (`links = "ferroui_controls_pdf_xaml"`), one for each theme of FerroUI, depends on `ferroui-pdfium-sys` and is not part of the facade.
`ferroui-pdfium-sys` (`src/FerroUI.Pdfium.Sys`, Controls and themes; hand-written declarations of the C API of PDFium and of FerroUI's read-only PDFium patch, external/pdfium/README.md) joined with #285. Its build script links a static PDFium built by `.github/workflows/pdfium.yml`, found through `FERROUI_PDFIUM_DIR`, `FERROUI_PDFIUM_ARCHIVE` or, by default in an online build, a download of the archive of its target from the GitHub release in `pdfium-archives.txt`, checked against its SHA-256 (`FERROUI_PDFIUM_DOWNLOAD=0` turns the download off, `=1` requires it); without one its functions are stubs. Nothing in the facade depends on it.
`ferroui-controls-repeater` (`src/FerroUI.Controls.Repeater`, Controls and themes; the port of the Repeater of WinUI, docs/porting/winui-repeater/README.md) joined with #269. It is an optional part of the facade (`repeater`).
`ferroui-controls-password-box` (`src/FerroUI.Controls.PasswordBox`, Controls and themes; WinUI's `PasswordBox` on `TextBox`) joined with #418. It exports its type model in its build script (`links = "ferroui_controls_password_box_xaml"`), has no theme documents and is not part of the facade.
`ferroui-controls-split-menu` (`src/FerroUI.Controls.SplitMenu`, Controls and themes; WinUI's `SplitMenuFlyoutItem` on `MenuItem`) joined with #418. It exports its type model in its build script (`links = "ferroui_controls_split_menu_xaml"`), has no theme documents and is not part of the facade.
`ferroui-controls-teaching-tip` (`src/FerroUI.Controls.TeachingTip`, Controls and themes; the port of WinUI's `TeachingTip` with its WinUI control theme) joined with #418. It compiles its theme documents in its build script (`links = "ferroui_controls_teaching_tip_xaml"`) and is not part of the facade.
`ferroui-controls-map` (`src/FerroUI.Controls.Map`, Controls and themes; WinUI's `MapControl` on raster tiles of a source the application configures, #556) joins for `0.7.0`. It exports its type model in its build script (`links = "ferroui_controls_map_xaml"`), has no theme documents and is not part of the facade.
`ferroui-openxml` (`src/OpenXml/FerroUI.OpenXml`, Office documents, a new group; packages, XML, schema tables and properties of Office Open XML for the Word, Excel and PowerPoint formats, #2626) joins for `0.7.0`. It has no dependency on the framework.
`ferroui-drawingml` (`src/OpenXml/FerroUI.DrawingML`, Office documents; themes, colors, fills, lines, effects, pictures and the preset and custom geometry of DrawingML, read, written and drawn through the rendering contracts, #2627) joins for `0.7.0`. It depends on `ferroui-openxml` and the rendering contracts, and not on a backend or on the controls.
`ferroui-metafile` (`src/OpenXml/FerroUI.Metafile`, Office documents; a reader of Windows metafiles, WMF, EMF and EMF+, for the pictures of Office files, drawn through the rendering contracts, #2627) joins for `0.7.0`. It depends on `ferroui-drawingml`, `ferroui-document-text` and the contract crates, and not on a backend or on the controls.
`ferroui-document-text` (`src/Documents/FerroUI.Documents.Text`, Office documents; the layout of one paragraph on the rendering contracts, shared by the Word, Excel and PowerPoint engines, #2635) joins for `0.7.0`. It depends on the contract crates only.
`ferroui-word-model` (`src/Word/FerroUI.Word.Model`, Office documents; the document model of the word processor with reading and writing of `.docx`, #2633) joins for `0.7.0`. It depends on `ferroui-openxml` only.
`ferroui-word-layout` (`src/Word/FerroUI.Word.Layout`, Office documents; the page layout and the drawing of the documents of `ferroui-word-model`, #2635) joins for `0.7.0`. It depends on `ferroui-word-model`, `ferroui-document-text`, `ferroui-drawingml` and the contract crates.
`ferroui-presentation` (`src/OpenXml/FerroUI.Presentation`, Office documents; the model of PowerPoint presentations, their drawing, transitions, animations and slide shows, #2632) joins for `0.7.0`. It depends on `ferroui-openxml`, `ferroui-drawingml`, `ferroui-document-text` and the rendering contracts, and not on a backend or on the controls.
`ferroui-controls-office` (`src/FerroUI.Controls.Office`, Controls and themes; the color palette, font boxes, tile gallery, shape gallery and table size picker that the editors of Office documents share, and what they let choose for equations and charts, #2625) joins for `0.7.0`. It has no themes of its own, depends on `ferroui-controls`, `ferroui-controls-color-picker`, `ferroui-openxml`, `ferroui-drawingml`, `ferroui-openxml-math`, `ferroui-openxml-charts` and, for the data of sample charts, `ferroui-spreadsheet-core`, and is not part of the facade.
`ferroui-controls-presentation` (`src/FerroUI.Controls.Presentation`, Controls and themes; the editor of PowerPoint presentations with its slide list, slide sorter and panes, and the slide show, with their Fluent, Simple, WinUI, macOS and Material control themes, docs/presentation.md, #2632) joins for `0.7.0`. It compiles its theme documents in its build script (`links = "ferroui_controls_presentation_xaml"`) and is not part of the facade.
`ferroui-spreadsheet-core` (`src/Spreadsheet/FerroUI.Spreadsheet.Core`, Office documents; the model of a workbook, its styles and number formats, the formula language and the calculation, #2631) joins for `0.7.0`. It has no dependency on the framework.
`ferroui-openxml-charts` (`src/OpenXml/FerroUI.OpenXml.Charts`, Office documents; reads the charts of Word, Excel and PowerPoint files and draws every kind of them through the rendering contracts, #2631) joins for `0.7.0`. It depends on `ferroui-openxml`, `ferroui-drawingml`, `ferroui-document-text` and, for number formats, `ferroui-spreadsheet-core`, and not on a backend or on the controls.
`ferroui-openxml-math` (`src/OpenXml/FerroUI.OpenXml.Math`, Office documents; the equations of Word and PowerPoint files, read, laid out with the `MATH` table of their font, drawn, edited and written, with the linear format of Word and LaTeX as input and output, #2637) joins for `0.7.0`. It depends on `ferroui-openxml`, `ferroui-drawingml`, `ferroui-document-text` and the contract crates, and not on a backend or on the controls.
`ferroui-openxml-encryption` (`src/OpenXml/FerroUI.OpenXml.Encryption`, Office documents; opens and writes the Word, Excel and PowerPoint files that are encrypted with a password, #2626) joins for `0.7.0`. It depends on `ferroui-openxml`, and not on a backend or on the controls.
`ferroui-openxml-diagram` (`src/OpenXml/FerroUI.OpenXml.Diagram`, Office documents; the diagrams (SmartArt) of Word, Excel and PowerPoint files, laid out by their layout definitions, edited and created with the layouts, styles and colors of a gallery, #2637) joins for `0.7.0`. It depends on `ferroui-openxml`, `ferroui-drawingml`, `ferroui-document-text` and `ferroui-geometry`, and not on a backend or on the controls.
`ferroui-spreadsheet-xlsx` (`src/Spreadsheet/FerroUI.Spreadsheet.Xlsx`, Office documents; reads and writes the workbooks of `ferroui-spreadsheet-core` as Excel files and CSV, and keeps what the model does not know, #2631) joins for `0.7.0`. It depends on `ferroui-spreadsheet-core`, `ferroui-openxml` and `ferroui-drawingml`, and not on the controls.
`ferroui-controls-word` (`src/FerroUI.Controls.Word`, Controls and themes; the editor of Word documents with its rulers, dialogs and panes, with their Fluent, Simple, WinUI, macOS and Material control themes, docs/word.md, #2640) joins for `0.7.0`. It compiles its theme documents in its build script (`links = "ferroui_controls_word_xaml"`) and is not part of the facade.
`ferroui-spreadsheet-rendering` (`src/Spreadsheet/FerroUI.Spreadsheet.Rendering`, Office documents; draws the worksheets of `ferroui-spreadsheet-core` through the rendering contracts and keeps them as tiles on the compositor, #2631) joins for `0.7.0`. It depends on the contract crates, `ferroui-compositor` and the other document crates, and not on a backend or on the controls.
`ferroui-controls-spreadsheet` (`src/FerroUI.Controls.Spreadsheet`, Controls and themes; the editor of workbooks with its formula bar, sheet tabs, status bar, dialogs and the grid of cells, with a theme for each theme of the framework, #2631) joins for `0.7.0`. It depends on `ferroui-controls`, `ferroui-controls-office` and the spreadsheet and chart crates, and with its feature `macros` on `ferroui-controls-visualbasic` and the crates of Visual Basic.
`ferroui-controls-visualbasic` (`src/FerroUI.Controls.VisualBasic`, Controls and themes; runs the macros of documents in an application: their message boxes, windows and user forms, the list of macros, the bar that asks before they run, and the editor for Visual Basic with its debugger and form designer, #2631) joins for `0.7.0`. It depends on `ferroui-controls` and the crates of Visual Basic.
`ferroui-visualbasic-syntax` (`src/VisualBasic/FerroUI.VisualBasic.Syntax`, Office documents; the lexer and the parser of Visual Basic 6 and of VBA, and the way the editor of Office writes a line, #2631) joins for `0.7.0`. It has no dependency on the framework.
`ferroui-visualbasic-runtime` (`src/VisualBasic/FerroUI.VisualBasic.Runtime`, Office documents; the values, the standard library and the machine that runs compiled programs, and the description of the object models of applications, #2631) joins for `0.7.0`. It depends on `ferroui-visualbasic-syntax` alone.
`ferroui-visualbasic-compiler` (`src/VisualBasic/FerroUI.VisualBasic.Compiler`, Office documents; checks projects and compiles them for the machine, and answers what an editor asks while a user writes, #2631) joins for `0.7.0`. It depends on `ferroui-visualbasic-syntax` and `ferroui-visualbasic-runtime`.
`ferroui-visualbasic-project` (`src/VisualBasic/FerroUI.VisualBasic.Project`, Office documents; reads and writes `vbaProject.bin` of Office files and the projects of Visual Basic 6, #2631) joins for `0.7.0`. It depends on the other crates of Visual Basic, on `ferroui-openxml-encryption` for compound files and, for whole Office files, on `ferroui-openxml`.
`ferroui-visualbasic-tool` (`src/VisualBasic/FerroUI.VisualBasic.Tool`, Office documents; the command line compiler `ferroui-vb`, which checks, runs and builds projects and moves macros in and out of Office files, #2631) joins for `0.7.0`. It depends on the other crates of Visual Basic, `ferroui-openxml` and `ferroui-platform-core`.
`ferroui-visualbasic-host` (`src/VisualBasic/FerroUI.VisualBasic.Host`, Office documents; what an application needs to run the macros of its documents, and the parts of the object models that Office applications share, such as shapes, charts and file dialogs, #2631) joins for `0.7.0`. It depends on the other crates of Visual Basic and, for shapes and charts, on `ferroui-drawingml` and `ferroui-openxml-charts`.
`ferroui-visualbasic-forms` (`src/VisualBasic/FerroUI.VisualBasic.Forms`, Office documents; the user forms of macros with their controls: what programs do with them, and how the files of Office keep them, #2631) joins for `0.7.0`. It depends on `ferroui-visualbasic-runtime` and `ferroui-visualbasic-project`, and not on a backend or on the controls.
`ferroui-spreadsheet-automation` (`src/Spreadsheet/FerroUI.Spreadsheet.Automation`, Office documents; the object model that macros of workbooks use, with its events and its functions in cells, #2631) joins for `0.7.0`. It depends on `ferroui-spreadsheet-core`, `ferroui-spreadsheet-xlsx`, `ferroui-openxml-charts` and `ferroui-visualbasic-host`.
`ferroui-spelling` (`src/FerroUI.Spelling`, Controls and themes; a spell checker that reads dictionaries in the Hunspell format, with suggestions, the words of running text and a dictionary of the user, for Linux and for applications with dictionaries of their own) joins for `0.7.0`. It has no dictionary in it, depends on `ferroui-platform-core` and the windowing contracts, and is not part of the facade. It is the optional feature `spell-checker` of `ferroui-desktop` on Linux, for `use_platform_spell_checker`, so it is published before that crate.
`ferroui-controls-context-help` (`src/FerroUI.Controls.ContextHelp`, Controls and themes; the help catalog, help session and callout placement with the `HelpCard` and `HelpOverlay` controls and their Fluent, Simple and WinUI control themes, docs/context-help.md) joined with #1638 for `0.7.0`, moved from Pdf Studio. It compiles its theme documents in its build script (`links = "ferroui_controls_context_help_xaml"`) and is not part of the facade.
`ferroui-controls-wizard` (`src/FerroUI.Controls.Wizard`, Controls and themes; the guided workflow engine with the `Wizard` control, its parts and their Fluent, Simple and WinUI control themes, docs/wizard.md) joined with #1638 for `0.7.0`, moved from Pdf Studio. It compiles its theme documents in its build script (`links = "ferroui_controls_wizard_xaml"`) and is not part of the facade.
`ferroui-printing` (`src/FerroUI.Printing`, Controls and themes; the print provider of a top level, print tickets and capabilities, print jobs, the document model, page rendering, print to PDF and the `PrintPreview` control, docs/porting/printing.md) joins for `0.8.0` (#1879). It compiles the control themes of `PrintPreview` in its build script (`links = "ferroui_printing_xaml"`), is not part of the facade, and nothing of the framework depends on it: an application that does not print links none of it. It is a new name on crates.io (section 8.3).
`ferroui-animated-visuals` (`src/FerroUI.AnimatedVisuals`, Controls and themes; the Lottie runtime compiled to composition visuals, WinUI's `AnimatedVisualPlayer`, `AnimatedIcon`, `AnimatedIconSource`, `LottieVisualSource`, the animated visuals WinUI ships and the `ProgressRing` visual host, #557) joins for `0.7.0`. It exports its type model in its build script (`links = "ferroui_animated_visuals_xaml"`), has no theme documents and is not part of the facade.
`ferroui-markup-xaml-winui` (`src/Markup/FerroUI.Markup.Xaml.WinUI`, Markup; the WinUI XAML importer and its run-time loading entry points, from #286, W9; its x:Bind property-path adapter was removed in #525, X6, for the x:Bind core of `ferroui-markup-xaml`) joined with the W9 pull request. It exports its type model in its build script (`links = "ferroui_markup_xaml_winui_xaml"`) and is an optional part of the facade (`winui-xaml`).

The five crates of Dock joined for `0.7.0` (#1578, docs/release-components.md, section 2), made from the 23 crates of the port: `ferrodock-model` (`src/Dock/FerroDock.Model`, Controls and themes; the model with the recycling contracts, the value bridge and the `Load` and `Reference` markup extensions), `ferrodock-model-reactiveui` (`src/Dock/FerroDock.Model.ReactiveUI`; the ReactiveUI models with their services), `ferrodock` (`src/Dock/FerroDock`; the controls, the model metadata and the settings, with the themes `fluent` (default), `simple` and `browser`, the inspector views `diagnostics` and the ReactiveUI metadata `reactiveui` as features), `ferrodock-serializer-json` (`src/Dock/FerroDock.Serializer.Json`; with the feature `reactiveui`). `ferrodock-model` exports its type model and `ferrodock` compiles its markup in their build scripts (`links = "ferrodock_model_xaml"`, `"ferrodock_xaml"`); the markup assembly of `ferrodock` is `FerroDock`. They are optional parts of the facade (`dock`, `dock-reactiveui`, `dock-serializer`). The two generators of the JSON metadata (`ferrodock-serializer-system-text-json-generators`, `-generators-rust`), the sample and the four test crates of Dock are not published.

`ferroui-ident-macros` (`src/FerroUI.Ident.Macros`, Core; the procedural macros `ferro_idents!`, which joins identifiers inside the declarative macros of the framework, and `constructor` and `instantiate!`, which make an object where it stays) joined with #1026 for `0.6.0`, in place of the unmaintained `paste`. It has no dependencies, so `ferroui-base` does not compile `syn` for it, and it is published before `ferroui-system` and `ferroui-base`. It is a new name on crates.io: the token of the release has to be allowed to create crates, and the crate counts against the rate limit of new crates (section 8.3).
`ferroui-controls-motion` (`src/FerroUI.Controls.Motion`, Controls and themes; the motion controls of WinUI on the composition API, #1272).
`ferroui-svg` (`src/FerroUI.Svg`, Controls and themes; SVG images decoded into geometry and brushes and drawn as vectors by each backend, #1260).

The two components joined the workspace for 0.7.0 (#1578, docs/release-components.md, section 3), each with its own licence (section 5), Controls and themes:

- Ribbon (`components/FerroRibbon`): `ferroribbon-core` (`src/FerroRibbon.Core`; the models without controls: commands, adaptive layout, KeyTips, search, customization and state), `ferroribbon-platform` (`src/FerroRibbon.Platform`; collation and number formatting from ICU, Windows or the browser's `Intl`) and `ferroribbon` (`src/FerroRibbon`; the controls, their themes and markup metadata; `links = "ferroribbon_xaml"`). Edition 2024, Rust 1.93. Part of the facade as its feature `ribbon`.
- FerroBoard (`components/FerroBoard`): `ferroboard-core` (`src/FerroBoard.Core`; the keyboard engine), `ferroboard-core-ferro` (`src/FerroBoard.Core.Ferro`; its FerroUI type metadata, `links = "ferroboard_core_ferro_xaml"`) and `ferroboard-controls` (`src/FerroBoard.Controls`; the controls, `links = "ferroboard_controls_xaml"`). Edition 2024. Part of the facade as its feature `board`.

Their samples and consumer tests are members with `publish = false` (section 1.2). Their lock files and `[workspace]` sections are gone: they are resolved with the root `Cargo.lock`, and their dependencies are pinned in the root `[workspace.dependencies]`. The workspace runs of the continuous integration leave them out (`--exclude 'ferroboard*' --exclude 'ferroribbon*'`): FerroBoard is tested by its step of the Linux job (`components/FerroBoard/scripts/check_component.py`), Ribbon by `ferroribbon.yml` on Linux, macOS and Windows.

Every crate was checked in the same way: packaged, and built from its package, by `scripts/release/publish.sh --dry-run` (section 8). `cargo publish --dry-run -p <crate>` cannot be used for this before the first release: it resolves the dependencies of the package in the registry, where the other crates of the workspace are not yet. `cargo package --workspace` (Cargo 1.90 and later) resolves them among the packages it has just assembled instead, which is what the dry run uses, and so every crate got the full check, not only the ones without dependencies in the workspace.

### 1.2 The crates that are never published

Each states `publish = false`.

| Crate | Directory | What it is |
|---|---|---|
| `control-catalog` | `samples/ControlCatalog` | Sample application |
| `control-catalog-desktop` | `samples/ControlCatalog.Desktop` | Desktop entry point of the sample |
| `control-catalog-browser` | `samples/ControlCatalog.Browser` | Browser entry point of the sample |
| `mini-mvvm` | `samples/MiniMvvm` | View-model library of the samples |
| `render-demo`, `binding-demo`, `virtualization-demo`, `text-test-app`, `sandbox`, `app-without-lifetime`, `integration-test-app`, `print-report` | `samples/RenderDemo`, `samples/BindingDemo`, `samples/VirtualizationDemo`, `samples/TextTestApp`, `samples/Sandbox`, `samples/AppWithoutLifetime`, `samples/IntegrationTestApp`, `samples/PrintReport` | Sample applications, each with its desktop entry point |
| `control-samples` | `samples/SampleControls` | Shared controls of the samples |
| `sample-build`, `sample-support`, `sample-testing` | `samples/SampleBuild`, `samples/SampleSupport`, `samples/SampleTesting` | Build script, markup tables and test harness of the small samples |
| `ferroui-leak-tests` | `tests/FerroUI.LeakTests` | Leak tests |
| `ferroui-benchmarks` | `tests/FerroUI.Benchmarks` | Benchmarks |
| `ferroui-integration-tests-control-catalog` | `tests/FerroUI.IntegrationTests.ControlCatalog` | Cross-platform ControlCatalog integration test suite (`ferroui-automation`) |
| `ferroui-markup-xaml-tests` | `tests/FerroUI.Markup.Xaml.UnitTests` | Test crate |
| `xaml-include-fixture-theme` | `tests/XamlIncludeFixture/Theme` | Test fixture |
| `xaml-include-fixture-application` | `tests/XamlIncludeFixture/Application` | Test fixture |
| `generated-rust-fixture-library`, `generated-rust-fixture-consumer` | `tests/GeneratedRustFixture/Library`, `tests/GeneratedRustFixture/Consumer` | Test fixture: the generated Rust of classes another crate constructs, and of names that collide (#849) |
| `ferroui-render-backends-comparison` | `tests/FerroUI.RenderBackends.Comparison` | Comparison harness of the render backends |
| `ferroui-render-tests` | `tests/FerroUI.RenderTests` | Upstream's render tests against its expected images |
| `ferrodock-serializer-system-text-json-generators`, `ferrodock-serializer-system-text-json-generators-rust` | `src/Dock/FerroDock.Serializer.SystemTextJson.Generators`, `src/Dock/FerroDock.Serializer.SystemTextJson.Generators.Rust` | Compile-time tools of the JSON metadata of Dock, used by its test crates |
| `ferrodock-reactiveui-sample` | `samples/Dock/FerroDockReactiveUISample` | Sample application of Dock |
| `ferrodock-markup-tests`, `ferrodock-settings-markup-tests`, `ferrodock-serializer-generated-tests`, `ferrodock-bindings-tests` | `tests/Dock/*` | Test crates of Dock: compiled markup consumers, the generated JSON metadata, the bindings of the Fluent dock theme without the tables of types |
| `ferroribbon-sample`, `ferroribbon-native-probe`, `ferroribbon-browser` | `components/FerroRibbon/samples/FerroRibbon.Sample`, `.NativeProbe`, `.Browser` | The Ribbon gallery (desktop and browser) and the sample of its layout on native controls |
| `ferroribbon-core-consumer`, `ferroribbon-markup-consumer`, `ferroribbon-search-consumer` | `components/FerroRibbon/tests/...` | Consumers of the Ribbon libraries, with the framework fixtures |
| `ferroboard-sample`, `ferroboard-browser`, `ferroboard-ios`, `ferroboard-android` | `components/FerroBoard/samples/...` | The FerroBoard sample and its browser, iOS and Android hosts |
| `ferroboard-native-consumer`, `ferroboard-native-android` | `components/FerroBoard/tests/...` | A consumer of the FerroBoard libraries alone, and its Android test host |

### 1.3 Dependency order

A crate is published after every crate of the workspace its package depends on: normal dependencies, build dependencies, and development dependencies that have a version. The last kind counts because Cargo resolves the development dependencies of a package when it assembles it, so they have to be in the registry too.

That makes a cycle through development dependencies a problem that normal builds do not have. There was one: the Skia backend tests with the Inter font collection, and the font collection tests with the Skia backend. Cargo leaves a development dependency out of the uploaded manifest when it has a path and no version, so `ferroui-fonts-inter` names `ferroui-skia` by its path alone (not `workspace = true`, which would bring the version). `crates.py order` fails with the crates involved and this remedy when a new cycle appears.

### 1.4 How a new crate joins

1. Add it to `members` of the root manifest, with `version.workspace = true` and the other inherited keys of an existing crate (`edition`, `rust-version`, `license`, `repository`, `homepage`, `readme`, `keywords`, `categories`), its own one-line `description`, and `[package.metadata.release] group = "<core|controls|markup|rendering|platforms|tools>"`.
2. A crate that is not for crates.io (a sample, a test crate, a fixture, a benchmark, a tool of the repository) states `publish = false`, and nothing else is needed.
3. A crate that is published gets its entry in `[workspace.dependencies]` with a path and the pinned version, as the others, and is depended on with `workspace = true`. In its directory, `ln -s <relative path to the root>/LICENSE LICENSE` and `ln -s <relative path to the root>/NOTICE.md NOTICE-PROJECT.md` (section 5).
4. Run `scripts/release/readme-crates-table.sh` and `scripts/release/publish.sh --dry-run --no-verify`. The second is what the continuous integration runs; it says what is missing.

A published crate must not depend on an unpublished one, except through a development dependency that has a path and no version.

## 2. Names

Every name was looked up on 2026-10-10 in the sparse index of crates.io (`https://index.crates.io/...`, which answers 404 for a name no crate has) and with `cargo search`. crates.io treats `-` and `_` as the same character in a name.

| Name | State |
|---|---|
| The 24 `ferroui-*` crates of section 1.1 | free |
| `xamlx` | free |
| `microcom-codegen` | free |
| `ferroui` (the bare name) | free |
| `ferro-ui`, `ferro_ui` | free |
| `ferroui-windows`, `ferroui-win32`, `ferroui-linux`, `ferroui-x11` (candidates for the platform crates in progress) | free |

No name was taken then, so nothing blocked on names. A name is claimed by the first publish and by nothing else; the first preview claimed all 37 names below for the project. All 37 names of the first preview (the 31 crates with code and the six reserved names of section 2.2) were looked up again on 2026-10-10 before the release, and all were free.

Two names are not under the `ferroui-` prefix. The owner decided on 2026-10-10 to keep the names as they are (section 12): `xamlx` is the name of the external library the crate is a port of, and `microcom-codegen` is named after the interop library whose design it follows. Publishing them claims those names on crates.io for this project. The alternatives are `ferroui-xamlx` and `ferroui-microcom-codegen`; a rename touches the manifests, the `use` paths and the profile overrides of the root manifest.

### 2.1 The bare name `ferroui`: the facade crate

`ferroui` is the name people will try first. It was published with the first preview as an empty placeholder (section 2.2); for the second preview it is the facade crate, built as proposed here before (2026-10-15):

- **No code of its own.** `src/FerroUI/lib.rs` holds re-exports, a prelude of re-exports and documentation, and `#![forbid(unsafe_code)]`. Every module of the crate is one crate of the workspace, under the name of that crate without the `ferroui-` prefix (`-` becomes `_`), so the module of a crate never has to be looked up: `ferroui-base` is `ferroui::base`, `ferroui-themes-fluent` is `ferroui::themes_fluent`.
- **Features choose the parts**, so that an application names one dependency, `ferroui = "=0.1.0-preview.2"`:

  | Feature | Brings | Modules | Default |
  |---|---|---|---|
  | (none) | `ferroui-base`, `ferroui-controls`, `ferroui-markup` | `base`, `controls`, `markup` | always |
  | `desktop` | `ferroui-desktop` (platform detection) with Skia, HarfBuzz and the platform of the operating system: `ferroui-native` on macOS, `ferroui-win32` on Windows, `ferroui-x11` on Linux | `desktop`, `skia`, `harfbuzz`, `native` / `win32` / `x11` | yes |
  | `text-menu` | with `desktop`, the text menus of the platform on macOS and Windows for the text controls (`ferroui-desktop/text-menu`, docs/porting/native-text-services.md; added for 0.7) | none | no |
  | `fluent` | `ferroui-themes-fluent` | `themes_fluent` | yes |
  | `simple` | `ferroui-themes-simple` | `themes_simple` | no |
  | `winui-theme` | `ferroui-themes-winui` | `themes_winui` | no |
  | `xaml` | `ferroui-markup-xaml` and the run-time loader (`ferroui-markup-xaml-loader` with its feature `runtime`) | `markup_xaml`, `markup_xaml_loader` | no |
  | `winui-xaml` | `ferroui-markup-xaml-winui` (the WinUI XAML importer; turns on `xaml`, whose x:Bind core compiles its x:Bind) | `markup_xaml_winui` | no |
  | `color-picker`, `dialogs` | `ferroui-controls-color-picker`, `ferroui-dialogs` | `controls_color_picker`, `dialogs` | no |
  | `ribbon` | `ferroribbon` and `ferroribbon-core` (the Ribbon, with `ferroribbon-platform` on the desktop and in the browser; MIT, with Apache-2.0 portions in `ferroribbon`; added for 0.7) | `ribbon`, `ribbon_core` | no |
  | `board` | `ferroboard-controls`, `ferroboard-core` and `ferroboard-core-ferro` (the FerroBoard on-screen keyboard; **Apache-2.0**, section 5; added for 0.7) | `board`, `board_core`, `board_core_ferro` | no |
  | `charts` | `ferroui-controls-charts` (WinUI public-contract port) | `controls_charts` | no |
  | `inking` | `ferroui-controls-inking` (the port of WinUI's inking controls) | `controls_inking` | no |
  | `repeater` | `ferroui-controls-repeater` (the port of WinUI's Repeater) | `controls_repeater` | no |
  | `devtools` | `ferroui-devtools`, `ferroui-inspect` (opt-in CDP inspection and automation) | `devtools` | no |
  | `diagnostics` | `ferroui-diagnostics` (added for 0.4) | `diagnostics` | no |
  | `treedatagrid` | `ferroui-controls-treedatagrid` and `ferroui-treedatagrid-core` (added for 0.2) | `controls_treedatagrid`, `treedatagrid_core` | no |
  | `browser` | `ferroui-browser`, with Skia and HarfBuzz | `browser`, `skia`, `harfbuzz` | no |
  | `vello`, `vello-hybrid`, `vello-gpu` | `ferroui-vello`; the second and third turn on its features `hybrid` and `gpu` | `vello` | no |
  | `headless` | `ferroui-headless` | `headless` | no |
  | `media3d` | `ferroui-media3d` (WPF-style 3D: `Viewport3D` and the Media3D scene model, #608, added for 0.5), and the feature `media3d` of `ferroui-skia` and `ferroui-vello` where they are enabled, which draws the scenes through `ferroui-render3d` (its wgpu executor in the GPU modes of Vello) | `media3d` | no |
  | `opengl`, `metal`, `vulkan` | the platform graphics contracts `ferroui-opengl`, `ferroui-metal`, `ferroui-vulkan` | `opengl`, `metal`, `vulkan` | no |
  | `dock` | `ferrodock` (the dock controls; its Fluent and Simple dock themes with the features `fluent` and `simple` of the facade) and `ferrodock-model` (added for 0.7, #1578) | `dock`, `dock_model` | no |
  | `dock-reactiveui` | `ferrodock-model-reactiveui` and the feature `reactiveui` of `ferrodock` (turns on `dock` and `reactiveui`) | `dock_model_reactiveui` | no |
  | `dock-serializer` | `ferrodock-serializer-json` (with its feature `reactiveui` when `dock-reactiveui` is on) | `dock_serializer_json` | no |

  The modules of the components are named after the component, not the crate (`ferroribbon` is `ribbon`, `ferroboard-controls` is `board`), as Dock's are (docs/release-components.md, section 2.3). The last row was not in the proposal. The contracts are what an application names when a control of its own draws with the graphics API (an OpenGL control, the import of external objects), and upstream's meta package brings them; they are small and of Rust alone, so they are features and not defaults. An application for the browser turns the default features off and names `browser` and a theme.
- **The prelude** (`ferroui::prelude`) holds what a minimal application names, which is what the minimal applications of the repository import (`src/FerroUI.Desktop/examples/hello_window.rs`, `src/FerroUI.Themes.Simple/examples/themed_window.rs`, the `App` and `Program` of the small samples): the declaration of an application class (`ferro_class!`, `ferro_impl_classes!`, `instantiate`, `Ref`, `FerroObjectImpl`, `Application`, `ApplicationImpl`, `ApplicationImplExt`, `NewApplication`), starting it (`AppBuilder`, and `AppBuilderDesktopExtensions` with `desktop`), the window and the common controls and panels (`Window`, `Control`, `Border`, `Button`, `CheckBox`, `TextBlock`, `TextBox`, `StackPanel`, `Grid`), the values of a layout (`Thickness`, `CornerRadius`, `HorizontalAlignment`, `VerticalAlignment`, `Orientation`, `Color`) and the theme of the features that are on (`FluentTheme`, `SimpleTheme`). Nothing else: the rest is reached through the modules, so that a glob import of the prelude does not shadow the names of an application.
- **Not in the facade.** The build-time crates (`ferroui-build`, `ferroui-build-scan`, `xamlx`): a build dependency cannot be re-exported, and the code the markup compiler writes names the crates it calls by their own names (`::ferroui_base::...`, `::ferroui_markup_xaml::...`), so a crate that compiles its markup depends on those crates directly. The tools and the designer support (`ferroui-designer-support`, `ferroui-remote-protocol`, `microcom-codegen`, `ferroui-mcp`), the interop runtime of the native platforms (`ferroui-microcom`), the font collection (`ferroui-fonts-inter`), the platforms that are opted into by name (`ferroui-wayland`, `ferroui-freedesktop`, `ferroui-linuxframebuffer`, `ferroui-ios`, `ferroui-android`), the WinUI integration (`ferroui-winui`) and the VNC server of the headless platform (`ferroui-headless-vnc`): an application names those crates beside the facade.
- **Upstream's counterpart** is its meta package: it references the core libraries of `build/CoreLibraries.props` (base, controls, designer support, OpenGL, Metal, Vulkan, dialogs, markup, XAML, MicroCom), the remote protocol, the build tasks, the source generators and the analyzers, and carries the props and targets of the build and the previewer. The desktop entry point and the themes are separate packages there (`Avalonia.Desktop`, `Avalonia.Themes.Fluent`); here they are features of the facade, on by default, because the facade is the one dependency of an application. MSBuild props and targets have no counterpart (Cargo has no build integration a library can bring), and the build tasks and generators are the build script of an application.
- It is pinned to the other crates like every crate of the workspace, so `ferroui = "=0.1.0-preview.2"` selects one consistent set, which is the main use of it during the previews. It depends on 22 crates of the workspace and is published after all of them (`crates.py order`).
- **Verified** (2026-10-15, macOS): the example `hello` (`src/FerroUI/examples/hello.rs`, a window with a text block and a button under the Fluent theme, written against the prelude alone) builds and runs (`FERROUI_SMOKE_EXIT_MS=2500 cargo run -p ferroui --example hello`: the window opens and closes, exit code 0); the two documentation tests of `lib.rs` pass (a complete application, compiled; the builder after platform detection, run); `cargo check -p ferroui` passes with no features and with every feature; the documentation builds without warnings with the features of docs.rs.

### 2.2 Reserved names

The owner decided on 2026-10-10 to reserve, with the first preview, the names of the parts that did not exist yet. Each was published with `0.1.0-preview.1` as a placeholder: a member of the workspace with a manifest, a crate comment that said it is a placeholder, no code and no dependencies, and a description on crates.io that started with "Reserved name". All six are real crates since 2026-10-15, at the same path and name, and are published with real descriptions from `0.1.0-preview.2` on; no crate of the workspace is a placeholder any more.

| Crate | Directory | Now |
|---|---|---|
| `ferroui` | `src/FerroUI` | the facade crate of section 2.1 |
| `ferroui-wayland` | `src/FerroUI.Wayland` | the Wayland platform (upstream `Avalonia.Wayland`; `docs/porting/wayland-platform.md`) |
| `ferroui-vulkan` | `src/FerroUI.Vulkan` | the Vulkan platform contracts (upstream `Avalonia.Vulkan`; `docs/porting/vulkan.md`) |
| `ferroui-linuxframebuffer` | `src/Linux/FerroUI.LinuxFramebuffer` | the Linux framebuffer platform (upstream `Avalonia.LinuxFramebuffer`; `docs/porting/linux-framebuffer-platform.md`) |
| `ferroui-winui` | `src/Windows/FerroUI.WinUI` | the WinUI integration (upstream `Avalonia.WinUI`; `docs/porting/winui.md`) |
| `ferroui-headless-vnc` | `src/Headless/FerroUI.Headless.Vnc` | the VNC server of the headless platform (upstream `Avalonia.Headless.Vnc`; `docs/porting/headless-vnc.md`) |

crates.io has no way to reserve a prefix: names are flat, and owning `ferroui` or any `ferroui-*` crate gives no right over other names that begin the same way. Publishing a name is the only protection. Not reserved: a name for the UI Automation bridge of Windows (a module of `ferroui-win32`, `automation`) and names for the upstream projects that have no counterpart in Rust (the interoperability with other .NET toolkits, the adapters of .NET test frameworks, the analyzers).

## 3. Version scheme

**Semantic versioning, one version for the whole workspace, previews as pre-releases.** The previews are `0.1.0-preview.1`, `0.1.0-preview.2`, ... and then `0.1.0`. In the order of semantic versioning `0.1.0-preview.1 < 0.1.0-preview.2 < 0.1.0`; the numeric identifier after `preview.` is compared as a number, so `preview.10` follows `preview.9`.

Why pre-release identifiers and not `0.1.0`, `0.1.1`, ...: Cargo treats `0.1.x` versions as compatible with one another, and a preview is not compatible with the one before it. A pre-release says so, and Cargo never selects a pre-release unless the requirement names one: `ferroui-base = "0.1"` does not match `0.1.0-preview.1`. Nobody gets a preview by accident, and when `0.1.0` is published, requirements written for it never fall back to a preview.

**The crates of the workspace are pinned to one another exactly.** A requirement that names a pre-release without `=` (`"0.1.0-preview.1"`) is a caret requirement: it matches that preview, every later preview of `0.1.0`, and `0.1.x` releases. Cargo would then be free to build `ferroui-controls 0.1.0-preview.1` against `ferroui-base 0.1.0-preview.3`, which was never built or tested together and, between previews, will not compile. So every dependency between crates of the workspace is `version = "=<the version of the workspace>"`: the crates of a release resolve only as the set they were released as. An application does the same and names one version for every FerroUI crate (README, "Installation").

After `0.1.0` the scheme repeats for the next minor version: its previews are `0.2.0-preview.1`, `0.2.0-preview.2`, ... and then `0.2.0`; a fix of `0.1.0` that keeps its public API would be `0.1.1`. `0.2.0` was released without a preview of it on crates.io (the workspace carried `0.2.0-preview.1` on `main` only); the work towards `0.3.0` was published as its preview `0.3.0-preview.1`, and `0.3.0` followed it with the same contents. The work towards `0.4.0` is published as its previews, from `0.4.0-preview.1`. `0.5.0` was released without a preview of it on crates.io, as `0.2.0` was. After `0.5.0`, `main` carried the previews of `0.5.1` (`0.5.1-preview.1`), which kept the public API of 0.5 (owner decision, 2026-11-14). No `0.5.x` release followed: the work of the 0.5.1 milestone is released in `0.6.0` (owner decision, 2026-11-19), and `main` carried the previews of `0.6.0` from `0.6.0-preview.1`, which could change any part of the public API (the API gate compared nothing until `0.6.0`, section 3.1). `0.6.0` was released without a preview of it on crates.io, as `0.5.0` was. After `0.6.0`, `main` carries the previews of `0.7.0` from `0.7.0-preview.1`, which may change any part of the public API, so the API gate compares nothing until `0.7.0` (section 3.1).

The exact pins stay when `0.1.0` is released. They can be relaxed to caret requirements once the crates keep semantic versioning towards one another individually, which is a later decision.

**Version updates.** All members inherit `[workspace.package].version` from the root manifest. Dependencies between members use the pins in `[workspace.dependencies]` or an explicit inline path pin where a member needs its own dependency options. The release script updates both forms. The components (`components/FerroBoard`, `components/FerroRibbon`) are members of the workspace and inherit the version like every crate (owner decision, 2026-12-02: every crate is at the version of the release).

```sh
scripts/release/set-version.sh 0.1.0-preview.2
```

The script checks the new versions and pins with `cargo metadata` and refreshes `Cargo.lock` with `cargo update --workspace`. The continuous integration check also verifies the versions and pins.

A version that was published is never reused. If a release stops half way and cannot be completed (section 8.3), the next attempt is the next preview number.

### 3.1 API stability

Within a minor version the public API of the published crates only grows: `0.4.x` adds members and types and changes or removes none, and neither the default value of a property nor its default binding mode changes. Two checks of the continuous integration enforce it on every pull request that changes more than documentation:

- **Signatures** (job `api-gate` of `ci.yml`, "API gate (cargo-semver-checks)"): `scripts/api-gate/semver_checks.py` runs [cargo-semver-checks](https://github.com/obi1kenobi/cargo-semver-checks) for each published crate against the sources of the release, with the release type `minor`. It does not let cargo-semver-checks build each crate on its own (74 crates, each compiling its dependencies again, took hours): it documents all the published crates as rustdoc JSON in one `cargo doc` for the pull request and one for the baseline (a worktree of the baseline commit), with the features cargo unifies for them, and runs cargo-semver-checks on the two JSON files of each crate. CI caches the documentation of the baseline under the baseline commit and the rustc version (`semver_checks.py --baseline-key`; the nightly run of main saves it for every pull request), and runs the gate only when a pull request changes `src/`, a manifest, `Cargo.lock` or the script. The baseline is the tag of the release, `v0.5.0` (published 2026-11-14), or `BASELINE_COMMIT` of the script, the commit of that tag, in a clone without tags (until the tag exists, the commit of `main` the release pull request was made from, which has the same API). A crate the baseline does not have is not checked. The lints `constructible_struct_adds_field` and `repr_c_plain_struct_fields_reordered` are not counted for the `*VTable` structs that `ferro_class!` writes: they are the dispatch machinery of the class model, every new virtual member adds a field to its table, and no application constructs one. `constructible_struct_adds_field` is not counted either for the metadata structs `MarkupType` (ferroui-base) and `TypeModel` (ferroui-build-scan), which are built only through `MarkupType::new` and `TypeModel::new` with the struct update syntax and grow with the compiler metadata of the markup compiler. `enum_variant_added` is not counted for the enum `GraphicsEffect` (ferroui-base), the effect descriptions of the WinUI composition API, which gain the Win2D effects of the WinUI materials within 0.4 (owner decision, 2026-10-30, #325); it becomes `#[non_exhaustive]` in 0.5. Every other result counts. It runs on macOS, where the whole workspace builds, so the API of a platform crate is the one it has when built for macOS. `semver_checks.py --list` prints the baseline and the crates without running anything.
- **Defaults of properties** (`property_defaults_tests` of `ferroui-controls`, run by the Linux job of `ci.yml`): the owner, name, value type, default value, default binding mode and inheritance of every styled and attached property of the public types of `ferroui-base` and `ferroui-controls`, and every type whose default or binding mode of a property differs from its base type's, compared with the checked-in `src/FerroUI.Controls/property_defaults.snapshot`. A changed or removed line fails as a break; an added line fails until the snapshot records it, which a pull request that adds properties does by regenerating it:

  ```sh
  FERROUI_UPDATE_PROPERTY_DEFAULTS=1 cargo test -p ferroui-controls --lib property_defaults
  ```

A change that has to break the API waits for the next minor version. While the workspace is at a preview of it (`0.5.0-preview.1` on `main` after `0.4.0`), the gate compares nothing and says so (`semver_checks.py --applies` prints `false`): the previews may change any part of the API, and that is where such a change lands. The branch of the release (`release/0.4.x`) stays at `0.4.x` and keeps the gate for its fixes. When a release starts a minor version (`0.5.0`), its pull request sets `BASELINE_VERSION` and `BASELINE_COMMIT` of the script to that release, and the gate compares again. The tag does not exist yet, so the pull request names the commit: `python3 scripts/api-gate/set_baseline.py <version> --commit <the merge base of the release branch with main, after the last merge of main into it>`, which has the API of the release. After tagging, `python3 scripts/api-gate/set_baseline.py --check` says whether that commit is the commit of the tag; when it is not (a fix landed on the branch after the last merge of main), `set_baseline.py <version>` with the tag in the clone sets it, in a pull request of its own.

## 4. Metadata

`crates.py check` requires of every published crate: `description`, `license`, `repository`, `readme`, `keywords` (at most five) and `categories`, and the group of the README table. `homepage`, `readme`, `keywords` and `categories` are stated once in `[workspace.package]` and inherited; the build crates, the interop crates and `xamlx` state keywords and categories of their own. The `readme` is the README of the repository: Cargo copies a readme from outside the package directory into the package.

The descriptions are one line each and do not name the upstream project. The rule of the port holds for manifests as for sources: the upstream name appears only in `docs/`, `scripts/`, the README and the `NOTICE` files.

Nine crates had no description and received one: `ferroui-base`, `ferroui-controls`, `ferroui-markup`, `ferroui-desktop`, `ferroui-harfbuzz`, `ferroui-skia`, `ferroui-native`, `ferroui-microcom` and `microcom-codegen`.

No crate has a git dependency. The `links` keys (the crates that export a type model or compiled markup to the build scripts of their dependents) are unique, which `crates.py check` verifies.

## 5. Licence and notices

Every crate is `license = "MIT"`, with three exceptions that `crates.py check` takes from its list `LICENSES` (any other value fails):

| Crate | `license` | Why |
|---|---|---|
| `ferroui-themes-material` | `MIT AND Apache-2.0 AND OFL-1.1` | the Material Design sources and icons (Apache-2.0) and the Roboto fonts (OFL-1.1) it embeds |
| `ferroribbon` | `MIT AND Apache-2.0` | the Apache-2.0 portions its `NOTICE.md` names, with the licence in `LICENSE-APACHE-2.0.md` |
| `ferroboard-*` | `Apache-2.0` | FerroBoard keeps the licence of the keyboard it derives from (docs/release-components.md, section 3.3) |

The facade (`ferroui`) stays MIT; its features `ribbon` and `board` bring the crates above, which the documentation of the features says.

Cargo accepts that key alone, but the licence text and the attributions have to travel with the code: the project is a port, the notices of the upstream projects live in the `NOTICE` files, and the component-level notices refer to the notice at the root of the repository. A package holds only files of its own directory, so every published crate directory has two symbolic links, which `cargo package` follows:

| In the package | Is |
|---|---|
| `LICENSE` | the `LICENSE` of the repository |
| `NOTICE-PROJECT.md` | the `NOTICE.md` of the repository (the project-wide attributions and licence texts) |
| `NOTICE.md` | the notice of the crate itself, where it has one (and the notices next to the code they cover, in its subdirectories) |

For `xamlx`, whose notice is at `external/XamlX/NOTICE.md`, above the package directory, `NOTICE.md` of the package is a link to it. The package of `ferroui-native` also holds `native/NOTICE.md`, the notice of the native library.

The crates of the components link the files of their component instead of the repository's `LICENSE`:

| Crates | `LICENSE` | Also in the package |
|---|---|---|
| `ferroribbon-core`, `ferroribbon`, `ferroribbon-platform` | `components/FerroRibbon/LICENSE` (MIT) | `NOTICE-COMPONENT.md`, a link to `components/FerroRibbon/NOTICE.md` (the attributions of the Ribbon), beside the `NOTICE.md` of each crate; `ferroribbon` holds `LICENSE-APACHE-2.0.md`, `ferroribbon-platform` the ICU and .NET licences it names |
| `ferroboard-core`, `ferroboard-core-ferro`, `ferroboard-controls` | `components/FerroBoard/LICENSE` (Apache-2.0) | `NOTICE`, a link to `components/FerroBoard/NOTICE` (section 4 (d) of the Apache licence; `crates.py check` requires it of an Apache-2.0 crate), beside the `NOTICE.md` of the crate where it has one |

The links are needed for packaging only. A checkout without symbolic links (Git for Windows without the permission to create them) builds and tests as before; packages are assembled on Linux and macOS.

`crates.py check` fails for a published crate without the two links.

## 6. What a package holds

A published crate is built from its package: the files of its own directory, minus what `exclude` leaves out. Three crates read files of other directories, one package was too large, and two crates could not be ordered. What changed:

| Crate | Problem | Change |
|---|---|---|
| `ferroui-skia` | 32 MB of test fonts and images under `test_assets/` (the package was 33 MB) | `exclude = ["test_assets/"]`. Only the tests read them (`#[cfg(test)]` modules); the render backends' tests in other crates that reach them by a relative path are tests too. The package is 234 KiB. |
| `ferroui-base` | 1.2 MB of test fonts under `test_assets/` | `exclude = ["test_assets/"]`, for the same reason: only `#[cfg(test)]` code embeds them. The `testing` features of the base library and the controls, which other crates enable for their own tests, read no file. |
| `ferroui-native` | The build script compiled `../../native/FerroUI.Native` | `src/FerroUI.Native/native` is a symbolic link to that directory; the build script reads through it (and falls back to the path in the repository where the link is not a directory), and the package holds the native sources, the headers, the patches and the notice of the native library. |
| `ferroui-remote-protocol` | `#[path = "../FerroUI.Base/input/key.rs"]`: the two key enumerations are compiled from the sources of the base library | Copies under `src/FerroUI.Remote.Protocol/input/`, and a test (`the_key_enumerations_are_the_files_of_the_base_library`) that fails when a copy differs from its original. Not symbolic links: this crate is built on every platform, including checkouts without them. |
| `ferroui-themes-simple` | The build script embedded `../FerroUI.Themes.Fluent/Strings/InvariantResources.xaml` | The document is a file of the crate, `Strings/InvariantResources.xaml`, written by the converter from the same upstream document (`scripts/sync-simple-theme.sh`, whose `--check` keeps it current). |
| `ferroui-fonts-inter` | Development dependency cycle with `ferroui-skia` | Section 1.3. |

The other build scripts stay inside their package: the type model export (`ferroui-build-scan`) and the markup compiler (`ferroui-build`) read the sources and documents of the crate that is being built from `CARGO_MANIFEST_DIR`, and the models of its dependencies from the paths Cargo hands over (`DEP_<CRATE>_XAML_XAMLMETA`). The Skia build script compiles one file of its own directory for the browser target.

The tests are in the packages (their sources are small) but are not built from them: `cargo package` builds the library of a package, and the test suites are run from the repository. No `include_bytes!` or `include_str!` outside test code names an excluded file; the dry run proves it by building every package.

### 6.1 Native build requirements

What someone who depends on the published crates needs, beside Rust 1.89:

- **Skia** (`ferroui-skia`, through `skia-safe`): its build downloads a prebuilt Skia for the target and feature set, or builds Skia from source when there is none (which needs Python, a C++ toolchain, network access and a long time). The feature sets FerroUI asks for have prebuilt binaries on macOS (Graphite on Metal) and for the browser (Ganesh on WebGL). Nothing of Skia is in the package.
- **HarfBuzz** (`ferroui-harfbuzz`, through `harfbuzz-sys` with its bundled sources): built from source, needs a C++ compiler.
- **The macOS platform** (`ferroui-native`): the build script generates the interop bindings from `frn.idl` and compiles the Objective-C++ library with the system compiler; the Xcode command line tools are needed. Everything it compiles is in the package.
- **The browser platform** (`ferroui-browser`): Rust 1.93 or later, the `wasm32-unknown-emscripten` target, Emscripten, and the `wasm-bindgen` command-line tool at the exact version the workspace pins (`docs/porting/browser-platform.md`). The script module of the host page (`webapp/`) is in the package; the scripts that assemble a site (`scripts/build-browser.sh`) are in the repository and not in any package, which is a known limitation of the preview.

## 7. docs.rs

docs.rs builds the documentation of every published version on a Linux host without network access. **The first preview on docs.rs** (`https://docs.rs/crate/<crate>/0.1.0-preview.1/status.json`, read on 2026-10-15): 36 of the 37 crates built, the Skia backend, the desktop entry point, the browser platform and the facade among them; `ferroui-ios` failed. The six placeholders of section 2.2 had no code then, so the facade, Wayland, Vulkan, the framebuffer platform, WinUI and the VNC server are first documented with the second preview. What was expected before the first publish:

| Crates | Expectation |
|---|---|
| The crates without native dependencies (the base library, controls, markup, themes, dialogs, build crates, protocol, designer support, `ferroui-metal`, `ferroui-opengl`, `ferroui-microcom`, `xamlx`, `microcom-codegen`) | Build. The build scripts of the themes compile their markup, which takes a few minutes and needs no network. |
| `ferroui-native` | `[package.metadata.docs.rs]` sets the macOS targets (the crate is empty elsewhere). On docs.rs the build script generates the bindings and skips the native library (`DOCS_RS`), since the host has no compiler for Objective-C++ against the macOS SDK and documentation links nothing. Expected to build. |
| `ferroui-vello` | Documented with the `hybrid` and `gpu` features for `aarch64-apple-darwin`, the target whose window they draw into. Its dependencies are Rust only. Expected to build. |
| `ferroui-harfbuzz`, `ferroui-headless` | Depend on the HarfBuzz build from source, which needs the C++ compiler of the docs.rs image and no network. Expected to build for the default Linux target. |
| `ferroui-skia`, `ferroui-desktop`, `ferroui-browser`, `ferroui` | Depend on the build of `skia-bindings` (the facade through its default feature `desktop`; `[package.metadata.docs.rs]` adds the features that need nothing beyond the host), which without network cannot download Skia. The Skia bindings are documented on docs.rs themselves, so their build has a way to do without the binaries there; whether it carries through to a dependent crate with the features FerroUI enables is not known. **May fail**; if it does, the remedy is a docs.rs feature set or target for these crates, in the next preview (for the facade: documentation without the feature `desktop`). `ferroui-browser` is documented for the Linux host, not for `wasm32-unknown-emscripten`, which docs.rs cannot build (no Emscripten). |

A failed documentation build does not affect the crate on crates.io: it shows as a failed badge in the README table. Open for the next preview: the documentation build of `ferroui-ios`.

## 8. Scripts and workflow

| File | What it does |
|---|---|
| `scripts/release/crates.py` | The set, the order, the checks, the version, the README table, and the question whether crates.io has a version (the sparse index; no token). |
| `scripts/release/vsix.py` | Verifies, records, replays, and publishes (`vsce` / `ovsx`) tested platform VSIX packages. |
| `scripts/release/sign_vsix_helpers.py` | Code-signs, optionally notarizes (macOS), and verifies bundled native VSIX helpers (`ferroui-xaml-lsp`, `ferroui-designer-preview`) on macOS and Windows. |
| `scripts/release/set-version.sh <version>` | Section 3. |
| `scripts/release/readme-crates-table.sh [--check]` | Regenerates the crate table of the README between its markers. |
| `scripts/release/nuget_packages.py` | The .NET 11 NuGet shim catalog (`FerroUI.DotNet.*`, `FerroUI.SkiaSharp.*`), version parity checks, version updates, and the README NuGet packages table. |
| `scripts/release/set-nuget-version.sh ...` | Atomically updates `bindings/native-platforms.json`, `bindings/dotnet/Directory.Build.props`, and `bindings/skia/Directory.Build.props` (section 8.5). |
| `scripts/release/readme-nuget-table.sh [--check]` | Regenerates the .NET 11 NuGet packages table of the README between its markers. |
| `scripts/native_build.py` | Builds, strips, and verifies per-RID native C ABI binaries across all 12 platforms and slim flavors. |
| `scripts/pack_nuget_suite.py` | Assembles granular per-RID, OS-group, Desktop, `runtime.json`, slim flavor, and managed bait-and-switch NuGet packages (FerroUI.DotNet + dual SkiaSharp v3 & v4) with `SHA256SUMS.txt` and `nuget-release-manifest.json`. |
| `scripts/push_nuget_suite.py` | Verifies SHA-256 digests and bottom-up `(id, version)` topological dependency order and pushes NuGet packages with transient retry support. |
| `scripts/release/publish.sh --dry-run` or `--publish` | The one list of what a release does, for the workflow and for a maintainer. |
| `.github/workflows/release.yml` | The crates.io, C ABI archive, and VS Code VSIX release workflow. |
| `.github/workflows/nuget.yml` | The multi-platform `.NET 11` NuGet and GitHub Release workflow for `FerroUI.DotNet.*` and `FerroUI.SkiaSharp.*` (section 8.5). |
| `.github/workflows/ci.yml`, job `packaging` | Keeps the crates publishable. |
| `scripts/perf/gate.py` | The performance gate, run on every platform before a release (section 8.4). |

### 8.1 The dry run

```sh
scripts/release/publish.sh --dry-run              # package every crate and build each from its package
scripts/release/publish.sh --dry-run --no-verify  # package only (what the continuous integration runs)
```

It runs `crates.py check` and the check of the README table, packages the published crates with `cargo package --workspace` (the unpublished ones excluded by the rule), builds each package unless `--no-verify` is given, and prints every package with its size and whether crates.io has that version. It fails for a package above 10 MiB. It needs Cargo 1.90 or later and publishes nothing; it does not read the token. `--allow-dirty` packages a working tree with changes that are not committed.

Use a fresh target directory when source changes between dry runs of the same version. Cargo can reuse an older unpacked dependency from the previous dry run's temporary local registry when the version and target directory are reused.

```sh
CARGO_TARGET_DIR="$(mktemp -d)" scripts/release/publish.sh --dry-run
```

### 8.2 The check of the continuous integration

The job `packaging` of `ci.yml` runs `publish.sh --dry-run --no-verify` on Linux for every pull request and push that changes more than documentation. It compiles nothing: it installs the toolchain, resolves the dependencies and assembles the package of every published crate (`python3 scripts/release/crates.py check` counts them: 138 for 0.6.0). Locally the script takes about half a minute with a warm registry cache, most of it the resolution of each package; on a runner it is the job "Packages of the published crates" of every CI run. It catches a crate without metadata, a dependency that is not pinned, a dependency of a published crate on an unpublished one, a dependency cycle, a package above the size limit, a missing notice and a stale README table. It does not catch a package that no longer builds (a build script that reaches outside its package again): that is the full dry run, which the release workflow runs, and which is worth running by hand after a change of a build script.

### 8.3 The release workflow

`release.yml` is started by hand (`workflow_dispatch`, with the `version` and `dry_run`, which is on by default) or by a pushed tag `v<version>`, which is a real release. The jobs of the crates:

**`verify`** (macOS, the platform every crate builds on with its real backend):

1. Checks out the commit and installs the toolchain (the same pinned action as the continuous integration).
2. Compares the tag or the input with the version of the workspace and fails if they differ. The workflow never sets a version: that is a commit.
3. Requires an entry for the version in `CHANGELOG.md`.
4. For a real release, requires a successful run of the CI workflow for the commit. This covers the browser jobs, which are not repeated here.
5. Runs the tests of the workspace (`cargo test --workspace --locked --no-fail-fast --lib --tests`, the command of the CI). They are run here and not taken from the CI because the macOS job of the CI runs for pull requests only, not for a push to main: the commit of a release has not necessarily been tested as it is.
6. Runs the full dry run: every crate is packaged and built from its package.

**`vscode-packages`** runs after `verify` for both a dry run and a real release. It calls the installed-package job in Visual designer at the release commit.

FerroUI Designer has its own version in `editors/vscode/package.json` and `package-lock.json`. Bump those together when publishing an extension update. VS Code uses the extension’s version for upgrades. The toolkit version still identifies the tag and release asset filenames.

1. Builds the workspace-host helpers and packages a VSIX on macOS ARM64, Linux x64 and ARM64, and Windows x64. Intel macOS (`macos-15-x64` -> `darwin-x64`) and Windows ARM64 (`windows-11-arm` -> `win32-arm64`) can also be dispatched individually in **Visual designer** (`installed-vsix=true`) and packaged with `package-platform.mjs --target <target>`.
2. On macOS and Windows release/candidate runs, `scripts/release/sign_vsix_helpers.py sign` signs `ferroui-xaml-lsp` and `ferroui-designer-preview` before VSIX packaging when signing secrets are configured (macOS Developer ID: `APPLE_DEVELOPER_CERTIFICATE_P12`, `APPLE_DEVELOPER_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, plus optional notarization via `APPLE_NOTARY_API_KEY_P8`/`APPLE_NOTARY_KEY_ID`/`APPLE_NOTARY_ISSUER_ID` or `APPLE_ID`/`APPLE_TEAM_ID`/`APPLE_APP_SPECIFIC_PASSWORD`; Windows Authenticode: `WINDOWS_SIGNING_CERT_PFX`, `WINDOWS_SIGNING_CERT_PASSWORD`, optional `WINDOWS_TIMESTAMP_URL`). When those secrets are not configured, signing logs a notice and is skipped.
3. Installs and smoke-tests each VSIX in the minimum supported and current stable versions of VS Code. Find the results in the corresponding host job.
4. Verifies bundled helper signatures inside the packaged `.vsix` (`scripts/release/sign_vsix_helpers.py verify-vsix`) when signing credentials are configured, then checks the extension identity, version, and target before recording it with `vsix.py record`. Its user guide opens at the same commit as the package. The workflow retains each passed package, checksum, and source record, which includes the toolkit version, extension version, target, commit, and checksum. The package is named `ferroui-designer-<version>-<target>.vsix`, where `<version>` is the FerroUI release version and `<target>` identifies the VS Code workspace host.

**`vscode-verify`** runs after `vscode-packages` on both dry runs and real releases. It downloads all four release VSIXs, verifies their provenance and checksums with `scripts/release/vsix.py verify`, and rehearses Marketplace / Open VSX publication with `scripts/release/vsix.py publish --dry-run` (uploading nothing).

For a VSIX-only release candidate, dispatch **Visual designer** on the branch with **Validate the four release VSIXs without publishing** enabled. This runs the same four installed-package jobs from that commit and retains their release evidence as workflow artifacts. [VS Code extension guide](designer/vscode/README.md)

**`publish`** runs on Linux in the `crates-io` environment after the checks for a real release pass.

1. Verifies that all four tested VSIXs and their checksums match the release commit. Checks the extension identity and version in both archive manifests against the checkout and verifies the tested workspace target. An existing tag for the requested version must identify that same commit.
2. Runs `publish.sh --publish --no-verify` with `CARGO_REGISTRY_TOKEN` taken from the repository secret into the environment of that one step. The token is never printed or passed on a command line. The `verify` job has already built every crate from its package.
3. Creates the GitHub release `v<version>` with generated notes if it does not exist. A preview is marked as a pre-release.
4. Attaches the patched Skia binding, the tested C ABI archives of `capi-binaries`, `capi-universal` and
   `capi-ios`, and the four tested VSIXs with their `.sha256` files.
5. Publishes the four verified VSIXs to the VS Code Marketplace (`vsce publish --packagePath`) and Open VSX (`ovsx publish`) via `scripts/release/vsix.py publish` using the `crates-io` environment secrets `VSCE_PAT` and `OVSX_PAT` (never printed or passed on the command line; preview versions automatically pass `--pre-release`, and `--skip-duplicate` allows safe retries). If either token is unset, that registry logs a notice and is skipped without blocking the crates.io / GitHub release.

**The C ABI** (docs/release-components.md, sections 1.2 to 1.7), after `verify`, on a dry run as on a release:

- **`capi-binaries`**, one job per target (macOS arm64 and x86_64, Linux x86_64 and aarch64, Windows x64 and arm64).
  It runs `scripts/release/capi_package.py --target <target>`, which builds the full and the by-use library with
  `dist` and writes the archive of the target: the header, the C++ and Osprey bindings, the API model, the
  libraries, the pkg-config and CMake files, the C samples, `LICENSE`, `NOTICE.md` and `THIRD-PARTY.md`. The archive
  and its SHA-256 are a workflow artifact.
- **`capi-test`**, one job per target:
  - unpacks the archive;
  - builds its samples with its CMake package config (and, on Linux, the hello world with its pkg-config files);
  - runs the C tests of the ABI against the dynamic and the static library;
  - shows the hello world for three seconds where there is a display.
- **`capi-universal`**, after `capi-binaries`, runs `capi_package.py --universal` with the two macOS archives: the
  universal macOS archive, whose dynamic library and static library with the type tables are each a `lipo` of the
  two, checked for both architectures. It has no library by use. `capi-test` tests it like the others, with its
  samples built for both architectures and the C tests of the ABI also run as x86_64.
- **`capi-ios`**, after `verify`, runs `capi_package.py --xcframework`: the static library with the type tables for
  `aarch64-apple-ios`, `aarch64-apple-ios-sim` and `x86_64-apple-ios`, built without the desktop platform, as
  `FerroUI.xcframework` in `ferroui-capi-<version>-apple-ios.zip`. The script checks the slices of the xcframework.
- **`capi-test-ios`** links the C tests of the ABI against each slice and runs them in an iOS simulator.
- **`capi-abi`** compares the header with the one of the last release that has it
  (`scripts/release/capi_abi_check.py`); a change other than an addition needs a raised `FERRO_ABI_VERSION`.

`publish` waits for `capi-test`, `capi-test-ios`, `capi-abi` and the installed VS Code package checks
(`vscode-packages`).

**Order and waiting.** The crates are published one at a time in the order of section 1.3 with `cargo publish -p <crate>`. Cargo waits after an upload until the index has the new version before it returns (since Cargo 1.66; the toolchain of the workflow is the current stable, and the dry run requires 1.90 anyway). Because that wait has a timeout, the script also asks the index itself before it goes on to the next crate.

**Running it again.** Before each crate the script asks the sparse index whether that version exists and skips the crate if it does. A release that stopped (a network error, the timeout of the job) is started again and continues where it stopped. If the index cannot be reached the script stops instead of guessing.

**Rate limits.** crates.io lets an account publish a small burst of new crates (five, at the time of writing) and then one new crate every ten minutes; new versions of existing crates have a far higher limit. The first release creates 26 new crates, so it takes about three and a half hours unless crates.io raises the limit for the account, which its team does on request (help@crates.io). The script waits and tries again when a publish is refused for this reason, and the job has a timeout of 350 minutes; if the job ends first, it is run again and continues. Later previews are not affected.

**If a crate cannot be published.** The crates before it in the order are on crates.io at that version and stay there. Fix the cause and run again if the fix does not change a crate that was already uploaded; otherwise yank the uploaded crates of that version (`cargo yank`, by the owner) and release the next preview number.

### 8.4 The platform benchmark gates

A release is made only after the performance gate (`scripts/perf/gate.py`; `docs/porting/desktop-performance.md`, sections 8.1 and 8.2) has passed on every supported platform, against the release before it. The continuous integration does not run it: it measures, and a measurement needs a machine that does nothing else. Whoever makes the release runs it, one platform after the other, and puts the table of each (`--markdown`) into the pull request of the release.

| Platform | Where | What runs |
|---|---|---|
| macOS | the machine of the release | every suite on the build that ships: `python3 scripts/perf/gate.py --profile dist --base <base> --copy-gate --markdown <file>` |
| Linux | a machine or a virtual machine with a display (`xvfb-run -a`) | every suite, the same command; with a copy of the sources, `--base-dir <copy of the base>` |
| Windows | a machine or a virtual machine, in the session of a signed-in user | every suite, the same command; with a copy of the sources, `--base-dir <copy of the base>` |
| Android | an emulator, or a device | the window suite: `--only window --window-device android` |
| iOS | a simulator | the window suite: `--only window --window-device ios` |
| Browser | headless Chrome | the browser suite on the site of the commit: `--only browser --browser-site <folder or address>`, with `--browser-base-site` when a site of the base exists; a folder is opened without the render thread, an address as it is given, so the published site of a module with threads is `<address>/?Threads=false` |

- **The base** is the tag of the release before, where the benchmark packages of the candidate build in it (`--copy-gate` copies them into the base, so that both sides run the same benchmark code). Where they do not, it is the first commit of `main` after that tag in which they build; the table then names it, and the release notes say what the comparison leaves out.
- **Passed** means the exit status 0 on each platform. A metric over its tolerance that is meant (a feature that costs what it gives) is named in the release notes with its numbers; one that is not meant is fixed first, and the fix comes with a test and, where a number can show it, with a line of the gate (as section 9.56 of the performance document did for the page switches of the browser).
- **One at a time.** A virtual machine, an emulator and a simulator are measured alone, with nothing else running on the machine below them, and a build never runs beside a measurement. The numbers of one platform are compared with its own base only.
- **A fix is measured wherever its code runs.** A change made for one platform of a rendering backend (WebGL in a browser, for instance) runs on the others of that backend as well (OpenGL on Android and Linux), and is measured there before it is merged: the first run of these gates found, on Android, what the fix for the page switches of the browser cost a still scene (section 9.56 of the performance document).
- **A platform that cannot be measured** (no machine for it at the time of the release) is named in the release notes as not measured. It is not left out silently.

### 8.4.1 Running the gates offline

Every side of a gate builds from sources and archives already on the machine. Nothing is downloaded during a gate: a missing archive or crate stops the platform, and the owner decides whether to fetch it.

- **Skia for the device targets (iOS simulator, Android, the browser).** The build script of `skia-bindings` takes the prebuilt archive `skia-binaries-<key>.tar.gz` of the target, where the key is the short hash of the binding, the target and the features (`b7f043e0b1e2a850e702-aarch64-linux-android-ganesh-gl-jpegd-jpege-pdf` for Android). Point `SKIA_BINARIES_URL` at a folder of those archives on the machine: `SKIA_BINARIES_URL='file:///<folder>/skia-binaries-{key}.tar.gz'`. The build script reads the file and unpacks it, and the output of the build (`build/skia-bindings-*/output`) says `FROM: file://...` and `DOWNLOAD AND INSTALL SUCCEEDED`.
  - An archive of an earlier build is in `build/skia-bindings-*/out/.cache/` of its target directory, or can be packed again from the unpacked `out/skia/` whose `key.txt` and `tag.txt` name the key: the archive holds one directory, `skia-binaries/`.
  - A file that is missing makes the build script fall back to a source build, which fetches Skia. So run the build of each side under a watchdog that stops it when a Skia source build or a fetch starts: a process of `git-sync-deps`, `gn`, `ninja` for Skia, `curl`, or a `git clone` or `git fetch`. The gate takes its cargo command from `FERROUI_CARGO`, so the watchdog can be that command: a cargo wrapper that sets `SKIA_BINARIES_URL` and `CARGO_NET_OFFLINE=true` and watches the build it runs.
  - The browser site of each side is built with `scripts/build-browser.sh control-catalog-browser --out <the target directory of that side>/site`. Use the Rust toolchain and the wasm-bindgen of the pins of `scripts/browser/setup.sh`, the emsdk activated, and the same archive folder.
- **Virtual machines (Linux, Windows).**
  - The two sides are copies made by `scripts/windows/vm-sync.sh <commit> <folder>` on the shared folder, the base from its tag.
  - The crates of both sides come from one vendored folder, made on the host from its own registry cache without the network: `cargo vendor --offline -s <the base>/Cargo.toml <shared folder>/vendor` in the candidate. The machine builds through a cargo wrapper, named by `FERROUI_CARGO`, that runs `cargo --config "source.crates-io.replace-with='vendored-sources'" --config "source.vendored-sources.directory='<the vendored folder>'" <arguments>`.
  - On Windows the wrapper is a Python script and not a `.cmd`: `cmd.exe` does not keep a working directory on the share (it falls back to `C:\Windows`), and `gate.py` splits `FERROUI_CARGO` as a shell would, so the path of the wrapper is written with forward slashes.
  - Skia comes from the archive of the machine's target through `SKIA_BINARIES_URL`, as above.
  - A dead proxy (`http_proxy` and `https_proxy` to `http://127.0.0.1:9`) and `GIT_ALLOW_PROTOCOL=file` in the environment of the gate make any fetch fail instead.
- **Skia Vulkan on Linux.** The window suite also runs with `FRAMES_RENDERING=vulkan`, the same sides and the same setup otherwise. First check that the machine has a Vulkan device, with `vulkaninfo --summary` under Xvfb: Mesa lavapipe (`llvmpipe`, a CPU device) counts, and then the gate checks the Vulkan path of the backend and not the speed of a GPU. Every scene log of both sides says `PERF rendering Vulkan`.
- **The Android emulator** keeps the two applications of an earlier gate. When they were signed with another key, `adb install` fails with `INSTALL_FAILED_UPDATE_INCOMPATIBLE`; uninstall `org.ferroui.framebenchmarks.base` and `.candidate` first.
- **A scene that draws no frame in its time on a loaded machine** (the wall scene of a virtual machine takes seconds to its first frame) stops the gate. It may be run again once; a second failure is a finding.

### 8.5 .NET 11 NuGet packages (`FerroUI.DotNet.*` and `FerroUI.SkiaSharp.*`)

The `.NET 11` packages of FerroUI.DotNet (a high-performance .NET UI framework) and dual-track SkiaSharp v3 (`3.119.4`) & v4 (`4.159.0` + Skia Graphite) ship to NuGet.org and GitHub Releases through `.github/workflows/nuget.yml` (documented in detail in [docs/dotnet-native-packaging.md](dotnet-native-packaging.md)).

- **Single source of truth for versions:** `bindings/native-platforms.json` (`dotnet_package_version`, `skia_package_version`, `skia_v4_package_version`), synchronized with `bindings/dotnet/Directory.Build.props` and `bindings/skia/Directory.Build.props` via:
  ```sh
  scripts/release/set-nuget-version.sh --suffix ferroui.2
  python3 scripts/release/nuget_packages.py check
  scripts/release/readme-nuget-table.sh --check
  ```
- **Zero PR CI runner cost:** `.github/workflows/nuget.yml` runs only on explicit `workflow_dispatch`, `workflow_call`, or a pushed tag `dotnet-v<dotnet_package_version>` (while the fast metadata and README table checks run in `ci.yml`'s `conventions` job).
- **Pipeline stages:**
  1. `verify`: checks tag alignment against `bindings/native-platforms.json`, runs `nuget_packages.py check`, `readme-nuget-table.sh --check`, and `scripts/test_native_packaging.py` before launching platform runners.
  2. `native-desktop` (6 runners: `linux-x64`, `linux-arm64`, `win-x64`, `win-arm64`, `osx-arm64`, `osx-x64`) and `native-mobile-browser` (6 targets: `android-arm64`, `android-arm`, `android-x64`, `ios-arm64`, `iossimulator-arm64`, `browser-wasm`) build and verify `full` and slim zero-Skia native flavors with `scripts/native_build.py`.
  3. `pack-nuget`: assembles all granular per-RID, OS-group, Desktop, `runtime.json`, slim flavor, and managed `.nupkg` packages (including `FerroUI.SkiaSharp` v3 & v4) with `scripts/pack_nuget_suite.py`, verifies `0` upstream `libSkiaSharp` leakage, runs `FerroUI.SkiaSharp.Tests` and `FerroUI.DotNet.Tests`, verifies SHA-256 checksums and bottom-up `(id, version)` topological DAG push order (`scripts/push_nuget_suite.py --dry-run`), and builds `ferroui-dotnet-nuget-<version>.tar.gz` + `.sha256`.
  4. `smoke-test-nuget`: restores, runs, and publishes zero-Rust-toolchain `.NET 11` consumer apps (both FerroUI.DotNet + SkiaSharp v3 and standalone SkiaSharp v4 + Graphite) across `linux-x64`, `linux-arm64`, `win-x64`, and `osx-arm64`.
  5. `publish-nuget` (gated by the `nuget` GitHub environment + `NUGET_API_KEY` secret): pushes every `.nupkg` in bottom-up dependency order with `--skip-duplicate` and transient 429/5xx retries, creates or updates GitHub Release `dotnet-v<dotnet_package_version>` (marking `*-*` prereleases), and uploads the release archive, `.sha256`, `SHA256SUMS.txt`, and `nuget-release-manifest.json`.

## 9. What "ready" means: the checklist of a release

Before the release:

- [ ] The CI is green on `main`, including a run of the macOS job on the merged state (dispatch the CI workflow by hand on `main`; it does not run for a push).
- [ ] The tracking pages are current: `docs/porting/CRITICAL-PATH.md` and the generated `docs/porting/TRACKING.md`.
- [ ] The README states the status honestly: what works on which platform, how each was verified (CI, a virtual machine, a simulator or an emulator) and what was not, that the Vello backend is experimental, and whether the release is a preview.
- [ ] `CHANGELOG.md` has the entry of the version, with what it contains and its known limitations, and the date.
- [ ] `scripts/release/set-version.sh <version>` was run if the version changed, and the installation section of the README names the version.
- [ ] `scripts/release/readme-crates-table.sh --check` passes.
- [ ] `python3 scripts/release/nuget_packages.py check` and `scripts/release/readme-nuget-table.sh --check` pass (and `scripts/release/set-nuget-version.sh` was run if shipping updated `.NET 11` NuGet shims).
- [ ] For a release that starts a minor version: the pull request sets the baseline of the API gate to the release, `python3 scripts/api-gate/set_baseline.py <version> --commit <the merge base of the release branch with main>`, which rewrites `BASELINE_VERSION`, `BASELINE_COMMIT` and their comment in `scripts/api-gate/semver_checks.py` (section 3.1).
- [ ] The release workflow was run with `dry_run` on for the commit, and passed.
- [ ] The platform benchmark gates of section 8.4 passed for the commit on macOS, Linux, Windows, Android, iOS and in the browser, and their tables are in the pull request of the release. Required: a release does not go out without them.
- [ ] For the first release only: the decisions of section 12 are made.

The release:

- [ ] Run the release workflow with `dry_run` off, or push the tag `v<version>` for the commit.
- [ ] For a `.NET 11` NuGet shim release: push the tag `dotnet-v<dotnet_package_version>` (or dispatch `.github/workflows/nuget.yml` with `platforms=all` and `publish=true`), and verify all packages on NuGet.org plus the `dotnet-v<dotnet_package_version>` GitHub Release assets (`ferroui-dotnet-nuget-<version>.tar.gz`, `.sha256`, `SHA256SUMS.txt`, `nuget-release-manifest.json`).
- [ ] Check that the GitHub release has the patched Skia binding, `skia-bindings-<binding version>-ferroui-<version>.tar.gz` and its `.sha256` (#622; the release workflow uploads them with `scripts/release/skia_bindings_archive.py`, and `docs/apps.md` says how an application uses them).
- [ ] Check that the GitHub release has `ferroui-designer-<version>-<target>.vsix` and `.vsix.sha256` for `darwin-arm64`, `linux-x64`, `linux-arm64`, and `win32-x64`.
- [ ] If `VSCE_PAT` / `OVSX_PAT` are configured in the `crates-io` environment, check that the VS Code Marketplace and Open VSX listings show the new extension version across all four targets.
- [ ] Check that crates.io lists every crate of section 1.1 at the version (the last lines of the job say how many were published and how many skipped).

After the release:

- [ ] At the first release only: remove the note between the `release-note` markers of the README ("Upcoming"), and the sentence of its status paragraph that says nothing has been published.
- [ ] Set the date of the entry in `CHANGELOG.md` and point its link at the tag.
- [ ] Look at the docs.rs badges of the README table after an hour (section 7) and note the failures for the next preview.
- [ ] After a release that starts a minor version: `python3 scripts/api-gate/set_baseline.py --check` says whether the baseline the pull request set is the commit of the tag; if it is not, `set_baseline.py <version>` sets the commit of the tag, in a pull request of its own (section 3.1).
- [ ] Set the next version (`scripts/release/set-version.sh 0.1.0-preview.<N+1>` after a preview, the first preview of the next minor version, such as `0.2.0-preview.1`, after a release), so that `main` never carries a version that is on crates.io with other contents.

## 10. A preview that turns out broken

Yank every crate of that version (the owner, with `cargo yank --version <version> <crate>` for each crate of section 1.1) and release the next preview. A yanked version stays downloadable for builds that have it in a lock file. Nothing is ever removed.

## 11. What is not done yet

The C ABI (with its prebuilt libraries and bindings) and Dock are not released yet; Ribbon and FerroBoard are crates
of the workspace (section 1.1) and are released with 0.7.0. The design of their release is
docs/release-components.md (#1578); each part moves into this document as it lands.

- Per-crate README files: every package carries the README of the repository.
- The site assembly scripts of the browser platform are not in a package (section 6.1).
- The documentation build of `ferroui-ios` on docs.rs fails (section 7); the crates that were placeholders in the first preview have not been built there yet.

None of these blocks a preview.

## 12. Decisions before the first release

Made by the owner on 2026-10-10, before the first preview was released (on 2026-10-15). They are kept as the record of that release; where a later preview changed the state, the item says so.

1. **Go**: yes. The first publish created 37 crates under the owner's account for good: the 31 crates with code and the six reserved names of section 2.2 (all six are real crates since, section 2.2).
2. **The names `xamlx` and `microcom-codegen`**: kept as they are.
3. **The bare name `ferroui`**: published as an empty placeholder; the facade of section 2.1 replaces it from the second preview on.
4. **The rate limit**: not raised; the first release takes as long as the limit of new crates makes it (section 8.3).
5. **The environment `crates-io`**: as the repository has it; required reviewers were not asked for.
6. **The token**: the repository secret `CARGO_REGISTRY_TOKEN`; trusted publishing can replace it now that the crates exist.
7. **The unfinished platforms**: all are in the first preview (Windows, Linux on X11 with the FreeDesktop services, iOS, Android), with their state in the changelog; Android with the note that its native library needs a nightly toolchain (since 2026-10-15 it builds with stable Rust: `docs/porting/android-platform.md`, section 5.1).
8. **The changelog entry**: `CHANGELOG.md`, the entry of `0.1.0-preview.1`.
