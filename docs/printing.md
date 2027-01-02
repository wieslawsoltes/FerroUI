# Printing

`ferroui-printing` (`src/FerroUI.Printing`) prints FerroUI content: one visual, a document
built page by page, or text that flows across pages. An application prints through the print
provider of its window, as it opens files through the window's storage provider; the provider
shows the print and page setup dialogs, lists the printers and prints jobs. Pages are ordinary
controls laid out off screen, so they take the application's styles, resources and fonts.

Nothing of the framework depends on the crate. An application that does not print links none of
it, and the print provider of a window is created the first time it is asked for.

| Part | What it does |
| --- | --- |
| `IPrintProvider`, `TopLevelPrintExtensions::print_provider` | The print service of a window: printers, capabilities, the print and page setup dialogs, jobs. |
| `PrintTicket`, `PrintCapabilities`, `PrinterInfo`, `PrintSettings` | The settings of a job, what a printer can do, a printer, a printer with a ticket. |
| `PrintJob`, `PrintJobResult`, `PrintError` | One document printed with one set of settings: progress, cancellation and how it ended. |
| `IPrintDocumentSource`, `PrintDocument`, `DocumentPaginator`, `PaginatorDocumentSource` | What a job prints, page by page. |
| `PrintVisual`, `RichTextPaginator`, `PrintPageTemplate` | One visual on a page or tiled across pages; rich text across pages; headers and footers. |
| `PrintPreview` | A document as it prints, with zoom, page layouts and thumbnails. |
| `ManagedPrintProvider`, `ManagedPrintDialog` | The provider and dialogs FerroUI draws itself, on every platform. |
| `PdfDocumentWriter`, `XpsDocumentWriter`, `print_to_pdf`, `print_to_file` | Vector output from recorded pages, and print to file without a dialog. |

The plan, the design decisions and the platform work are in docs/porting/printing.md.

## Printing a document

```rust
use ferroui_printing::{
    PrintDialogOptions, PrintJob, PrintSettings, PrintTicket, PrintVisual, PaginatorDocumentSource,
    TopLevelPrintExtensions,
};

async fn print_chart(window: Ref<Window>, chart: Ref<Control>) {
    let provider = window.print_provider();
    let document = PaginatorDocumentSource::new(PrintVisual::new(chart.upcast()));
    let options = PrintDialogOptions::new()
        .with_job_name("Quarterly revenue")
        .with_initial_settings(PrintSettings::new(None, PrintTicket::new()))
        .with_document(document.clone());
    let Ok(Some(settings)) = provider.show_print_dialog_async(options).await else { return };
    let result = provider.print_async(PrintJob::new("Quarterly revenue", document, settings)).await;
    // PrintJobResult::Submitted { page_count }, Canceled, Abandoned or Failed(PrintError).
}
```

The dialog edits the ticket against the capabilities of the printer the user picks and returns
the settings; `None` means the user canceled it. A job reports its progress
(`PrintJob::progress_changed`), can be canceled (`PrintJob::cancel`) and completes with the same
result `print_async` resolves to (`PrintJob::completed`). The handlers run on the UI thread.

`show_page_setup_async` shows the page setup dialog (paper, orientation, margins) and returns the
ticket chosen; an application keeps it and starts the next print dialog with it.

## The document model

A document is an `IPrintDocumentSource`: it paginates for a ticket and gives each page as a
visual laid out at the page size. Four kinds cover what applications print.

| Document | Use | Pages |
| --- | --- | --- |
| `PrintVisual` | A chart, a card, a form already on screen | One page, scaled to fit, shrunk to fit or at its size (`PrintVisualMode`), or tiled across pages at a scale. The visual is drawn where it is laid out; it is not moved. |
| `RichTextPaginator` | Text of any length | The blocks of a `RichTextBlock` flow from page to page through `RichTextBlockOverflow`; a paragraph that does not fit continues on the next page. |
| A `DocumentPaginator` of the application | Reports, invoices, labels | The application builds each page (WPF's `DocumentPaginator`). |
| `PrintDocument` | Pages made in event handlers, or declared in XAML | WinUI's document: `Paginate`, `GetPreviewPage` and `AddPages` events. |

`PaginatorDocumentSource` turns a paginator into a document. `PrintDocument` is usable in XAML
with no XML prefix:

```xml
<PrintDocument x:Name="Invoice" />
```

### Headers, footers and page numbers

A `PrintPageTemplate` puts a header above and a footer below the body of every page; the body
gets what is left of the printable area. The decorations are made again once the page count is
known, so "Page 3 of 12" is right on every page. `PrintPageTemplate::page_numbers()` is a centered
page number; `RichTextPaginator::with_template` takes any template, and a paginator of the
application composes its pages with `compose` and refreshes them with `refresh`.

### Pagination

- The page size of a paginator is the printable area of the ticket: the paper in its orientation,
  less the margins. Printing places the pages inside the margins; a new ticket paginates again.
- Pages are laid out in a `PrintPageRoot`: an off-screen root with its own layout manager, the
  application's styles and resources, and the light theme variant (pages are printed on white
  paper; `set_theme_variant` changes it). A page is never attached to a window.
