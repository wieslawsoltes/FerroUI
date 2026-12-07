//! `PrintPreview` with its control themes, and print to image.

use super::support::PlainDocument;
use crate::{
    register_types, render_page_image, IPrintDocumentSource, PageCount, PageMediaSize, PreviewPageCountType,
    PrintDocument, PrintPage, PrintPageRoot, PrintPreview, PrintPreviewFluentTheme, PrintPreviewLayout,
    PrintPreviewPage, PrintPreviewSimpleTheme, PrintPreviewWinUITheme, PrintPreviewZoomMode, PrintTicket, ASSEMBLY,
};
use ferroui_base::metadata::from_markup_value;
use ferroui_base::styling::{IStyle, Styles};
use ferroui_base::{BoxedValue, Ref, Thickness};
use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use ferroui_controls::{Application, Border, Button, Control, Window};
use ferroui_markup_xaml::{RuntimeXamlLoaderConfiguration, RuntimeXamlLoaderDocument};
use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;
use std::rc::Rc;

/// The global clock of the themed application: the transitions of the control themes need one.
/// It never pulses, so a transition keeps its start value.
struct MockGlobalClock {
    subject: ferroui_base::reactive::LightweightSubject<ferroui_base::animation::SignedDuration>,
    play_state: std::cell::Cell<ferroui_base::animation::PlayState>,
}

impl ferroui_base::reactive::IObservable<ferroui_base::animation::SignedDuration> for MockGlobalClock {
    fn subscribe(
        &self,
        observer: Rc<dyn ferroui_base::reactive::IObserver<ferroui_base::animation::SignedDuration>>,
    ) -> Rc<dyn ferroui_base::reactive::IDisposable> {
        self.subject.subscribe(observer)
    }
}

impl ferroui_base::animation::IClock for MockGlobalClock {
    fn play_state(&self) -> ferroui_base::animation::PlayState {
        self.play_state.get()
    }

    fn set_play_state(&self, value: ferroui_base::animation::PlayState) {
        self.play_state.set(value)
    }
}

impl ferroui_base::animation::IGlobalClock for MockGlobalClock {}

fn load(xaml: &str) -> Option<BoxedValue> {
    let mut configuration = RuntimeXamlLoaderConfiguration::new();
    configuration.local_assembly = Some(&ASSEMBLY);
    Some(
        FerroRuntimeXamlLoader::load_document(RuntimeXamlLoaderDocument::new(xaml), Some(configuration))
            .unwrap_or_else(|error| panic!("the document failed to load: {}", error.message())),
    )
}

/// An application in the WinUI theme with the styles of the crate, included by URI.
pub(crate) fn start() -> UnitTestApplicationScope {
    register_types();
    let services = TestServices::styled_window()
        .with_global_clock(Rc::new(MockGlobalClock {
            subject: ferroui_base::reactive::LightweightSubject::new(),
            play_state: std::cell::Cell::new(ferroui_base::animation::PlayState::Run),
        }))
        .with_theme(|| ferroui_themes_winui::WinUITheme::new().as_style());
    let scope = UnitTestApplication::start(services);
    FerroRuntimeXamlLoader::register();
    let styles = from_markup_value::<Ref<Styles>>(&load(
        "<Styles xmlns=\"https://github.com/ferroui\">\
           <StyleInclude Source=\"ferres://FerroUI.Printing/Themes/WinUI/WinUI.xaml\" />\
         </Styles>",
    ))
    .expect("a Styles");
    let style: Rc<dyn IStyle> = styles.into();
    Application::current().expect("the application").styles().add(style);
    scope
}

fn hosted(preview: &Ref<PrintPreview>) -> Ref<Window> {
    let window = Window::new();
    window.set_width(900.0);
    window.set_height(700.0);
    window.set_content(Some(Control::boxed(preview)));
    window.show();
    window.update_layout();
    // The zoom is computed when the preview is arranged; the pages are measured again after it.
    window.update_layout();
    window
}

/// The page views of the preview: the pages shown, then the thumbnails.
fn views(preview: &Ref<PrintPreview>) -> (Vec<Ref<PrintPreviewPage>>, Vec<Ref<PrintPreviewPage>>) {
    let all: Vec<Ref<PrintPreviewPage>> =
        preview.get_visual_descendants().filter_map(|visual| visual.cast::<PrintPreviewPage>()).collect();
    all.into_iter().partition(|view| !view.is_thumbnail())
}

