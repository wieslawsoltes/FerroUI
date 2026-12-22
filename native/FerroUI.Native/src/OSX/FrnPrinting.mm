#include "common.h"

// Compiled with the `printing` feature of the crate only (build.rs defines FRN_PRINTING).
#ifdef FRN_PRINTING
#include "TopLevelImpl.h"
#import "FrnView.h"
#include "FrnString.h"

// Printing through AppKit (IFrnPrinting, #1888, docs/porting/printing.md): NSPageLayout and
// NSPrintPanel as sheets for the page setup and print dialogs, and an NSPrintOperation whose view
// draws the pages of the job (a PDF document the framework wrote from its recorded pages) into the
// graphics context of the printer, vector. The panel's preview, its PDF menu and the printers work
// as for any document. A FerroUI addition.

// The PMPrintSettings key of the duplex mode in the print settings of NSPrintInfo, and its values
// (kPMDuplexNone, kPMDuplexNoTumble, kPMDuplexTumble), named by value: the library does not link
// the print core.
static NSString* const DuplexKey = @"com_apple_print_PrintSettings_PMDuplexing";

static NSWindow* PrintWindowOf(const ComPtr<IFrnTopLevel>& topLevel)
{
    auto impl = topLevel.dynamicCast<TopLevelImpl>();
    return impl ? impl->View.window : nil;
}

static NSPrintInfo* PrintInfoFor(const FrnPrintSettings& settings, const char* printerName)
{
    NSPrintInfo* info = [[NSPrintInfo sharedPrintInfo] copy];
    if (printerName != nullptr)
    {
        NSPrinter* printer = [NSPrinter printerWithName:[NSString stringWithUTF8String:printerName]];
        if (printer != nil)
            info.printer = printer;
    }
    if (settings.PaperWidth > 0 && settings.PaperHeight > 0)
        info.paperSize = settings.Landscape ? NSMakeSize(settings.PaperHeight, settings.PaperWidth)
                                            : NSMakeSize(settings.PaperWidth, settings.PaperHeight);
    info.orientation = settings.Landscape ? NSPaperOrientationLandscape : NSPaperOrientationPortrait;
    info.leftMargin = settings.MarginLeft;
    info.topMargin = settings.MarginTop;
    info.rightMargin = settings.MarginRight;
    info.bottomMargin = settings.MarginBottom;
    NSMutableDictionary* dictionary = info.dictionary;
    dictionary[NSPrintCopies] = @(MAX(settings.Copies, 1));
    dictionary[NSPrintMustCollate] = @(settings.Collate);
    dictionary[NSPrintAllPages] = @(settings.AllPages);
    if (!settings.AllPages)
    {
        dictionary[NSPrintFirstPage] = @(MAX(settings.FirstPage, 1));
        dictionary[NSPrintLastPage] = @(MAX(settings.LastPage, settings.FirstPage));
    }
    info.printSettings[DuplexKey] = @(settings.Duplex == 1 ? 2 : settings.Duplex == 2 ? 3 : 1);
    return info;
}

static FrnPrintSettings SettingsOf(NSPrintInfo* info)
{
    FrnPrintSettings settings = {};
    NSSize paper = info.paperSize;
    settings.Landscape = info.orientation == NSPaperOrientationLandscape;
    // The paper upright.
    settings.PaperWidth = MIN(paper.width, paper.height);
    settings.PaperHeight = MAX(paper.width, paper.height);
    settings.MarginLeft = info.leftMargin;
    settings.MarginTop = info.topMargin;
    settings.MarginRight = info.rightMargin;
    settings.MarginBottom = info.bottomMargin;
    NSDictionary* dictionary = info.dictionary;
    settings.Copies = MAX([dictionary[NSPrintCopies] intValue], 1);
    settings.Collate = dictionary[NSPrintMustCollate] == nil || [dictionary[NSPrintMustCollate] boolValue];
    settings.AllPages = dictionary[NSPrintAllPages] == nil || [dictionary[NSPrintAllPages] boolValue];
    settings.FirstPage = [dictionary[NSPrintFirstPage] intValue];
    settings.LastPage = [dictionary[NSPrintLastPage] intValue];
    int duplex = [info.printSettings[DuplexKey] intValue];
    settings.Duplex = duplex == 2 ? 1 : duplex == 3 ? 2 : 0;
    return settings;
}

// The view of a print operation: one page of the PDF document per sheet, stacked from the top.
@interface FrnPrintView : NSView
- (instancetype)initWithDocument:(CGPDFDocumentRef)document;
@end

@implementation FrnPrintView
{
    CGPDFDocumentRef _document;
    NSSize _pageSize;
    size_t _pageCount;
}

