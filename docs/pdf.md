# PDF

`ferroui-controls-pdf` shows PDF documents. [PDFium](https://pdfium.googlesource.com/pdfium/) parses a
document and interprets its content streams; the control reads the resulting page objects and draws
them through the FerroUI drawing context. Every render backend therefore draws PDF pages the way it
draws the rest of the interface, on its GPU. PDFium's own rasterizer is used only as the reference
image of the pixel tests.

```xml
<PdfView Source="ferres://MyApp/Assets/manual.pdf" ZoomFactor="1.25" />
```

```rust
let view = PdfView::new();
view.load_from_bytes(std::fs::read("manual.pdf")?, None)?;
view.link_clicked(|args| {
    if let PdfLinkTarget::Uri(address) = &args.link.target {
        open_in_browser(address);
        args.set_handled(true);
    }
});
```

The control is validated against live PDFium archives across desktop and iOS simulator targets,
cross-backend pixel comparison (Skia raster and Vello CPU, hybrid, and GPU), and GPU page texture
benchmarks (sections 4.1, 8, and 9).

## 1. Crates

| Crate | What it is |
|-------|------------|
| `ferroui-pdfium-sys` (`src/FerroUI.Pdfium.Sys`) | Hand-written declarations of the parts of PDFium's C API the control uses, and of FerroUI's read-only PDFium getters. Its build script links a static PDFium built by FerroUI's CI. |
| `ferroui-controls-pdf` (`src/FerroUI.Controls.Pdf`) | `PdfView`, `PdfPagesPresenter`, `PdfDocument`, `PdfPage`, `PdfLink`, `PdfBookmark`, `PdfMetadata`, `PdfSearchOptions`, `PdfSearchMatch`, `PdfTextSelection`, `PdfViewAutomationPeer`, the conversion of page objects to drawing commands, and the control themes. |

Neither crate is part of the facade. An application that does not use the control links neither,
and hello world does not change.

## 2. Names

WinUI and WPF have no PDF control. The PDF API of the Windows platform, `Windows.Data.Pdf`, has
`PdfDocument` and `PdfPage` and renders a page into a bitmap. The control keeps those two names for
its document types and is called `PdfView`, after the views of other platforms (Android's
`PdfRenderer` with a view, PDFKit's `PDFView`); `PdfPagesPresenter` follows the presenter naming of
the XAML controls (`ItemsPresenter`, `ScrollContentPresenter`).

| Member | Kind | What it does |
|--------|------|--------------|
| `Source` | property (`Option<String>`) | A `ferres://` asset, local file path, or async `WebResourceLoader` URI; setting it opens the document. |
| `ZoomFactor` | property (`f64`, 0.1 to 10) | 1 shows a page at its size (a point is 1/72 inch). `Ctrl/Cmd` + wheel and `Ctrl/Cmd` + `+`/`-`/`0` change it. |
| `PageSpacing` | property (`f64`) | The space around and between pages. |
| `PageBackground`, `PageBorderBrush` | properties | The paper under a page (white by default) and its one-pixel border. |
| `IsPageCacheEnabled` | property (`bool`, `true`) | Whether heavy pages are drawn from GPU textures (section 4.1). |
| `page_cache_budget`, `set_page_cache_budget` | methods | The bytes the page textures may take (`DEFAULT_PAGE_CACHE_BUDGET`, 128 MiB). |
| `vertical_offset`, `scroll_to_vertical_offset` | methods | The scroll offset of the pages. |
| `set_document`, `document`, `load_from_bytes`, `error` | methods | A `PdfDocument` opened in code, and why the last one failed (`PdfError`). |
| `page_count`, `current_page_index`, `scroll_to_page`, `fit_width`, `fit_page` | methods | Navigation and viewport-fit zoom (`Home`/`End` jump to first/last page). |
| `metadata`, `bookmarks` | methods | `/Info` metadata (`PdfMetadata`) and cycle-guarded outline tree (`Vec<PdfBookmark>`). |
| `search`, `search_matches`, `active_search_match_index`, `next_search_match`, `previous_search_match`, `clear_search` | methods | Full-document search with yellow/orange highlight overlays over both vector pages and GPU textures. |
| `text_selection`, `selected_text`, `select_text`, `clear_selection`, `copy_selected_text` | methods | Pointer drag text selection, programmatic selection, and clipboard copy (`Ctrl/Cmd+C`, `Escape` clears). |
| `link_clicked` | event | A click on a link; the view follows links to its own pages unless a handler handled the click, and never opens an address. |

`PdfDocument::load_from_bytes` and `load_from_file` open a document (with an optional password),
`page_count`, `page_size` (points, rotation applied), `page_label`, `metadata`, `bookmarks`,
`search`, and `get_page` describe and query it, and `PdfPage` exposes `links`, `label`,
`extract_text`, `extract_text_range`, `text_rects`, `char_index_at`, and `search` in points from
the page's top-left corner. `PdfViewAutomationPeer` exposes `AutomationControlType::Document`, the
document title, and the current page position (`Page N of M`) to screen readers and UI automation.

## 3. From page objects to drawing commands

A page's objects are read once, when the page is first shown, and become a scene of drawing
commands (`convert.rs`, `scene.rs`):

| PDF | Drawing context |
|-----|-----------------|
| Paths (`f`, `f*`, `S`, `B`) | A stream geometry with its fill rule; a solid brush; a pen with the width, caps, joins and dashes. A zero width is a hairline of about one pixel. |
| Text | The glyph outlines PDFium positions (embedded, standard and substituted fonts alike), one geometry per text object, filled and/or stroked by the render mode. |
| Images | A bitmap through the bitmap pipeline, with the image's soft mask as its alpha. A stencil mask is the fill colour with the mask as alpha. Stencil masks and small pixel-art/pattern images (`<= 32 x 32`) use nearest-neighbor sampling (`BitmapInterpolationMode::None`) to match PDFium's sharp edges. One bitmap per decoded image for the whole document (section 4.2). |
| Axial and radial shadings, shading patterns | Linear and radial gradient brushes whose stops are the shading's function sampled at 64 points, restricted to the shading's extent when it does not extend. |
| Form XObjects | Groups with the form's matrix. |
| Clip paths (`W`, `W*`, text render modes 4 to 7) | Geometry clips, with their fill rule; consecutive objects with the same clip share it. |
| Blend modes, the constant alpha of a group | Compositing layers. |
| Soft masks | The content in an isolated layer, and the mask drawn into it with `DestinationIn`; a luminosity mask goes through the luminance-to-alpha effect on its backdrop colour. |
| Annotations | Their normal appearance streams, placed in their rectangles; hidden ones and pop-ups are left out. |

What the public API of PDFium does not return comes from FerroUI's read-only patch
(`external/pdfium/README.md`): blend modes, alpha, soft masks, shadings, positioned glyphs and their
outlines, the fill rule and the text of clip paths, image masks, and annotation appearances parsed
without changing the document.

Not represented yet, and drawn in a simpler way (the scene lists them as approximations):
function-based and mesh shadings (types 1 and 4 to 7) are filled with their background or first
colour; tiling patterns with their first colour; a pattern stroke with the shading's first colour;
the transfer function of a soft mask is taken as the identity; a radial shading whose start circle
has a radius is drawn with its stops moved outward by the ratio of the radii, which is exact for
concentric circles. These are the next items of the conversion, each with its pixel test.

Text is drawn from glyph outlines. A later step draws text of embedded TrueType and OpenType fonts as
glyph runs of the font program (`FPDFFont_GetFontData` and the glyph indices the patch returns), for
the glyph caches of the backends.

## 4. Layout, virtualization and caching

`PdfView`'s template is a `ScrollViewer` around a `PdfPagesPresenter`. The presenter lays the pages
out in a centred column from their sizes alone (no page is loaded for that) and gives a
`PdfPageVisual` only to the pages within the effective viewport and one viewport above and below;
visuals that scroll out are pooled and reused.

A page's scene is built by the document when a visual is given the page (in layout, never while
rendering) and the document keeps the scenes of the twelve most recently shown pages. A page visual
records its scene into its composition content when it renders; the compositor keeps that content
until the visual is invalidated, so scrolling records nothing and a zoom records each visible page
once, at its new size, from vector commands.

### 4.1 GPU page textures

A page whose scene has many drawing commands (at least 128, groups and mask content counted) is
drawn from GPU textures instead (#1757, `page_cache.rs`):

- **Rendering:** the page is cut into tiles: one tile for a page of at most 4096 device pixels on
  each side, tiles of 2048 device pixels for a larger one, and only the tiles within the viewport
  and one viewport around it on every side exist. Each tile is a visual that draws its part of the
  page's scene and has a `BitmapCache`: the compositor renders it once into an off-screen render
  target of the render backend (`create_offscreen_render_target`, a texture of the GPU on every GPU
  backend, at the scaling of the window) and draws that texture in every later frame. The page
  visual under the tiles draws the paper and the border and takes the clicks on links.
- **Scroll:** scrolling moves the tiles; no frame replays the page's commands.
- **Zoom:** a change of the zoom while pages are drawn from textures begins a gesture: each tile
  keeps the texture of the former zoom and is scaled by its render transform. When the zoom has not
  changed for 200 ms, the pages are drawn again at the new zoom; the tiles of the former zoom leave
  the tree and the compositor releases their render targets, which the backend frees once the GPU
  no longer reads them. A zoom within a quarter of a percent of the drawn one keeps the textures.
- **Budget:** the textures are counted in bytes (four a pixel) by a `FrameBudget` of the media frame
  contracts (`ferroui_base::rendering::composition::frames`); its default is the byte limit of the
  media frames, 128 MiB (`DEFAULT_PAGE_CACHE_BUDGET`, `PdfView::set_page_cache_budget`). The pages
  get their tiles nearest to the viewport first; a nearer page takes the textures of a farther one
  (the least recently used of pages as far); a page whose tiles do not all fit is drawn from its
  commands, never from a raster made on the CPU. Pages that leave the realized range give their
  textures back.
- **Choice:** a page with fewer commands is drawn from them, which costs less than a texture's
  memory; `IsPageCacheEnabled="False"` draws every page from its commands. The threshold is set
  from the gate benchmark below.

The textures are the backend's own render targets, so no handle crosses graphics APIs and the
importers of the media stack (docs/media/README.md) are not involved; of the media frame contracts
the cache uses the budget and its reservations.

**Benchmark:** the frame benchmarks have four scenes of 30 heavy pages (`testing::heavy_pages`: a
map of 2,400 polygons, a drawing of 3,000 hairlines and 240 labels, and a scanned page with a layer
of invisible text), built with their feature `pdf`: `pdf-scroll` scrolls 30 pixels a frame and
`pdf-zoom` zooms from 0.75 to 2 and back with rests, both from textures, and `pdf-scroll-vector` and
`pdf-zoom-vector` do the same from the pages' commands. The gate runs them in its window suite
when they are named:

```sh
FERROUI_PDFIUM_DIR=<unpacked PDFium> python3 scripts/perf/gate.py --only window \
    --window-scenes pdf-scroll,pdf-scroll-vector,pdf-zoom,pdf-zoom-vector
```

The cache stays on by default only where `pdf-scroll` and `pdf-zoom` are faster than their
`-vector` twins on the backends measured (Skia with Graphite/Ganesh on Metal, Ganesh GL and Vulkan,
and ProGPU / Vello).

Measured on Apple M3 Pro (macOS, release `frame-benchmarks --features pdf,progpu-rust`, 30 heavy pages):

| Backend | `pdf-scroll` (cached) | `pdf-scroll-vector` | `pdf-zoom` (cached) | `pdf-zoom-vector` |
|---------|-----------------------|---------------------|---------------------|-------------------|
| ProGPU Rust Metal | 64.7 fps | 37.8 fps (1.71x faster cached) | 67.8 fps | 15.8 fps (4.29x faster cached) |
| Skia Metal (Ganesh) | 64.9 fps | 63.0 fps (display vsync) | 53–65 fps during zoom-in (2.2 fps during 2.0x settle redraw) | 6–39 fps (3.8 fps median) |

Search and text-selection highlight overlays (`PdfPageOverlay`, `z_index = 2`, non-hit-testable) are
instantiated only on pages that have active search matches or a text selection, keeping zero extra
visuals or composition overhead during normal scrolling and zooming.
### 4.2 Images

The images of a document become bitmaps once per decoded image (#1758, `image_cache.rs`). The
bitmap pipeline of each render backend uploads a bitmap to its GPU when it is first drawn and
draws that texture for as long as the bitmap lives, so one bitmap means one upload:

- **Key:** what PDFium decoded: the image's pixels and format, its soft mask, and the fill colour of
  a stencil mask, as a 128-bit hash with the size. PDFium's public API names no object number for
  an image object, so the key is the decoded content: every placement of one image XObject, on any
  page, and identical images of different objects share a bitmap.
- **Cache:** the document keeps its images by key, counted in bytes (four a pixel) by a
  `FrameBudget` of the media frame contracts, with the byte limit of the media frames (128 MiB). A
  new image that does not fit makes room by dropping the least recently used ones; an image larger
  than the budget is drawn and not kept. A scene that draws a dropped image keeps its bitmap: the
  cache only stops handing it out. The images outlive the scene cache, so a page shown again after
  its scene was dropped draws its images from the bitmaps it had.
- **Soft masks and stencil masks** keep their composition: the mask is the bitmap's alpha, and the
  colour of a stencil mask is part of its key.

Decoding stays with PDFium. Platform decoders that produce GPU surfaces could decode some filters
instead, and the surface would be imported through the media importers without a copy on the CPU:

| Filter | Platform decoder | Surface | Importer |
|--------|------------------|---------|----------|
| `DCTDecode` (JPEG) | ImageIO (Apple) | IOSurface-backed `CVPixelBuffer` | ferroui-media-apple, ferroui-media-metal |
| `DCTDecode` | WIC with a D3D11 device (Windows) | D3D11 texture | ferroui-media-windows |
| `DCTDecode` | `MediaCodec` image output (Android) | `AHardwareBuffer` | none yet (no backend imports one) |
| `JPXDecode` (JPEG 2000) | ImageIO (Apple) | IOSurface-backed `CVPixelBuffer` | ferroui-media-apple, ferroui-media-metal |
| `JPXDecode` | none on Windows, Linux, Android | | |

None is adopted: a platform decoder is used only after its effect on the time to open a document
and on its memory is measured on the PDF corpus and is better than PDFium's. Such a decoder
needs the encoded data and the filter of an image object (`FPDFImageObj_GetImageDataRaw`,
`FPDFImageObj_GetImageFilter`) and the decode parameters that change pixels (the colour space,
`/Decode`, the soft mask) in its key.

## 5. Future enhancements

The core viewing, navigation, text extraction/selection/copy, search with highlight overlays,
outlines/bookmarks, `/Info` metadata, page labels, fit-to-width/fit-to-page, keyboard shortcuts, and
document automation peer are shipped in `0.7.0`. Items intentionally deferred beyond this release:

- Page thumbnail strip helper control (applications can render small previews or page numbers via
  `PdfDocument` / `PdfPage`).
- Interactive form editing (widgets are drawn from their normal appearance streams, not edited) and
  JavaScript (PDFium is built without V8 and XFA).
- Building a page's scene off the UI thread (PDFium is single-threaded; a worker thread with its
  own document is the design to measure).
- Prefetch textures for pages outside the realized range: a page that scrolls out gives its textures
  back and is drawn again when it returns.

## 6. PDFium

PDFium is built by `.github/workflows/pdfium.yml` from the commit in `external/pdfium/REVISION`
with the read-only patch, without V8 and without XFA, as one static library per target, and
published as files of a GitHub release of this repository. No prebuilt PDFium of another source is
used. `external/pdfium/README.md` describes the patch, the build and the targets.

`ferroui-pdfium-sys`'s build script takes the library from:

| Variable | Meaning |
|----------|---------|
| `FERROUI_PDFIUM_DIR` | An unpacked archive (a folder with `lib/`, `include/` and `pdfium.link`). |
| `FERROUI_PDFIUM_ARCHIVE` | An archive on disk, checked against the SHA-256 in `pdfium-archives.txt` and unpacked. |
| `FERROUI_PDFIUM_DOWNLOAD=1` | The archive of the target from the release named in `pdfium-archives.txt` (or below `FERROUI_PDFIUM_URL`), downloaded with `curl` and checked against its SHA-256. Never when Cargo is offline. |
| `FERROUI_PDFIUM_REQUIRED=1` | Fail the build when none of the above gives a library. |

Without a library the crates build, the functions are stubs, and opening a document fails with
`PdfError::NotLinked`; the ControlCatalog page says so.

## 7. Themes and markup

The control theme is a document of the crate for each theme of FerroUI
(`ferres://FerroUI.Controls.Pdf/Themes/<Theme>/<Theme>.xaml`) and a class (`PdfViewFluentTheme`,
`PdfViewSimpleTheme`, `PdfViewWinUITheme`, `PdfViewMacOSTheme`, `PdfViewMaterialTheme`). The types are
in the default XML namespace (`tests/FerroUI.Controls.Pdf.DefaultNamespace.Tests`). The ControlCatalog
has a PdfView page with the generated documents of the tests.

## 8. Validation

Validated across live-linked and unlinked (stub) builds:

- **Unit, FFI, and XAML namespace tests:** `ferroui-pdfium-sys`, `ferroui-controls-pdf` (42 tests
  covering layout virtualization, GPU page texture cache budgeting/eviction/zoom gestures, image
  deduplication, metadata, nested bookmarks, page labels, text extraction, character hit-testing,
  search, selection, overlay creation, `fit_width`/`fit_page`, and `PdfViewAutomationPeer`),
  `ferroui-controls-pdf-default-namespace-tests`, and `ferroui-capi-controls-extra --features pdf`
  all pass with both live PDFium (`FERROUI_PDFIUM_REQUIRED=1`) and stub mode
  (`FERROUI_PDFIUM_DOWNLOAD=0`).
- **iOS & iOS Simulator linking (#2299):** `scripts/pdfium/build.py` enables PDFium's Apple FXGE
  platform sources (`apple/fx_apple_{impl,platform}.cpp`, `apple/fx_quartz_device.cpp`) for
  `is_apple` (iOS and macOS alike) and enforces `verify_apple_library_symbols` on every Apple static
  library. The rebuilt `aarch64-apple-ios` and `aarch64-apple-ios-sim` archives (`pdfium.yml` run
  `51442764235`) link `control-catalog-ios` cleanly on `aarch64-apple-ios-sim`, guarded in CI by
  `.github/workflows/ios.yml` (`FERROUI_PDFIUM_REQUIRED=1`).
- **Cross-backend pixel comparison (section 9):** All 18 generated corpus documents (60 pages across
  Skia raster, Vello CPU, Vello hybrid, and Vello GPU — 240 rendered pages) pass with zero failures
  and zero approximations. Key measured worst-case pixel diffs across all 4 backends:
  - `paths`, `strokes`, `clips`, `alpha-and-groups`, `soft-mask-alpha`, `soft-mask-luminosity`,
    `rotated`, `annotations`, `many-pages` (all 40 pages): **0.00% – 0.02%**
  - `axial-shadings`, `radial-shadings`, `shading-patterns`, `forms`: **0.00% – 0.39%**
  - `images` (soft mask, gray, 1-bit stencil mask, skewed; nearest-neighbor on masks/small images):
    **0.73% – 0.75%** (within default 3.0% bound)
  - `outlined-document` (metadata, bookmarks, labels, multi-line text): **1.69% – 1.84%**
  - `text` / `text-clip`: **2.11% – 2.60%** / **0.00% – 0.03%**
  - `blend-modes` (all 16 PDF blend modes): **3.45%** (0.00% interior diff; perimeter half-pixel AA
    against AGG pixel-snapping, within documented 4.0% bound)

## 9. Test corpus and pixel comparison

### 9.1 The harness

`tests/FerroUI.Controls.Pdf.Comparison` (`ferroui-controls-pdf-comparison`, not published) draws every
page of the corpus twice at 1.5 pixels a point: with PDFium's rasterizer (`FPDF_RenderPageBitmap`,
with annotations, on white), the reference, and with the control's scene through the drawing context
of each backend of the backend harness (`tests/FerroUI.RenderBackends.Comparison`: Skia's render
target path and every built mode of Vello, CPU, hybrid and GPU). The pixels are compared as that
harness compares backends: the share of pixels of which a channel differs by more than 32 of 255.
A page passes within 3 % by default; the documents that need more are listed in `BOUNDS` with the
reason (glyph edges of hinted against unhinted text, image filtering of tiny images scaled up).
Bounds are only raised with a reason and lowered as the conversion improves.

```sh
FERROUI_PDFIUM_DIR=<unpacked archive> \
FERROUI_PDF_COMPARISON_OUT=<folder for images and report.md> \
cargo test -p ferroui-controls-pdf-comparison --features backends
```

Without the feature `backends` the crate builds no render backend (it is part of the workspace's
tests) and checks the harness and PDFium's rasters of the generated documents. With
`FERROUI_PDF_COMPARISON_OUT` it writes both images of every page as PPM files and the table as
`report.md`, with the approximations the conversion made on each page.

The comparison runs in the validation phase, on the validation machine and in the platform VMs,
not on every pull request: it needs the PDFium archives and builds the render backends. On-screen
GPU paths (Metal, Direct3D, Vulkan, WebGPU) are validated with the ControlCatalog page on each
platform; the harness covers the render-target paths.

### 9.2 Corpus

The generated corpus (`ferroui_controls_pdf::testing::corpus()`) is written in code and downloads
nothing. One document a feature: paths, strokes, clips, axial and radial shadings, shading patterns,
the sixteen blend modes, alpha and transparency groups, alpha and luminosity soft masks, images
(soft mask, gray, stencil, skewed), text of the standard fonts in three render modes, a text clip,
nested forms, rotated pages, annotations and links, and a forty-page document.

Real documents are compared from a folder named by `FERROUI_PDF_CORPUS` (every `.pdf` below it).
Nothing is fetched without the owner's agreement; the proposed external corpus, to fetch once into
a folder outside the repository:

| Source | What it covers | License |
|--------|----------------|---------|
| PDFium's `testing/resources` (the pinned revision) | PDFium's own regression documents: fonts, shadings, transparency, annotations | BSD 3-Clause |
| pdf.js `test/pdfs` (the files in the repository, not the linked ones) | Real-world rendering regressions: broken fonts, Type 3, CID, mesh shadings, blend modes | Apache 2.0 |
| The Ghent Workgroup output suite (GWG 5.0) | Print-production transparency, overprint, blend modes, soft masks, spot colours | Its own terms, to check before use |
| The PDF Association's `pdf-differences` | Constructs that renderers handle differently | Apache 2.0 |
| A few large public documents (a manual of several hundred pages, a scanned book, a map) | Virtualization, image-heavy and vector-heavy pages, memory | Per document |

Each external document joins the report without a bound at first; once a document's numbers are
understood it gets a bound like the generated ones.