- `PageCount::Intermediate` reports pages while pagination goes on; `PageCount::Final` ends it.
  The preview shows pages as they come.
- A control has one parent: a `RichTextBlock` shown on screen cannot also flow across pages. Print
  a block of its own, made from the same content.

A report paginator in brief (the full one is `samples/PrintReport/report.rs`):

```rust
impl DocumentPaginator for ReportPaginator {
    fn set_page_size(&self, size: Size) { /* forget the pages laid out for another size */ }
    fn get_page(&self, page_number: usize) -> Option<DocumentPage> {
        // Measure the body the template leaves, put as many rows on each page as it takes with the
        // column headers on top, compose each page with the template and lay it out in a
        // PrintPageRoot at the page size.
    }
    // is_page_count_valid, page_count, page_size, compute_page_count
}
```

## Tickets and capabilities

`PrintTicket` holds the settings of a job, shaped like WPF's: media size (ISO, JIS and North
American names with their PWG names, or a custom size), orientation, margins, copies, collation,
two-sided printing, color, resolution, page ranges (`PageRange::parse_list("1-3, 5")`), scaling
and pages per sheet. `PrintCapabilities::validate` makes a ticket valid for a printer and lists
what it changed; the dialogs and the managed provider call it before printing.

A ticket saves to and loads from the Print Schema, the XML of Windows print tickets:
`PrintTicket::to_print_schema` and `from_print_schema`. `PrintSettings::to_print_schema` adds the
printer, so an application can save the user's choice and print again without a dialog.

## Providers

| Provider | Dialogs | Printers | Chosen by |
| --- | --- | --- | --- |
| The platform's | The print dialog and page setup of the system | The system's | The default where the application turns on `printing` of its platform crate (see Platforms) |
| `ManagedPrintProvider` | `ManagedPrintDialog`, drawn by FerroUI in the theme of the application, with a preview | The system's through its spooler, and the file printers | `use_managed_print_provider()` on the application builder, or `use_managed_system_dialogs()` (`ferroui-dialogs`) with the file dialogs |

An application can also register its own factory with `use_print_provider_factory`.
`ManagedPrintProvider::new(Some(&top_level))` creates the managed provider directly, for an
application that offers both, as the Printing page of the control catalog does.

The managed dialog's strings are resources (`MANAGED_PRINT_DIALOG_STRINGS`, keys
`StringManagedPrintDialog*`); an application translates them by defining the keys in its
resources.

## Output

- **PDF** (`PdfDocumentWriter`, `print_to_pdf`): PDF 1.7 with vector paths, linear and radial
  gradients, images, transparency and clips, and text with its fonts embedded as TrueType subsets
  and ToUnicode maps, so the text of the file can be searched and copied. `print_to_pdf_with` also
  writes what a reader can follow (`PdfNavigation`: links on the pages and an outline of bookmarks)
  and who wrote the document, its subject, its keywords and its language (`PdfOptions`). With a
  `PdfStructure` the document is a tagged one: each part says what it is (a heading, a list, a cell
  of a table, a picture with a description) and where it is on the pages, and the writer marks what
  the pages draw there. `PdfOptions::is_archival` makes a document for archives: PDF/A-2, of level A
  with a structure and a language, and of level B otherwise. Letters of fonts that PDF cannot embed,
  such as emoji in color, are drawn as shapes or pictures, and their text stays in the file.
- **XPS** (`XpsDocumentWriter`): fixed pages with paths, gradient brushes, `Glyphs` with embedded
  fonts, PNG images and the job's print ticket.