- (instancetype)initWithDocument:(CGPDFDocumentRef)document
{
    size_t pageCount = CGPDFDocumentGetNumberOfPages(document);
    CGPDFPageRef first = pageCount > 0 ? CGPDFDocumentGetPage(document, 1) : NULL;
    CGRect box = first != NULL ? CGPDFPageGetBoxRect(first, kCGPDFMediaBox) : CGRectMake(0, 0, 612, 792);
    NSSize pageSize = NSMakeSize(box.size.width, box.size.height);
    self = [super initWithFrame:NSMakeRect(0, 0, pageSize.width, pageSize.height * MAX(pageCount, (size_t)1))];
    if (self != nil)
    {
        _document = CGPDFDocumentRetain(document);
        _pageCount = pageCount;
        _pageSize = pageSize;
    }
    return self;
}

- (void)dealloc
{
    CGPDFDocumentRelease(_document);
}

- (BOOL)isFlipped
{
    return YES;
}

- (BOOL)knowsPageRange:(NSRangePointer)range
{
    *range = NSMakeRange(1, _pageCount);
    return YES;
}

- (NSRect)rectForPage:(NSInteger)page
{
    return NSMakeRect(0, (page - 1) * _pageSize.height, _pageSize.width, _pageSize.height);
}

- (void)drawRect:(NSRect)dirtyRect
{
    NSInteger number = [NSPrintOperation currentOperation].currentPage;
    CGPDFPageRef page = number >= 1 && (size_t)number <= _pageCount ? CGPDFDocumentGetPage(_document, number) : NULL;
    CGContextRef context = [NSGraphicsContext currentContext].CGContext;
    if (page == NULL || context == NULL)
        return;
    NSRect rect = [self rectForPage:number];
    CGRect box = CGPDFPageGetBoxRect(page, kCGPDFMediaBox);
    CGContextSaveGState(context);
    // The view is flipped; a PDF page is not.
    CGContextTranslateCTM(context, rect.origin.x, rect.origin.y + rect.size.height);
    CGContextScaleCTM(context, rect.size.width / box.size.width, -rect.size.height / box.size.height);
    CGContextTranslateCTM(context, -box.origin.x, -box.origin.y);
    CGContextDrawPDFPage(context, page);
    CGContextRestoreGState(context);
}

@end

// One dialog or operation: its events, kept alive until it ends.
@interface FrnPrintSession : NSObject
- (instancetype)initWithEvents:(const ComPtr<IFrnPrintEvents>&)events;
@end

static NSMutableSet<FrnPrintSession*>* s_printSessions;

@implementation FrnPrintSession
{
    ComPtr<IFrnPrintEvents> _events;
}

- (instancetype)initWithEvents:(const ComPtr<IFrnPrintEvents>&)events
{
    self = [super init];
    if (self != nil)
    {
        _events = events;
        if (s_printSessions == nil)
            s_printSessions = [NSMutableSet new];
        [s_printSessions addObject:self];
    }
    return self;
}

- (void)end
{
    _events = nullptr;
    [s_printSessions removeObject:self];
}

- (void)dialogDidEnd:(id)dialog returnCode:(int)returnCode contextInfo:(void*)contextInfo
{
    NSPrintInfo* info = (__bridge_transfer NSPrintInfo*)contextInfo;
    ComPtr<IFrnPrintEvents> events = _events;
    [self end];
    if (events == nullptr)
        return;
    bool accepted = returnCode == NSModalResponseOK;
    NSString* printer = info.printer.name;
    events->DialogClosed(accepted, SettingsOf(info), accepted && printer != nil ? printer.UTF8String : nullptr);
}

- (void)printOperationDidRun:(NSPrintOperation*)operation success:(BOOL)success contextInfo:(void*)contextInfo
{
    ComPtr<IFrnPrintEvents> events = _events;
    [self end];
    if (events == nullptr)
        return;
    FrnPrintSettings settings = SettingsOf(operation.printInfo);
    NSRange pages = operation.pageRange;
    int first = settings.AllPages ? (int)pages.location : MAX(settings.FirstPage, (int)pages.location);
    int last = settings.AllPages ? (int)NSMaxRange(pages) - 1 : MIN(settings.LastPage, (int)NSMaxRange(pages) - 1);
    events->OperationEnded(success, first, last, settings.Copies);
}

@end

HRESULT FrnGetPrinterNames(ComPtr<IFrnStringArray>& ppv)
{
    @autoreleasepool
    {
        NSMutableArray<NSString*>* names = [[NSPrinter printerNames] mutableCopy];
        NSString* defaultName = [NSPrintInfo defaultPrinter].name;
        if (defaultName != nil && [names containsObject:defaultName])
        {
            [names removeObject:defaultName];
            [names insertObject:defaultName atIndex:0];
        }
        ppv = CreateFrnStringArray(names);
        return S_OK;
    }
}

