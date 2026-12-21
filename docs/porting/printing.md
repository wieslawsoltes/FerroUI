# Printing

Plan of the printing program (meta epic #1879): one print contract like the storage provider,
native print dialogs and spoolers on every platform, a managed cross-platform version, and the
document model, preview and output behind them. Scheduled after the native OS integration program
(#1815, docs/porting/native-os-integration.md), or earlier in free slots.

## 1. How other UI frameworks print

| Framework | Document model | Dialog | Output | Notes |
|---|---|---|---|---|
| WPF | `DocumentPaginator`, `FlowDocument`, `FixedDocument`; `PrintDialog.PrintVisual` for one visual | `PrintDialog` (system) | XPS through `XpsDocumentWriter`, `PrintQueue`, `PrintTicket` and `PrintCapabilities` (System.Printing) | Vector all the way; capabilities and tickets are an XML schema (https://learn.microsoft.com/en-us/dotnet/desktop/wpf/documents/printing-overview) |
| WinUI / UWP | `PrintDocument` with `Paginate`, `GetPreviewPage` and `AddPages` events; pages are XAML elements | the system print UI through `PrintManager` (`IPrintManagerInterop` for a desktop window) | the system's XPS pipeline; options through `PrintTaskOptions` | Preview pages are rendered by the app on request (https://learn.microsoft.com/en-us/windows/apps/develop/printing/print-from-your-app) |
| Windows Forms | `PrintDocument` with a `PrintPage` event drawing with GDI+ | `PrintDialog`, `PageSetupDialog`, `PrintPreviewDialog`/`PrintPreviewControl` | GDI print DC | Preview is drawn by the framework |
| Qt | `QPrinter` is a paint device: the app paints pages with `QPainter`; `QTextDocument::print` paginates text | `QPrintDialog`: native on Windows and macOS, Qt-drawn on Linux (CUPS); `QPageSetupDialog`, `QPrintPreviewDialog` | native print DC, CUPS, `QPdfWriter` for PDF | A managed dialog plus direct CUPS access on Linux is the model for FerroUI's managed version (https://doc.qt.io/qt-6/printing.html) |
| GTK | `GtkPrintOperation` with `begin-print`, `paginate` and `draw-page` signals; pages drawn with cairo | GTK's own dialog on Linux, the native one on Windows, the Print portal in a sandbox | cairo PDF, PostScript or the print context | `export-filename` prints to PDF (https://docs.gtk.org/gtk4/class.PrintOperation.html) |
| Java | `PrinterJob` with `Printable`/`Pageable`; `PageFormat` | native or Java-drawn dialog; `javax.print` services and attributes | Java2D print graphics | Attribute sets for media, copies, sides (https://docs.oracle.com/javase/tutorial/2d/printing/index.html) |
| Chromium-based shells | the page's DOM with `@page` CSS | the browser's print preview | PDF (`printToPDF`) | Print preview is the engine's own |

Common pattern: a paginated document object with page events, a print dialog that edits a ticket against the printer's capabilities, preview pages rendered by the app, vector output where possible, and print to PDF everywhere.

## 2. Rules

- **One contract, like storage:** apps print through `TopLevel.PrintProvider` (`IPrintProvider`), as they open files through `TopLevel.StorageProvider`. Each platform implements it with its native print dialog and spooler; `ManagedPrintProvider` is the cross-platform version (FerroUI-drawn dialogs, direct spooling, print to PDF) and the fallback, chosen with `UseManagedSystemDialogs` as for the file pickers.
- **Default:** the platform's print dialog and spooler where the platform has one; the managed provider elsewhere.
- **Option:** `UseManagedSystemDialogs` selects the managed provider everywhere it can print.
- **Rendering:** pages are FerroUI visuals. Raster output is rendered by the active GPU backend offscreen at the printer's resolution; vector output (PDF, XPS) is written from the recorded drawing commands, with no rasterization. On-screen rendering never moves to the CPU.
- **API:** .NET-shaped names (WinUI `PrintManager`/`PrintDocument`, WPF `PrintDialog`/`PrintTicket`/`PrintCapabilities`/`DocumentPaginator` where they fit), idiomatic Rust types, usable in XAML without an xmlns prefix.
- **Hello world:** size and start-up unchanged: printing is created on first use and lives in its own crate where it is large.
- **Divergence:** recorded in docs/porting/DEVIATIONS.md and the plan, docs/porting/printing.md.
- **Work:** parallel parts that do not overlap; builds and device checks one at a time; draft pull requests, CI limited until validation (checks only at the top of a stack).

## 3. Epics and issues, in order

### 3.1 Printing core: print provider, document model and page output (#1880)

Printing needs one contract the platforms implement and one document model apps write against, whatever the dialog and spooler underneath. This epic is that core: the `IPrintProvider` service of a top level, the print ticket and capabilities, the document and pagination model, the page renderer (GPU raster and vector), PDF output and the print preview control.

1. #1881 Printing core: IPrintProvider on TopLevel, PrintTicket, PrintCapabilities and print jobs
1. #1882 Printing core: PrintDocument, DocumentPaginator, PrintVisual and rich text pagination
1. #1883 Printing core: page rendering on the GPU and vector page recording
1. #1884 Printing core: PDF output (print to PDF) from recorded pages
1. #1885 Printing core: the PrintPreview control and print to image

### 3.2 Native print dialogs and spoolers on every platform (#1886)

Users expect the platform's own print dialog: their printers, presets, preview and AirPrint, Mopria or IPP Everywhere discovery. Each platform has a documented way for an app to give it pages.

1. #1887 Windows: the system print dialog through PrintManager, XPS spooling and Direct2D print control
1. #1888 macOS: NSPrintOperation, NSPrintPanel and NSPageLayout
1. #1889 iOS and iPadOS: UIPrintInteractionController and UIPrintPageRenderer
1. #1890 Android: PrintManager and PrintDocumentAdapter
1. #1891 Linux: the Print portal, with CUPS outside a sandbox
1. #1892 Browser: window.print with a print-only page document

### 3.3 Managed cross-platform printing (#1893)

A FerroUI-drawn print path that looks the same on every desktop, works where a native dialog is missing (Linux without the portal, kiosk and embedded systems), and lets apps print without a dialog. It mirrors `ManagedStorageProvider` for file pickers and the approach of toolkits that draw their own print dialog over CUPS.

1. #1894 Managed print and page setup dialogs drawn by FerroUI
1. #1895 Managed spooling on Windows: printers, capabilities and XPS or PDF jobs
1. #1896 Managed spooling on macOS and Linux: CUPS and IPP Everywhere
1. #1897 Silent printing, saved tickets and print to file on every platform

### 3.4 Printing catalog, samples, docs and validation (#1898)

Printing is only done when it is shown, documented and checked on every platform with real and virtual printers.

1. #1899 Printing: catalog page, sample report app and the printing guide
1. #1900 Printing: validation matrix and golden page tests

## 4. Platform summary

| Platform | Native dialog and spooler | Managed spooling | Output |
|---|---|---|---|
| Windows | system print UI (`PrintManager` for a desktop window), classic dialogs as fallback | spooler APIs, print ticket provider | XPS (Direct2D print control on the Direct2D backend), PDF |
| macOS | `NSPrintOperation`, `NSPrintPanel`, `NSPageLayout` | CUPS over IPP | vector pages in the print context, PDF |
| iOS / iPadOS | `UIPrintInteractionController` (AirPrint) | - | PDF |
| Android | `PrintManager` with a `PrintDocumentAdapter` | - | PDF |
| Linux | Print portal | CUPS and IPP Everywhere over IPP | PDF, PWG raster |
| Browser | `window.print()` with a print-only page document | - | SVG or PNG pages, PDF download |

### 4.1 Turning on the platform's print dialogs

Every native print provider follows one pattern. It lives in the platform crate whose window it
serves, behind that crate's opt-in feature `printing`, and it is the optional feature
`dyn IPrintProvider` of the crate's top level implementation (`try_get_feature`), created when
`TopLevelPrintExtensions::print_provider` first asks for it. `ferroui-printing` itself has no
dependency on a platform crate or a platform API, except the managed spoolers it owns (the Windows
spooler of 5.7 and IPP to CUPS of #1896), which are the managed provider's.

| Platform | Feature | Provider |
|---|---|---|
| Windows | `ferroui-win32/printing` | `Win32PrintProvider`: the system print UI, `PrintDlgEx`, `PageSetupDlg` (5.8) |
| macOS | `ferroui-native/printing` | `MacPrintProvider`: `NSPrintOperation`, `NSPrintPanel`, `NSPageLayout` |
| Linux (X11, Wayland) | `ferroui-x11/printing`, `ferroui-wayland/printing` | `PortalPrintProvider` of `ferroui-freedesktop` (its feature `printing`, which the window crates turn on): the print portal (5.9) |
| iOS and iPadOS | `ferroui-ios/printing` | `IosPrintProvider`: `UIPrintInteractionController` |
| Android | `ferroui-android/printing` | `AndroidPrintProvider`: `PrintManager` |
| Browser | `ferroui-browser/printing` | `BrowserPrintProvider`: `window.print()` |

An application gets the native dialogs by turning on `printing` of its platform crate beside its
dependency on `ferroui-printing`; a desktop application turns on `printing` of `ferroui-desktop`,
which forwards it to the platform crates it uses. Without the feature `ferroui-printing` uses the
`ManagedPrintProvider` (its FerroUI-drawn dialogs and, where it has one, its managed spooler), and
the application links none of the platform's print code. `use_managed_print_provider` and the
managed system dialogs choose the managed provider even with the feature on.

## 5. Implementation

The core lives in `ferroui-printing` (`src/FerroUI.Printing`). Nothing of the framework depends on
it: hello world links none of printing, and the print provider of a top level is created on first
use.

### 5.1 Print provider, tickets and jobs (#1881)

- `IPrintProvider` has the members of the design: `can_print`, `can_show_print_dialog`,
  `can_show_page_setup`, `get_printers_async`, `get_capabilities_async`,
  `show_print_dialog_async` (resolves to `PrintSettings`, a printer and a ticket, or `None` when
  canceled), `show_page_setup_async` and `print_async`, with the futures of the storage provider
  (`LocalBoxFuture`).
- `TopLevel.PrintProvider` is the extension `TopLevelPrintExtensions::print_provider`, because
  `ferroui-controls` must not depend on the crate. The provider is, in order: the one of the
  `IPrintProviderFactory` in the locator; the `ManagedPrintProvider` when the application chose the
  managed system dialogs; the platform's (the optional feature `dyn IPrintProvider` of the top
  level's platform implementation, what the native dialogs of #1887 to #1892 register); the
  `ManagedPrintProvider`. It is kept per top level (a thread-local table held weakly by the top
  level's side, since the top level has no field for it).
- `UseManagedSystemDialogs` reaches printing through a marker:
  `use_managed_system_dialogs` of `ferroui-dialogs` binds
  `ferroui_controls::platform::ManagedSystemDialogsPreference` in the locator, and the print
  provider follows it. `PrintingAppBuilderExtensions::use_managed_print_provider` chooses the
  managed provider without the managed file dialogs, `use_print_provider_factory` any factory.
- `PrintTicket` has WPF's settings as public fields, in DIPs (96 per inch): `page_media_size`
  (`PageMediaSize`, a `PageMediaSizeName` of the ISO A, B and C series, JIS B and the North
  American sizes, with its PWG self-describing name for IPP and CUPS, or a custom size),
  `page_orientation`, `page_margins`, `copy_count`, `collation`, `duplexing`, `output_color`,
  `page_resolution`, `page_ranges` (1-based, parsed from and formatted to `1-3, 5, 8-`),
  `page_scaling` and `pages_per_sheet`. It computes the page size in the orientation of the
  content, the printable area, the pixel size at its resolution, the selected pages and the
  output order of collated and uncollated copies.
- `PrintCapabilities::validate` is WPF's `MergeAndValidatePrintTicket`: each setting the printer
  cannot do becomes the nearest it can, the margins are at least the unprintable border (turned
  with the orientation), and the result lists what changed. `PrintCapabilities::pdf()` describes
  print to PDF.
- `PrintJob` is a handle with the name, the `IPrintDocumentSource`, the settings, progress and
  completion events and cancellation. `spool_pages` is the page loop of every provider: it
  paginates, gives the pages of the page ranges with their numbers, reports progress after each
  and stops at a cancellation. A job completes once (`Submitted`, `Canceled`, `Abandoned` or
  `Failed`, WinUI's `PrintTaskCompletion`).
- `ManagedPrintProvider` has one printer, `PrinterInfo::save_as_pdf()`: it validates the ticket
  against the PDF capabilities, asks for the file with the save picker of the top level's storage
  provider (or takes `PrintSettings::output_file`) and writes the PDF (#1884). Its dialogs come
  with #1894; until then `show_print_dialog_async` and `show_page_setup_async` fail as unsupported.

### 5.2 Document model (#1882)

- `PrintDocument` is WinUI's: `paginate`, `get_preview_page` and `add_pages` events (Rust handlers
  that return a `Subscription`), `set_preview_page_count` with `PreviewPageCountType`,
  `set_preview_page`, `add_page`, `add_pages_complete` and `invalidate_preview` (which raises
  `preview_invalidated` for previews). `document_source()` is its `IPrintDocumentSource`. It is a
  class of the default XML namespace (`<PrintDocument>`, no prefix; `register_types`,
  `rust_paths.rs`, and the type model exported by the build script with `links =
  "ferroui_printing_xaml"`). The handlers run synchronously; WinUI's deferrals have no
  counterpart. The pages added in `AddPages` are laid out one at a time as the job prints them
  and leave their root afterwards, so the same control can be added again.
- `DocumentPaginator` is WPF's (`is_page_count_valid`, `page_count`, `page_size`,
  `set_page_size`, `get_page` with 0-based numbers, `compute_page_count`) with `&self` members,
  and `DocumentPage` (visual, size, content box). `PaginatorDocumentSource` prints one: the page
  size of the paginator is the printable area of the ticket, and the pages are placed inside the
  margins.
- Pages are laid out off screen in a `PrintPageRoot`: a decorator that is a logical and visual
  root with its own layout manager and a presentation source that renders nothing. Its styling
  parent is the application's global styles (`IGlobalStyles`), so the controls of a page get the
  application's styles, control themes and resources; its theme variant is the light one unless
  `set_theme_variant` changes it. A control that is shown in a window (it has another parent) is
  printed as it is laid out there, through `PrintVisualPresenter`.
- `PrintVisual` is WPF's `PrintVisual` as a paginator: `ScaleToFit`, `ShrinkToFit`, `ActualSize`
  or `Tile { scale }` (pages left to right, then top to bottom). The visual is drawn where it is
  with the immediate renderer (`PrintVisualPresenter`), never moved; a control in no tree is laid
  out at its own size first.
- `RichTextPaginator` flows the text of a `RichTextBlock` across pages: the block is the body of
  the first page, each further page has a `RichTextBlockOverflow` linked to the body before,
  until the text ends. Pages are laid out on demand; pagination stops (and `is_truncated` says
  so) at a page that fits nothing, at `MAX_RICH_TEXT_PAGES`, at an empty page size or for a
  block shown elsewhere.
- `PrintPageTemplate` composes a header and a footer around the body of each page (a dock
  panel); the decorations are made again with the final page count once pagination ends, and
  `PrintPageTemplate::page_numbers()` is the common "Page 3 of 12" footer.

### 5.3 Page rendering and recording (#1883)

- `record_page(page, ticket)` draws a page with the immediate renderer into `PageRecorder`, a
  drawing context core that keeps every call as backend-neutral commands (`RecordedPage`): a tree
  of `PageGroup`s for the pushed states (transform, clip path, opacity, opacity mask), and
  `Fill`, `Stroke`, `Glyphs` and `Image` commands. Rectangles, rounded rectangles, ellipses and
  lines become Bezier paths; geometries give their path data (`IGeometryImpl::try_get_path_data`);
  brushes are resolved for the shape they paint (solid colors and linear and radial gradients,
  with the brush opacity in their colors); text runs keep their typeface, size, origin, glyph
  ids, positions and the characters of each cluster (for ToUnicode maps); images keep their
  pixels as RGBA. The page is clipped to its content rectangle and placed there, scaled by the
  ticket's page scaling (`page_content_transform`). Nothing is rasterized.
- What cannot be kept as vectors is listed once per page in `RecordedPage::unsupported` and left
  out of the vector output: effects, custom drawing operations, 3D scenes, box shadows, tile
  brushes, conic gradients (their first color), brush transforms, geometries of a backend without
  path data and images whose pixels cannot be read.
- `PageRasterizer::render_page` renders a page at the ticket's resolution in bands
  (`plan_bands`): a band is at most `RasterLimits::max_texture_size` pixels a side (8192 by
  default, lowered to the backend's `max_offscreen_render_target_pixel_size`) and
  `max_band_bytes` (64 MB by default); one band target exists at a time, and each band is read
  back once and handed to a sink (`PageBand`, with `to_rgb` for raster printers). A letter page
  at 600 DPI is three bands; an A3 landscape page at 1200 DPI is 21 bands of at most 64 MB.
- The bands are drawn on the GPU only. The rasterizer makes a backend context for a graphics
  device (`create_backend_context`) and draws each band into one of its offscreen render
  targets (`create_offscreen_render_target`), the targets the compositor snapshots visuals into,
  then reads the band back from the target's snapshot. The device is the one given
  (`with_graphics`), the one the compositor of a top level renders with (`for_top_level`,
  through `Compositor::platform_graphics`), or the one the platform registers
  (`Arc<dyn IPlatformGraphics>` in the locator). The backends draw these targets on the device of
  the context (Skia's Graphite or Ganesh surfaces, Vello's wgpu textures), in the mode they draw
  windows in.
- Nothing is drawn on the CPU: without a graphics device (a headless host) a raster page fails
  with `PrintError::NoGpuDevice`, and a backend that cannot read its targets back fails it with
  `PrintError::NotSupported`. The render target bitmaps of the backends, which Skia and Vello
  draw in memory, are not used. Targets that take PDF get the vector output (5.4), which needs no
  rasterization; the managed provider prints that way.
- Base change: `Compositor::platform_graphics()` (`src/FerroUI.Base/rendering/composition/compositor.rs`)
  gives the graphics device a compositor was created with, so that off-screen work renders on
  the GPU of a window whose platform does not register its device in the locator.
- Backend change: the Skia geometries now give their path data (`try_get_path_data` in
  `src/Skia/FerroUI.Skia/geometry_impl.rs`), as the Vello, Direct2D, Quartz and ProGPU ones
  already did; a conic becomes the cubic that approximates it. It is behind the feature
  `printing` of `ferroui-skia`, off by default, because the method sits in the vtable of every
  Skia geometry: on by default it would link into every application that draws a geometry
  (+2,648 bytes in hello world). The `printing` features of `ferroui` and `ferroui-desktop` turn
  it on; an application that names `ferroui-printing` on its own turns on `ferroui-skia/printing`
  as well, or the geometries of its pages are left out of the vector output (listed in
  `RecordedPage::unsupported`).

### 5.4 PDF output (#1884)

- `PdfDocumentWriter` (and `write_pdf_document`) writes recorded pages as PDF 1.7: one shared
  resource dictionary, compressed streams (FlateDecode), a cross-reference table and no dates,
  so the same document gives the same bytes. A DIP is three quarters of a point; each page
  starts with the transform from DIPs at the top left to PDF's points at the bottom left.
- Paths are PDF paths (quadratic curves as cubics) filled with their fill rule or stroked with
  the pen's width, caps, joins, miter limit and dashes. Colors are DeviceRGB, or DeviceGray when
  the ticket asks for grayscale or monochrome output; alpha is a graphics state. Linear and
  radial gradients are axial and radial shadings with stitching functions, painted inside the
  shape (an elliptical radius through a scale). A group below full opacity is a transparency
  group (a form XObject). Images are image XObjects with a soft mask for their alpha.
- Text uses CID-keyed Type0 fonts (Identity-H) embedded from the tables FerroUI loaded for the
  typeface (`IFontMemory::try_get_table`, the face itself also in a collection; the font data
  of `try_get_stream` with the face chosen by glyph count and family name otherwise): a
  TrueType subset (`FontFile2`, glyph ids kept, the outlines of the glyphs used and their
  components, every other glyph empty) or the CFF outlines of an OpenType font whole
  (`FontFile3`). Widths come from `hmtx`; the ToUnicode map gives each glyph the characters of
  its cluster, so the text can be selected, searched and extracted. Simulated bold is a stroke
  of the glyphs, simulated oblique a slant of the text matrix. A font without outlines PDF can
  embed (CFF2, bitmap glyphs) is written invisible (text rendering mode 3), so the text can
  still be found.
- What the writer approximates is listed with the items the recordings left out
  (`PdfDocumentWriter::unsupported`): gradient strokes and text (their first color), gradients
  whose stops differ in alpha (their mean alpha) or that reflect or repeat (padded), gradient
  opacity masks, perspective transforms. A PDF has one page per sheet:
  `PrintCapabilities::pdf()` offers one page per sheet.
- `ManagedPrintProvider` prints to PDF: each page is recorded as it is produced and written at
  once, and the file is written through the storage provider (`write_with_async`).
  `print_to_pdf(document, ticket, title)` gives the bytes without a dialog or a file.
- Tagged structure from the automation tree and JPEG pass-through are not done: the recordings
  keep pixels, not the encoded data of images.

### 5.5 Print preview and print to image (#1885)

- `PrintPreview` (a templated control of the default XML namespace) shows a `PrintDocument`
  (`Document`) or any `IPrintDocumentSource` (`set_document_source`) with a ticket
  (`set_print_ticket`): `Layout` (`SinglePage`, `TwoPages`, `Grid` of `GridColumns` by
  `GridRows`), `ZoomMode` (`FitPage`, `FitWidth`, `Percent` with `Zoom`), `CurrentPage`,
  `ShowThumbnails`, `PageSpacing` and `PageTextFormat`; the read-only `PageCount`, `PageText`,
  `CanGoToPreviousPage` and `CanGoToNextPage`; `first_page`, `previous_page`, `next_page`,
  `last_page`, `go_to_page`, `zoom_in` and `zoom_out`.
- The document is paginated again when the ticket changes or a `PrintDocument` invalidates its
  preview. An intermediate page count grows as the next pages are asked for.
- The pages are the document's own page roots, laid out once and kept until the next
  pagination, and drawn by `PrintPreviewPage` (paper, edge and the page at the preview's scale)
  with the window's renderer at screen resolution, on the GPU where the window renders on it.
  Only the pages shown are laid out; a thumbnail lays its page out when it is first measured.
- Template parts, all optional: `PART_PagesPanel` (a `UniformGrid` gets the columns and rows of
  the layout), `PART_ScrollViewer` (the view the zoom fits), `PART_Thumbnails` (a panel of
  thumbnail buttons) and the buttons `PART_FirstPageButton`, `PART_PreviousPageButton`,
  `PART_NextPageButton`, `PART_LastPageButton`, `PART_ZoomInButton`, `PART_ZoomOutButton`,
  `PART_FitPageButton` and `PART_FitWidthButton`.
- Control themes for the Fluent, Simple and WinUI themes, compiled by the build script of the
  crate (`ferres://FerroUI.Printing/Themes/<Theme>/<Theme>.xaml`, or `PrintPreviewFluentTheme`,
  `PrintPreviewSimpleTheme` and `PrintPreviewWinUITheme` in code). They are not part of the base
  themes: an application that uses the control includes the styles for its theme.
- `render_page_image(page, ticket, dpi)`, `PageRasterizer::render_page_image` and
  `PrintPreview::render_page_image(number, dpi)` print a page to an image on the GPU: one
  offscreen target of the backend context for the graphics device (of the preview's window, or
  the platform's), the page painted white with its content on it, read back into a `Bitmap`
  that `Bitmap::save` writes as PNG or JPEG. Without a device they fail with
  `PrintError::NoGpuDevice`; an image larger than one target fails as not supported (bands are
  for that).
- The catalog page and the benchmark of scrolling a 200-page preview are part of #1899.

### 5.6 Managed print and page setup dialogs (#1894)

- `ManagedPrintDialog` is the print dialog FerroUI draws, and, over a page setup model, the page
  setup dialog. It edits a `PrintDialogModel`: the printers with their capabilities, the chosen
  printer, and a ticket made valid for that printer after every change (a new printer, copies
  beyond its largest count, margins inside its unprintable border). The options are the common
  ones of the platforms' dialogs: printer, copies and collation, pages (all, the current page,
  a custom range such as `1-3, 5`, checked against the page count), orientation, paper size,
  two-sided printing, color, scaling, pages per sheet and margins, each offered only as the
  printer can do it. A `PrintPreview` beside them shows the document with the edited ticket.
- The options are made of the theme's own controls (combo boxes, numeric fields, a check box, a
  text box), each named for screen readers by its label; the frame (title, the options column,
  the preview, the error line and the Print and Cancel buttons, the default and cancel buttons
  of the dialog) is a control theme of the crate for the Fluent, Simple and WinUI themes.
- The strings are resources (`MANAGED_PRINT_DIALOG_STRINGS`, keys `StringManagedPrintDialog*`)
  with the English texts in the theme documents of the crate, as the managed file chooser's;
  an application translates the dialogs by defining the keys in its resources.
- `ManagedPrintProvider` shows the dialogs: `show_print_dialog_async` (with
  `PrintDialogOptions::document` for the preview) and `show_page_setup_async`, in a window owned
  by the top level, or in a popup over the content of a top level that has no windows (mobile,
  the browser), as the managed file chooser is shown. Closing the dialog cancels it.

### 5.7 Managed spooling on Windows (#1895)

- `IPrintSpooler` is the spooler of the managed provider: printers, capabilities and jobs.
  `ManagedPrintProvider` offers print to PDF and the printers of the platform's spooler (the
  spooler's default printer is the default), validates a ticket against the printer's
  capabilities and hands the job to the spooler; `ManagedPrintProvider::with_spooler` takes
  another one.
- On Windows the spooler lists the printers of the print spooler (`EnumPrintersW`, level 2:
  name, driver, port, comment, location, status bits; the default from `GetDefaultPrinterW`)
  and reads their capabilities with `DeviceCapabilitiesW` (papers and their sizes, landscape,
  duplex, color, copies, collation, resolutions) and the information context of the device
  (`GetDeviceCaps`: the unprintable border).
- A job is sent as an XPS document through the XPS print path (`StartDocPrinterW` with the
  `XPS_PASS` data type, `WritePrinter`), which XPS and version 4 drivers take, Microsoft Print to
  PDF and the XPS Document Writer among them; the ticket is the document's job print ticket in
  the Print Schema (`to_print_schema`). A driver that does not take XPS gets the pages through a
  printer device context: the ticket as a `DEVMODE` merged by the driver
  (`DocumentPropertiesW`), and each page drawn on the GPU in bands at the printer's resolution
  (`PageRasterizer`) and sent with `StretchDIBits`, between `StartPage` and `EndPage`. A
  canceled or failed job is aborted (`AbortPrinter`, `AbortDoc`). Progress is the job's, page by
  page.
- `XpsDocumentWriter` (`write_xps_document`) writes recorded pages as XPS: fixed pages in DIPs,
  canvases for groups (render transform, clip, opacity), paths with solid, linear and radial
  gradient brushes and the pen's caps, joins and dashes, `Glyphs` with the embedded font (the
  TrueType subset of the PDF writer, or the CFF outlines) and the characters when each glyph
  stands for one, simulated bold and italic as style simulations, images as PNG parts (written
  by the crate's own PNG and ZIP writers on `flate2`), and the job's print ticket. The output is
  deterministic.
- The mappings (paper ids, status bits, `DEVMODE` fields, the capabilities of a device report,
  the unprintable border) are kept apart from the calls and tested on every host.

### 5.8 Managed spooling on macOS and Linux (#1896)

- The spooler of macOS and Linux speaks IPP (RFC 8010 and 8011) to the local CUPS server: over
  its Unix socket (`/run/cups/cups.sock`, `/var/run/cups/cups.sock`, `/private/var/run/cupsd`)
  where there is one, else to `localhost:631`; and directly to a printer whose URI is not the
  local server's. `CUPS-Get-Default` and `CUPS-Get-Printers` list the printers (driverless IPP
  Everywhere printers are queues of CUPS), `Get-Printer-Attributes` gives their capabilities,
  `Print-Job` sends a job.
- The tree has no HTTP client, so the crate has a minimal HTTP/1.1 client of its own on the
  standard library (`ipp/http.rs`): one `POST` of `application/ipp` per connection with
  `Connection: close`, answers read by their length, their chunks or to the end of the
  connection, `100 Continue` skipped, a status other than 200 an error, a timeout of 60
  seconds. It has no TLS: `ipps` printers are reached through the local CUPS server, which
  speaks TLS to them.
- Printer attributes map to `PrinterInfo` (the `ipp` URI as its id, `printer-info` as its name,
  location, make and model, state and reasons) and to `PrintCapabilities`: PWG media names
  (standard and custom sizes, custom media when the printer has a `custom_min_` size), sides,
  color modes (`monochrome` is grayscale, `bi-level` black and white), orientations, the copies
  range, resolutions (dots per centimetre converted), collated and uncollated copies, pages per
  sheet (`number-up`) and the smallest margins. A ticket maps to job attributes: copies, media
  (named in portrait: the pages carry their orientation, which the server turns onto the media),
  sides, color mode, collation, resolution and `number-up`; a keyword the printer does not list is
  left to its default.
- A job is PDF from the writer of the crate where the printer takes PDF (CUPS does for every
  queue), else PWG raster (PWG 5102.4): each page drawn on the GPU in bands at a resolution of
  the printer and written with the crate's own encoder (page headers, line repeats, runs of
  repeated and literal pixels; sRGB or sGray). A printer that takes neither fails the job.
- Tests run on every host: messages with collections, the HTTP client, the attribute mappings,
  PWG raster; on macOS and Linux the spooler against a local server that answers as CUPS does,
  printing PDF and PWG raster.

### 5.9 Silent printing, saved tickets and print to file (#1897)

- A job prints without a dialog through `IPrintProvider::print_async`: the managed provider
  prints on the printer of the settings, found by its identifier or by the name a dialog shows
  (`PrintSettings::for_printer_named`, any case), else on the default printer (the spooler's, or
  print to PDF), with the ticket made valid for that printer. Platforms whose system UI must
  choose the printer (iOS, Android, the browser) print with their dialog (#1889, #1890, #1892);
  their file printers work without one.
- `PrintTicket::to_print_schema` and `PrintTicket::from_print_schema` save and load a ticket in
  the Print Schema of Windows (the XML of WPF's `PrintTicket`): the standard features
  (`PageMediaSize` with its keyword or dimensions in microns, `PageOrientation`,
  `JobCopiesAllDocuments` or `DocumentCopiesAllPages`, `DocumentCollate`,
  `JobDuplexAllDocumentsContiguously` or `DocumentDuplex`, `PageOutputColor`, `PageResolution`)
  and FerroUI's own settings as parameters of its namespace (margins, pages per sheet, scaling,
  page ranges), which other readers ignore. The reader takes any prefixes, skips the features it
  has no setting for and keeps their defaults. `PrintSettings::to_print_schema` adds the printer
  (`ferroui:PrinterId`, `ferroui:PrinterName`).
- The file printers work on every platform, saving through the storage provider: Save as PDF,
  Save as XPS (`PrinterInfo::save_as_xps`) and Save as images (`PrinterInfo::save_as_png`, a PNG
  image of each page drawn on the GPU, in a folder picked with the folder picker or given as
  `PrintSettings::output_folder`). `print_to_file(document, ticket, format, rasterizer)` gives the
  bytes of PDF, XPS or PNG pages without a dialog or a file; `page_png` draws one page.

### 5.10 Catalog pages, the report sample and the guide (#1899)

- The control catalog has two pages in the section Window & Platform. **Printing**
  (`Pages/PrintingPage.xaml`) prints three documents: a card of the page through `PrintVisual`
  (scaled to fit, drawn where it is laid out), the sales report of the sample across pages, and
  rich text across pages with `RichTextPaginator` and page numbers. The provider of the platform
  (`TopLevel.PrintProvider`) and the managed provider stand side by side, each with what it can do
  and its printers, Print and Page setup; Save as PDF prints with the managed provider. A
  `PrintPreview` shows the chosen document with the current ticket. **PrintPreview**
  (`Pages/PrintPreviewDemoPage.xaml`; the class is not named `PrintPreviewPage`, the part of the
  preview) shows the report with the zoom modes, the layouts, four papers and the thumbnails.
- The catalog includes the styles of the crate with the guidance controls' styles of each theme
  (`PrintingWinUI`, `PrintingFluent` in `App.xaml`, `PrintingSimple` in `ClassicThemes.xaml`) and
  registers the crate's types.
- `samples/PrintReport` (`print-report`) is a reporting application: a table of 120 sales laid out
  by its own `DocumentPaginator` (`ReportPaginator`), which measures the body the page template
  leaves, puts as many rows on each page as it takes under the repeated column headers, ends with
  a totals row, and composes each page with a header (title and period above a rule) and "Page n
  of m". The window has the preview and Print, Page setup and Save as PDF. The catalog uses the
  library without its desktop entry point (feature `desktop`, on by default).
- The guide is docs/printing.md: the contract, the document model and pagination, tickets,
  providers, output, the preview, silent printing and print to file, and the platforms.

### 5.11 Validation matrix and golden page tests (#1900)

- Golden page tests (`tests/golden_tests.rs` of the crate): three reference documents (a card
  through `PrintVisual` scaled to fit A5, rich text across small pages with page numbers, and a
  `PrintDocument` of two landscape table pages added in `AddPages`) are paginated as a job
  paginates them, recorded, and compared with their recordings in `tests/golden/` as text: every
  group with its transform, clip and opacity, every fill and stroke with its brush and path, every
  text run with its font, size, origin and characters, every image, with numbers rounded to
  hundredths. The text is laid out with the deterministic text harness, so the files are the same
  on every host. A missing file is written and the test fails until it is reviewed and committed;
  `FERROUI_PRINTING_GOLDEN=update` writes every file again after a deliberate change of the output.
- PDF text extraction: the same documents are printed to PDF and their text is read back through
  the ToUnicode maps, page by page: the card's title; every word of the rich text exactly once,
  in order, with "Page n of m" on each page; the rows of each table page in order.
- GPU rasterization (`printing_tests.rs` of `ferroui-render-backends-comparison`, macOS): a page
  of controls (text, bars, a rounded frame) is drawn by `PageRasterizer` on an offscreen Metal
  device with the Skia backend (Graphite) at 192 dpi and compared with the same page drawn by the
  reference, the Skia raster backend into a render target bitmap: the page has ink, and the share
  of pixels beyond the tolerance stays under the bound of the test. The raster bitmap is the
  reference only; the rasterizer draws on the GPU. A machine without a Metal device prints
  `skipped: no Metal device`. The graphics devices of the other platforms are checked by hand with
  print to image (section 6).

## 6. Validation matrix

The checks a release runs before printing is called done on a platform. Automated rows run in
the tests of the workspace; the others are run by hand on the machines named in the plan of the
platform work (the macOS host, the Windows and Ubuntu virtual machines, the iOS simulator, the
Android emulator, a desktop browser). Each cell is the result of the last run with its date; a
cell without one has not been run.

| Check | How | Expected | macOS | Windows | Linux | iOS | Android | Browser |
|---|---|---|---|---|---|---|---|---|
| Unit tests | `cargo test -p ferroui-printing`, `cargo test -p print-report` | All pass | | | | | | |
| Golden recordings | `golden_tests.rs` (part of the unit tests) | Identical files on every host | | | | | | |
| PDF text extraction | `golden_tests.rs` | Every word once, in order | | | | | | |
| GPU raster against the reference | `cargo test -p ferroui-render-backends-comparison printing` | Under the bound; skipped without a device | | - | - | - | - | - |
| Print to image on the GPU | Catalog, Printing page, managed provider, Save as images | One PNG a page, sharp at the printer's resolution; `NoGpuDevice` on a host without a device | | | | | | |
| No CPU rasterization | Run with no graphics device (headless) | Raster jobs fail with `NoGpuDevice`; PDF and XPS print | | | | - | - | - |
| PDF output | Save as PDF from the catalog and `print-report`; open in the system viewer, a second viewer and a browser; `qpdf --check`; `pdftotext` | Opens everywhere, vector content, fonts embedded, text searchable and copyable | | | | | | |
| XPS output | Save as XPS; open in the XPS Viewer | Opens, fonts embedded | - | | - | - | - | - |
| Managed dialogs | Catalog, Printing page, managed provider, in the WinUI, Fluent and Simple themes | Options follow the printer, invalid ranges are refused, the preview follows the ticket, keyboard and screen reader work | | | | | | |
| PrintPreview | Catalog, PrintPreview page | Zoom modes, layouts, papers, thumbnails, page navigation | | | | | | |
| Managed spooling, PDF and XPS drivers | Microsoft Print to PDF, Microsoft XPS Document Writer | The job prints through the XPS print path with the ticket | - | | - | - | - | - |
| Managed spooling, GDI driver | A driver without XPS support | Pages drawn on the GPU into the device context | - | | - | - | - | - |
| Managed spooling over IPP | CUPS PDF queue; `ippeveprinter` as an IPP Everywhere printer taking PWG raster only | PDF job to CUPS; PWG raster pages drawn on the GPU to the driverless printer | | - | | - | - | - |
| Silent printing and saved settings | Save the settings, restart, print without a dialog to the saved printer | Same printer and ticket | | | | | | |
| Provider of the platform | The native dialogs of #1887 to #1892 | The system dialog, its printers and its preview | | | | | | |
| Catalog and sample | Both catalog pages and `print-report` on each platform the catalog runs on | Pages load, print, set up pages and save PDF | | | | | | |

Cells marked `-` do not apply to the platform.
### 5.8 Native printing on Windows (#1887)

- `Win32PrintProvider` (`win32_print_provider.rs` of `ferroui-win32`, its feature `printing`,
  4.1) is the optional feature `dyn IPrintProvider` of a Win32 window (`WindowImpl`), made with
  the window's top level (the focus root of its input root) when `TopLevelPrintExtensions` first
  asks for it. With the feature the system dialogs are the default on Windows, and
  `use_managed_print_provider` or the managed system dialogs keep the FerroUI-drawn ones; without
  it the managed provider prints through the Windows spooler of 5.7. Its printers, capabilities and jobs with a printer are those of the managed
  provider over the Windows spooler (5.7): XPS documents through the XPS print path, and print
  to PDF.
- **The system print UI.** `print_async` of a job that names no printer shows the print UI of
  Windows 10 and later over the window (`win32_print_ui.rs`): `PrintManager` of the window
  through `IPrintManagerInterop`, a print task with the copies, orientation, media size,
  collation, duplex, color and custom page range options (the copies and orientation of the
  job's ticket preset), and a document source that is `IPrintDocumentSource` and
  `IPrintDocumentPageSource`. The preview paginates the document for the options of the UI
  (each page description gives the page size, its imageable area and the resolution; the
  margins become at least the unprintable border) and draws the pages the pane asks for at its
  resolution with the page rasterizer on the GPU, handed over as Direct3D 11 textures
  (`IPrintPreviewDxgiPackageTarget::DrawPage`). `MakeDocument` writes the job with the crate's
  XPS writer from the recorded pages and adds its pages to the XPS package writer of the
  system's package target (`ID_DOCUMENTPACKAGETARGET_MSXPS`); the system prints them with the
  settings of the UI. The print system calls the source on its own threads: each FerroUI part
  (pagination, a preview page, the document) runs on the UI thread and the call waits for it.
  The job completes as the print task does (submitted, canceled, failed, abandoned).
- **Classic dialogs.** `show_print_dialog_async` is `PrintDlgEx` (the system print UI prints
  rather than returning settings): it starts with the job's printer and ticket (a `DEVNAMES`
  and a `DEVMODE` merged by the driver), the copies, collation and page ranges, and returns the
  printer, the driver's `DEVMODE` fields as a ticket, and the page ranges (all, the current page
  when the application gives one, or the ranges typed). `show_page_setup_async` is
  `PageSetupDlg` in thousandths of an inch: the paper, the orientation and the margins. Both are
  modal to the window and run on a thread of their own with a single-threaded apartment, as the
  file dialogs do. Where the system print UI cannot be shown (before Windows 10, or a second
  print UI), `print_async` asks with the classic print dialog and spools the job.
- **Direct2D.** The output is the recorded pages written as XPS, the same vector content on
  every backend, so the Direct2D print control (`ID2D1PrintControl`, which prints Direct2D
  command lists) is not used: the Direct2D backend draws pages through the page recorder like
  the others, and a command-list path would print the same paths, text and images.
- The mappings (a `DEVMODE` to a ticket, the dialog's page ranges both ways, the page setup
  result, a page description of the print UI with its options, the resolution of a preview
  page) are in `win32_print_mapping.rs` of `ferroui-win32` and tested on every host with the
  feature. The `DEVMODE` fields of a ticket are the Windows spooler's (`ferroui_printing::devmode`,
  shared, not application API).
- Dependencies, all behind the feature `printing` of `ferroui-win32`: `ferroui-printing`, and on
  Windows the `windows` crate at the version the workspace already locks (WinRT printing, the XPS
  object model and Direct3D 11) with `windows-future`. `ferroui-printing` keeps only the
  `windows-sys` features of its spooler.

### 5.9 Native printing on Linux: the print portal (#1891)

- `PortalPrintProvider` (`portal_print_provider.rs` of `ferroui-freedesktop`, its feature
  `printing`, on Unix; 4.1) is the optional feature `dyn IPrintProvider` of the X11 and Wayland
  windows, registered by `ferroui-x11` and `ferroui-wayland` with their features `printing` (which
  turn on the FreeDesktop one). The window gives the provider its top level (the focus root of its
  input root) and its `IPortalParentWindow`: the X11 window its XID (`x11:XID`), the Wayland
  window an export of its surface through `zxdg_exporter_v2` (`wayland:HANDLE`, held for the
  duration of each call). The headless platform has none and keeps the managed provider, as does
  an application without the feature.
- `print_async` of a job that names no printer calls `PreparePrint` of
  `org.freedesktop.portal.Print` (modal, over the window) with the job's ticket as
  `GtkPrintSettings` keys (orientation, paper format and size, copies, collation, color, duplex,
  resolution, pages per sheet, 0-based page ranges) and a `GtkPageSetup` (paper in millimetres,
  margins, orientation). The desktop shows its own print dialog (GNOME's or KDE's portal, inside
  and outside a sandbox); the settings and page setup it returns become the ticket, which is
  validated against print to PDF's capabilities. The document is written as PDF by the PDF
  writer of `ferroui-printing` (vector, embedded fonts) into an unlinked temporary file created
  with mode `0600`, and `Print` hands its descriptor to the portal with the token of the prepared
  print, so the dialog is not shown twice. The job completes as `Submitted`, `Canceled` (the dialog or the print
  canceled) or `Failed`.
- `show_print_dialog_async` is `PreparePrint` alone: it returns the ticket and a printer whose id
  keeps the token (`ferroui:portal:<token>`, named after the printer the dialog chose), and
  `print_async` of a job with that printer prints without a dialog. The portal has no page setup
  alone and lists no printers: page setup, the printer list, the capabilities of other printers
  and jobs with another printer (print to PDF, the managed spooler's printers) are the managed
  provider's.
- Without the portal (no session bus, or no portal implementing the interface: the version
  property does not answer) every call goes to the managed provider: the dialogs FerroUI draws
  and its spooler.
- The mappings (settings and page setup of a ticket, page ranges both ways, the ticket of a
  response, the printer and its token, response codes) are in `portal_print_mapping.rs` of
  `ferroui-freedesktop` and tested on every host with the feature.
- Platform change: `IPortalParentWindow` in `ferroui-freedesktop`, implemented by the X11 and
  Wayland windows with their feature `printing`, so that the provider names the window as the file
  chooser does. `ferroui-printing` depends on no Linux crate: the portal's D-Bus connection and
  request objects are `ferroui-freedesktop`'s own.
### 5.6 The browser: window.print with a print-only page document (#1892)

- `ferroui_browser::printing::BrowserPrintProvider`, with the cargo feature `printing` of
  `ferroui-browser` (off by default: the feature links this crate, so a browser application that
  does not print links none of printing). With the feature, the browser top level answers the
  optional feature `dyn IPrintProvider` with it, created when `print_provider()` is first called;
  without it the top level has none and the `ManagedPrintProvider` prints to PDF through the
  browser's storage provider.
- Its printers are the browser's print dialog (`BROWSER_PRINTER_ID`, the default) and
  `PrinterInfo::save_as_pdf()`. The browser's dialog chooses the real printer, the copies, the
  sides and the pages per sheet, so `can_show_print_dialog` and `can_show_page_setup` are `false`
  and the capabilities of the browser printer are those of PDF with one copy, collated, one-sided.
- A job is validated against them and spooled: each page is recorded (`record_page`) and written
  as SVG (`printing/svg_page.rs`): paths with their fill rules, solid colors and linear and radial
  gradients (an elliptical radius through a `gradientTransform`), pens with caps, joins, miter
  limits and dashes, groups with their transforms, clip paths, opacity and alpha masks, images as
  inline PNGs cropped to their source rectangle, and text runs as the outlines of their glyphs
  (`GlyphRun::try_build_geometry` of a run rebuilt at the recorded positions). A page SVG cannot
  express (what the recording left out, glyphs without outlines, an image that cannot be encoded)
  is rendered on the GPU as a PNG at 300 DPI, or 150 when one render target cannot hold it
  (`PageRasterizer::render_page_image` on the device of the top level's compositor); where that
  fails too, the SVG is written without what it cannot express, as the PDF writer does.
- The page side (`Printing` in `webapp/modules/ferroui/printing.ts`) builds a document element of
  the body, hidden on screen (`@media screen`), with one element per page of its size in inches,
  an `@page` rule per distinct page size (named pages, `margin: 0`: the margins are part of the
  recorded page), and `filter: grayscale(1)` for grayscale and monochrome tickets. Printing sets a
  class on the root element that hides everything else of the page in print media (also in
  `beforeprint`), waits for the images to decode, calls `window.print()`, and removes the
  document, its style and its image URLs after `afterprint` (or when the print media query ends,
  or the page has the focus again, for browsers without the event). The job is `Submitted` then:
  the browser does not tell whether the user printed.
- The "Save as PDF" printer writes the crate's PDF (`PdfDocumentWriter`, text selectable) to
  `PrintSettings::output_file` when set, else downloads it (`<a download>` of a Blob).
- Limits: named pages need a browser with the `page` property (Chrome 85 and later); elsewhere
  every page takes the size of the first. Printed text is outlines. Where the device of the
  compositor cannot render from the UI thread (a module built with threads, whose device belongs
  to the render thread), the rendering fails and such pages use the lenient SVG; the build Mac
  checks which case a threaded module is.
- Tests: `printing/svg_page.rs` (numbers, base64, paths, groups, gradients, pens, images, refusal
  and the lenient mode), `printing/browser_print_provider.rs` (printers, capabilities, file
  names) and `webapp/tests/printing.test.mjs` (the style, the pages, printing with a blocking and
  a returning `print()`, the download). Checked by hand: the print preview and Save as PDF of
  Chrome, Safari and Firefox with the catalog's sample document.
### 5.6 macOS: NSPrintOperation, NSPrintPanel and NSPageLayout (#1888)

- `ferroui-native` with its feature `printing` gives every top level the print provider
  `MacPrintProvider` (`mac_os_print_provider.rs`, the optional feature `dyn IPrintProvider` of its
  platform implementation, created when the print provider of the top level is first asked for)
  over `IFrnPrinting` of the native library (`FrnPrinting.mm`, native patch `0021`), an optional
  extension queried from the factory. The native file is compiled with the feature only
  (`FRN_PRINTING`); without it the factory does not answer `IFrnPrinting` and the managed provider
  prints to PDF files.
- `show_page_setup_async`: `NSPageLayout` as a sheet on the window of the top level
  (application-modal without one), starting from the ticket; it sets the paper and its
  orientation, and the ticket keeps its margins. `show_print_dialog_async`: `NSPrintPanel` as a
  sheet with the copies and the page range; it returns the printer chosen, the copies, the
  collation, the range (AppKit has one range: a ticket with several starts at all pages) and the
  duplex (the `PMDuplexing` print setting).
- `print_async` lays the document out for the job's ticket and writes its pages as one PDF with
  `PdfDocumentWriter` (vector, text with embedded fonts, never rasterized). An `NSPrintOperation`
  prints it: its view (`FrnPrintView`) knows the page range and draws one page of the PDF per
  sheet into the printer's graphics context (`CGContextDrawPDFPage`, vector), with zero margins
  of its own (the pages carry the ticket's margins). The print panel is shown first, as a sheet,
  with the copies, the range and the preview (its PDF menu saves or opens the pages), unless the
  job's settings name a printer chosen in the print dialog: then the job's range is written and
  printed at once. Paper sizes are points in AppKit and DIPs in the ticket (72 to 96).
- The operation ends the job: printed is `Submitted` with the pages of the range printed, a
  closed panel is `Abandoned` (`Canceled` when the application canceled). `get_printers_async`
  lists `NSPrinter.printerNames`, the default printer first; `get_capabilities_async` gives
  capabilities that report nothing (the panel shows the printer's).
- Tests: `mac_os_print_provider.rs` (the ticket in points and back, a kept paper name, one range,
  duplex and collation, the end of an operation). The macOS check prints a multi-page document
  through the panel's preview, Save as PDF, and a real printer.
### 5.6 iOS and iPadOS: UIPrintInteractionController (#1889)

- `ferroui-ios` with its feature `printing` gives every top level the print provider
  `IosPrintProvider` (`ios_print_provider.rs`, the optional feature `dyn IPrintProvider` of its
  platform implementation, created when the print provider of the top level is first asked for).
  An application that prints turns the feature on beside its dependency on this crate; without it
  the managed provider prints to PDF files.
- `print_async` lays the document out for the job's ticket, records the pages of its ranges and
  writes them as one PDF with `PdfDocumentWriter` (vector, text with embedded fonts, never
  rasterized), then hands the PDF data to `UIPrintInteractionController.sharedPrintController`
  as its printing item with a `UIPrintInfo`: the job's name, `General` or `Grayscale` from the
  ticket's color, its orientation and duplex. The sheet shows the copies and the page range and
  hides the paper orientation (the pages are laid out for the ticket). On iPad it is a popover
  from the top of the top level's view; on iPhone it slides up.
- The sheet is the dialog and the job in one: `can_show_print_dialog` and `can_show_page_setup`
  are `false`, `show_print_dialog_async` and `show_page_setup_async` fail as unsupported,
  `get_printers_async` gives none and `get_capabilities_async` capabilities that report nothing.
- The completion handler ends the job: completed is `Submitted` with the pages written, an error
  is `Failed` with the system's message, and a closed sheet is `Abandoned` (`Canceled` when the
  application canceled the job). `can_print` is `UIPrintInteractionController.isPrintingAvailable`.
- Tests: `ios_print_provider.rs` (the print info of a ticket, the end of a job, job names). The
  simulator check prints a multi-page document through the Printer Simulator, on an iPhone and an
  iPad simulator, and to PDF through the sheet's share action.
### 5.6 Android: PrintManager and PrintDocumentAdapter (#1890)

- `ferroui-android` with its feature `printing` gives a top level whose context is an activity the
  print provider `AndroidPrintProvider` (`platform/android_print_provider.rs`, the optional
  feature `dyn IPrintProvider` of its platform implementation, created when the print provider of
  the top level is first asked for). An application that prints turns the feature on beside its
  dependency on this crate; without it the managed provider prints to PDF files.
- `print_async` opens the print UI of the system (`PrintManager.print`) with the adapter
  `FerroPrintAdapter` of the Java layer, starting with the ticket's media size (matched to a media
  size of the system), orientation, color and duplex. The UI is the dialog and the job in one: it
  chooses the printer (or Save as PDF), the pages and the copies. `can_show_print_dialog` and
  `can_show_page_setup` are `false`, `get_printers_async` gives none and
  `get_capabilities_async` capabilities that report nothing: the system tells the printer's
  capabilities to the layout of the document.
- `onLayout` paginates the document again for the ticket the attributes make: the media size and
  orientation, the resolution, the color (monochrome is grayscale unless the ticket asked for
  monochrome) and the duplex, one copy, and the ticket's margins raised to the printer's minimum
  margins with `PrintCapabilities::validate` (turned with the orientation). It reports the page
  count (unknown for an intermediate count) and whether the layout changed.
- `onWrite` records the pages the system asks for and writes them with `PdfDocumentWriter` into a
  descriptor duplicated from the destination, then reports the pages written (the preview asks for
  some, the job for the user's selection). Pages are vectors and text with embedded fonts, never
  rasterized.
- `onFinish` ends the job from the state of the system's print job (read again for up to three
  seconds while the spooler still has it as created): queued, started, blocked or completed is
  `Submitted` with the pages of the last write, failed is `Failed`, anything else `Abandoned`, or
  `Canceled` when the application canceled the job.
- Layout and write run on the UI thread inside the calls of the system, where the pages are laid
  out. A cancellation signal of the system and `PrintJob::cancel` are honoured before each layout
  and write and between the pages of a write (`spool_pages`); a cancellation by the application
  also cancels the system's print job. A job whose future is dropped ends its callback, and the
  system's next layout or write fails.
- Tests: `android_print_provider.rs` (the attributes to the ticket, the margins and orientation,
  color and duplex, the page ranges both ways, the page counts and the job states). The emulator
  check prints a multi-page document to Save as PDF and to a print service, through the preview.