- **Raster** (`PageRasterizer`): pages drawn by the active backend on the GPU, off screen, at the
  printer's resolution and in bands of bounded size. Raster output is for printers that take
  images (PWG raster, a Windows driver without XPS) and for print to image. Pages are never
  rasterized on the CPU: on a host without a graphics device a raster job fails with
  `PrintError::NoGpuDevice`, and print to PDF and XPS, which need no rasterization, still work.

## Print preview

`PrintPreview` shows a document as it prints with a ticket: the paper, the margins and the pages
drawn as they print. It zooms to fit the page or its width or to a percentage
(`PrintPreviewZoomMode`), shows one page, two pages or a grid (`PrintPreviewLayout`), has
thumbnails (`ShowThumbnails`) and page navigation, and `render_page_image` gives one page as an
image.

The control themes are not part of the base themes. An application that uses the preview or the
managed dialog includes the styles of the crate for its theme:

```xml
<StyleInclude Source="ferres://FerroUI.Printing/Themes/WinUI/WinUI.xaml" />
```

or, in code, `styles.add(PrintPreviewWinUITheme::new().as_style())` (`Fluent` and `Simple`
alike).

## Silent printing and print to file

- `print_async` with settings and no dialog prints on the printer of the settings, found by its
  identifier or its name (`PrintSettings::for_printer_named`), else on the default printer, with
  the ticket made valid for the printer.
- The file printers work on every platform and save through the storage provider:
  `PrinterInfo::save_as_pdf()`, `save_as_xps()` and `save_as_png()` (one image per page, into a
  folder). `PrintSettings::with_output_file` and `with_output_folder` skip the file picker.
- `print_to_file(document, ticket, format, rasterizer)` and `print_to_pdf(document, ticket, title)`
  give the bytes without a dialog or a file.

## Platforms

| Platform | Provider of the platform | Managed spooling | File printers |
| --- | --- | --- | --- |
| Windows | The system print dialog and spooler | The print spooler: XPS through the XPS print path, or pages drawn on the GPU into a printer device context | PDF, XPS, PNG |
| macOS | The system print panel and page layout | IPP to the local CUPS server: PDF, or PWG raster drawn on the GPU | PDF, XPS, PNG |
| Linux | The Print portal, CUPS outside a sandbox | IPP to the local CUPS server and IPP Everywhere printers: PDF or PWG raster | PDF, XPS, PNG |
| iOS and iPadOS | AirPrint through the system print controller | None: the system UI chooses the printer | PDF, XPS, PNG |
| Android | The system print manager | None: the system UI chooses the printer | PDF, XPS, PNG |
| Browser | The browser's print preview | None | PDF, XPS, PNG through the storage provider |

Where the provider of the platform cannot print, the managed provider is the fallback. Which
platform providers a release ships, and what was validated on each platform, is listed on the
status page of the release and in the validation matrix of docs/porting/printing.md.

### Turning on the platform's dialogs

The provider of each platform lives in its platform crate and is opt-in, so an application that
does not print links none of it. An application that prints turns on the feature `printing` of the
platform crate it uses, beside its dependency on `ferroui-printing`:

| Platform | Feature |
| --- | --- |
| Desktop (Windows, macOS, Linux on X11) | `printing` of `ferroui-desktop`, which forwards it to the platform crates |
| Windows, macOS, Linux | `printing` of `ferroui-win32`, `ferroui-native`, `ferroui-x11` or `ferroui-wayland` |
| iOS and iPadOS, Android, browser | `printing` of `ferroui-ios`, `ferroui-android` or `ferroui-browser` |

```toml
[dependencies]
ferroui-printing = "0.8"
ferroui-desktop = { version = "0.8", features = ["printing"] }
```

Without the feature, `TopLevel.PrintProvider` is the `ManagedPrintProvider`: the dialogs FerroUI
draws, its spooler where the platform has one, and the file printers. With it, the managed provider
is still chosen by `use_managed_print_provider()` and by the managed system dialogs.

## Samples

- The control catalog has a **Printing** page (section Window & Platform): a visual, a sales
  report across pages and rich text across pages, each previewed, printed and set up with the
  provider of the platform and with the managed provider side by side, and saved as PDF. The
  **PrintPreview** page shows the preview with its zoom modes, layouts, papers and thumbnails.
- `samples/PrintReport` (`cargo run -p print-report`) is a reporting application: a sales table
  with the title and a rule on every page, the column headers repeated, a totals row and "Page n
  of m", in a preview with Print, Page setup and Save as PDF.