HRESULT FrnShowPageLayout(const ComPtr<IFrnTopLevel>& topLevel, FrnPrintSettings settings,
                          const ComPtr<IFrnPrintEvents>& events)
{
    @autoreleasepool
    {
        if (!events)
            return E_INVALIDARG;
        NSPrintInfo* info = PrintInfoFor(settings, nullptr);
        FrnPrintSession* session = [[FrnPrintSession alloc] initWithEvents:events];
        NSPageLayout* layout = [NSPageLayout pageLayout];
        NSWindow* window = PrintWindowOf(topLevel);
        if (window != nil)
        {
            [layout beginSheetWithPrintInfo:info
                             modalForWindow:window
                                   delegate:session
                             didEndSelector:@selector(dialogDidEnd:returnCode:contextInfo:)
                                contextInfo:(__bridge_retained void*)info];
        }
        else
        {
            NSInteger result = [layout runModalWithPrintInfo:info];
            [session dialogDidEnd:layout returnCode:(int)result contextInfo:(__bridge_retained void*)info];
        }
        return S_OK;
    }
}

HRESULT FrnShowPrintPanel(const ComPtr<IFrnTopLevel>& topLevel, FrnPrintSettings settings,
                          const char* printerName, const char* jobName, int pageCount,
                          const ComPtr<IFrnPrintEvents>& events)
{
    @autoreleasepool
    {
        if (!events)
            return E_INVALIDARG;
        NSPrintInfo* info = PrintInfoFor(settings, printerName);
        FrnPrintSession* session = [[FrnPrintSession alloc] initWithEvents:events];
        NSPrintPanel* panel = [NSPrintPanel printPanel];
        // The paper and its orientation are set up with the page layout; the panel has no
        // operation, so no preview.
        panel.options = NSPrintPanelShowsCopies | NSPrintPanelShowsPageRange;
        NSWindow* window = PrintWindowOf(topLevel);
        if (window != nil)
        {
            [panel beginSheetWithPrintInfo:info
                            modalForWindow:window
                                  delegate:session
                            didEndSelector:@selector(dialogDidEnd:returnCode:contextInfo:)
                               contextInfo:(__bridge_retained void*)info];
        }
        else
        {
            NSInteger result = [panel runModalWithPrintInfo:info];
            [session dialogDidEnd:panel returnCode:(int)result contextInfo:(__bridge_retained void*)info];
        }
        // The panel of AppKit validates the range itself; the job name and the page count are for a
        // panel with an operation.
        (void)jobName;
        (void)pageCount;
        return S_OK;
    }
}

HRESULT FrnRunPrintOperation(const ComPtr<IFrnTopLevel>& topLevel, const void* pdf, int length,
                             FrnPrintSettings settings, const char* printerName, const char* jobName,
                             bool showPanel, const ComPtr<IFrnPrintEvents>& events)
{
    @autoreleasepool
    {
        if (!events || pdf == nullptr || length <= 0)
            return E_INVALIDARG;
        NSData* data = [NSData dataWithBytes:pdf length:length];
        CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)data);
        CGPDFDocumentRef document = provider != NULL ? CGPDFDocumentCreateWithProvider(provider) : NULL;
        CGDataProviderRelease(provider);
        if (document == NULL || CGPDFDocumentGetNumberOfPages(document) == 0)
        {
            CGPDFDocumentRelease(document);
            return E_INVALIDARG;
        }
        FrnPrintView* view = [[FrnPrintView alloc] initWithDocument:document];
        CGPDFDocumentRelease(document);

        NSPrintInfo* info = PrintInfoFor(settings, printerName);
        // Each sheet is one page of the document, which has the paper's size and its margins.
        info.leftMargin = info.topMargin = info.rightMargin = info.bottomMargin = 0;
        info.horizontalPagination = NSPrintingPaginationModeClip;
        info.verticalPagination = NSPrintingPaginationModeClip;
        info.horizontallyCentered = NO;
        info.verticallyCentered = NO;

        NSPrintOperation* operation = [NSPrintOperation printOperationWithView:view printInfo:info];
        if (jobName != nullptr)
            operation.jobTitle = [NSString stringWithUTF8String:jobName];
        operation.showsPrintPanel = showPanel;
        operation.showsProgressPanel = YES;
        operation.printPanel.options = NSPrintPanelShowsCopies | NSPrintPanelShowsPageRange | NSPrintPanelShowsPreview;

        FrnPrintSession* session = [[FrnPrintSession alloc] initWithEvents:events];
        NSWindow* window = PrintWindowOf(topLevel);
        if (window != nil)
        {
            [operation runOperationModalForWindow:window
                                         delegate:session
                                   didRunSelector:@selector(printOperationDidRun:success:contextInfo:)
                                      contextInfo:NULL];
        }
        else
        {
            BOOL success = [operation runOperation];
            [session printOperationDidRun:operation success:success contextInfo:NULL];
        }
        return S_OK;
    }
}

#endif // FRN_PRINTING