fn click(preview: &Ref<PrintPreview>, name: &str) {
    let button = preview
        .get_visual_descendants()
        .filter(|visual| visual.name().as_deref() == Some(name))
        .find_map(|visual| visual.cast::<Button>())
        .unwrap_or_else(|| panic!("the template has {name}"));
    button.raise_event(&ferroui_base::interactivity::RoutedEventArgs::with_event(Button::click_event()));
}

fn preview_of(pages: usize) -> (Ref<PrintPreview>, Rc<PlainDocument>) {
    let document = PlainDocument::new(pages);
    let preview = PrintPreview::new();
    preview.set_document_source(Some(document.clone() as Rc<dyn IPrintDocumentSource>));
    (preview, document)
}

#[test]
fn the_template_shows_the_current_page_and_the_thumbnails() {
    let _app = start();
    let (preview, _) = preview_of(5);
    let _window = hosted(&preview);

    assert_eq!(5, preview.page_count());
    assert_eq!("Page 1 of 5", preview.page_text());
    let (shown, thumbnails) = views(&preview);
    assert_eq!(vec![1], shown.iter().map(|view| view.page_number()).collect::<Vec<_>>());
    assert_eq!(5, thumbnails.len());
    assert!(!preview.can_go_to_previous_page() && preview.can_go_to_next_page());

    // The page fits the view.
    let page = PrintTicket::new().page_size();
    let size = shown[0].bounds().size();
    assert!((size.width / size.height - page.width / page.height).abs() < 0.01, "{size:?}");
    assert!(size.height <= 700.0);

    click(&preview, "PART_NextPageButton");
    assert_eq!(2, preview.current_page());
    click(&preview, "PART_LastPageButton");
    assert_eq!(5, preview.current_page());
    assert_eq!("Page 5 of 5", preview.page_text());
    assert!(!preview.can_go_to_next_page());
    click(&preview, "PART_FirstPageButton");
    assert_eq!(1, preview.current_page());

    // A thumbnail shows its page.
    let thumbnail = thumbnails[3].clone();
    let button = thumbnail.get_visual_ancestors().find_map(|visual| visual.cast::<Button>()).expect("a button");
    button.raise_event(&ferroui_base::interactivity::RoutedEventArgs::with_event(Button::click_event()));
    assert_eq!(4, preview.current_page());
}

#[test]
fn layouts_show_two_pages_or_a_grid() {
    let _app = start();
    let (preview, _) = preview_of(9);
    let window = hosted(&preview);

    preview.set_layout(PrintPreviewLayout::TwoPages);
    window.update_layout();
    assert_eq!(vec![1, 2], preview.visible_pages());
    preview.next_page();
    assert_eq!(vec![3, 4], preview.visible_pages());

    preview.set_layout(PrintPreviewLayout::Grid);
    preview.set_grid_columns(3);
    preview.set_grid_rows(2);
    preview.first_page();
    window.update_layout();
    assert_eq!(6, views(&preview).0.len());
    preview.last_page();
    assert_eq!(7, preview.current_page());
    assert_eq!(vec![7, 8, 9], preview.visible_pages());
}

#[test]
fn zoom_scales_the_pages() {
    let _app = start();
    let (preview, _) = preview_of(2);
    let window = hosted(&preview);
    let page = PrintTicket::new().page_size();

    preview.set_zoom_mode(PrintPreviewZoomMode::Percent);
    preview.set_zoom(50.0);
    window.update_layout();
    window.update_layout();
    assert!((preview.scale() - 0.5).abs() < 1e-9);
    let size = views(&preview).0[0].bounds().size();
    assert!((size.width - page.width * 0.5).abs() < 1.0, "{size:?}");

    preview.zoom_in();
    assert_eq!(PrintPreviewZoomMode::Percent, preview.zoom_mode());
    assert!((preview.zoom() - 62.5).abs() < 1e-9);
    preview.set_zoom(5000.0);
    assert_eq!(800.0, preview.zoom());

    preview.set_zoom_mode(PrintPreviewZoomMode::FitWidth);
    window.update_layout();
    window.update_layout();
    let fit_width = preview.scale();
    preview.set_zoom_mode(PrintPreviewZoomMode::FitPage);
    window.update_layout();
    window.update_layout();
    assert!(preview.scale() <= fit_width + 1e-9);
}

