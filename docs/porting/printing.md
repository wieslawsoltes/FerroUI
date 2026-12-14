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