#[test]
fn a_new_ticket_paginates_again() {
    let _app = start();
    let (preview, document) = preview_of(3);
    assert_eq!(1, document.paginations.get());
    preview.set_print_ticket(PrintTicket::new());
    assert_eq!(1, document.paginations.get(), "the same ticket keeps the pages");
    preview.set_print_ticket(PrintTicket::new().with_page_margins(Thickness::uniform(10.0)));
    assert_eq!(2, document.paginations.get());
    let page = preview.get_page(1).expect("page 1");
    assert_eq!(PrintTicket::new().with_page_margins(Thickness::uniform(10.0)).printable_area(), page.content_rect);
}

#[test]
fn a_print_document_paginates_again_when_its_preview_is_invalidated() {
    let _app = start();
    let document = PrintDocument::new();
    let count = Rc::new(std::cell::Cell::new(2usize));
    let pages = count.clone();
    document
        .paginate(move |document, _| document.set_preview_page_count(pages.get(), PreviewPageCountType::Final))
        .detach();
    document.get_preview_page(|document, args| document.set_preview_page(args.page_number(), Border::new())).detach();
    let preview = PrintPreview::new();
    preview.set_document(Some(document.clone()));
    assert_eq!(2, preview.page_count());
    count.set(4);
    document.invalidate_preview();
    assert_eq!(4, preview.page_count());
    assert!(preview.get_page(4).is_some());
}

#[test]
fn an_intermediate_count_grows_as_pages_are_asked_for() {
    struct Growing;
    impl IPrintDocumentSource for Growing {
        fn paginate(&self, _ticket: &PrintTicket) -> PageCount {
            PageCount::Intermediate(1)
        }
        fn get_preview_page(&self, page_number: usize, ticket: &PrintTicket) -> Option<PrintPage> {
            (page_number <= 3).then(|| PrintPage::for_ticket(Border::new().upcast(), ticket))
        }
        fn add_pages(&self, _: &PrintTicket, _: &mut dyn FnMut(PrintPage) -> std::ops::ControlFlow<()>) {}
    }
    let _app = start();
    let preview = PrintPreview::new();
    preview.set_document_source(Some(Rc::new(Growing) as Rc<dyn IPrintDocumentSource>));
    assert_eq!("Page 1 of 1+", preview.page_text());
    assert!(preview.can_go_to_next_page());
    preview.next_page();
    assert_eq!(2, preview.current_page());
    assert_eq!(2, preview.page_count());
}

#[test]
fn every_theme_builds() {
    let _app = start();
    for styles in [
        PrintPreviewFluentTheme::new().as_style(),
        PrintPreviewSimpleTheme::new().as_style(),
        PrintPreviewWinUITheme::new().as_style(),
    ] {
        drop(styles);
    }
}

#[test]
fn print_preview_is_in_the_default_xml_namespace() {
    let _app = start();
    let value = load(
        "<PrintPreview xmlns=\"https://github.com/ferroui\" Layout=\"TwoPages\" ZoomMode=\"FitWidth\" GridColumns=\"4\" />",
    );
    let preview = from_markup_value::<Ref<PrintPreview>>(&value).expect("a PrintPreview");
    assert_eq!(PrintPreviewLayout::TwoPages, preview.layout());
    assert_eq!(PrintPreviewZoomMode::FitWidth, preview.zoom_mode());
    assert_eq!(4, preview.grid_columns());
}

#[test]
fn a_page_prints_to_an_image_on_the_gpu() {
    let _app = start();
    let ticket = PrintTicket::new().with_page_media_size(PageMediaSize::custom(96.0, 48.0));
    let root = PrintPageRoot::with_content(Border::new(), ticket.printable_area().size());
    let page = PrintPage::for_ticket(root.upcast(), &ticket);
    let (preview, _) = preview_of(1);

    // Without a graphics device there is no image: nothing is drawn on the CPU.
    assert_eq!(Err(crate::PrintError::NoGpuDevice), render_page_image(&page, &ticket, 192.0).map(|_| ()));
    assert_eq!(Err(crate::PrintError::NoGpuDevice), preview.render_page_image(1, 96.0).map(|_| ()));

    super::raster_tests::register_test_graphics();
    let image = render_page_image(&page, &ticket, 192.0).expect("an image");
    assert_eq!(ferroui_base::PixelSize::new(192, 96), image.pixel_size());
    assert!(preview.render_page_image(1, 96.0).is_ok());
    assert!(matches!(preview.render_page_image(2, 96.0), Err(crate::PrintError::Document(_))));
    // An image larger than one target asks for bands.
    assert!(matches!(render_page_image(&page, &ticket, 96.0 * 200.0), Err(crate::PrintError::NotSupported(_))));
}
