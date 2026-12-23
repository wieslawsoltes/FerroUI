//! The document model: the off-screen page root, `PrintVisual`, `DocumentPaginator` and
//! `PrintDocument`.

use crate::{
    register_types, DocumentPaginator, IPrintDocumentSource, PageCount, PaginatorDocumentSource,
    PreviewPageCountType, PrintDocument, PrintJob, PrintPageRoot, PrintSettings, PrintTicket, PrintVisual,
    PrintVisualMode, PrintVisualPresenter, ASSEMBLY,
};
use ferroui_base::metadata::from_markup_value;
use ferroui_base::{Rect, Ref, Size, Thickness, Visual};
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Border, Control, Window};
use ferroui_markup_xaml::{RuntimeXamlLoaderConfiguration, RuntimeXamlLoaderDocument};
use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;
use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::rc::Rc;

fn sized_border(width: f64, height: f64) -> Ref<Border> {
    let border = Border::new();
    border.set_width(width);
    border.set_height(height);
    border
}

fn ticket(width: f64, height: f64, margin: f64) -> PrintTicket {
    PrintTicket::new()
        .with_page_media_size(crate::PageMediaSize::custom(width, height))
        .with_page_margins(Thickness::uniform(margin))
}

#[test]
fn a_page_root_lays_its_content_out_at_the_page_size() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let content = Border::new();
    let root = PrintPageRoot::with_content(content.clone(), Size::new(500.0, 700.0));
    assert_eq!(Size::new(500.0, 700.0), root.layout_size());
    assert_eq!(Size::new(500.0, 700.0), content.bounds().size());
    assert!(content.is_attached_to_visual_tree());
    assert!(PrintPageRoot::of(&content).is_some_and(|of| of == root));

    root.set_page_size(Size::new(300.0, 400.0));
    root.update_layout();
    assert_eq!(Size::new(300.0, 400.0), content.bounds().size());

    // Content moves from one page root to another.
    let other = PrintPageRoot::with_content(content.clone(), Size::new(100.0, 100.0));
    assert!(root.child().is_none());
    assert_eq!(Size::new(100.0, 100.0), content.bounds().size());
    assert!(PrintPageRoot::of(&content).is_some_and(|of| of == other));
}

#[test]
fn a_page_root_can_take_the_size_of_its_content() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let root = PrintPageRoot::new();
    root.set_size_to_content(true);
    root.set_page_size(Size::INFINITY);
    root.set_child(sized_border(120.0, 80.0));
    root.update_layout();
    assert_eq!(Size::new(120.0, 80.0), root.layout_size());
}

#[test]
fn print_visual_scales_one_visual_onto_a_page() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let visual: Ref<Visual> = sized_border(1000.0, 500.0).upcast();

    let fit = PrintVisual::new(visual.clone());
    fit.set_page_size(Size::new(500.0, 500.0));
    assert_eq!(1, fit.page_count());
    assert_eq!(Some(0.5), fit.scale());
    let page = fit.get_page(0).expect("one page");
    assert_eq!(Size::new(500.0, 500.0), page.size);
    assert_eq!(Size::new(500.0, 500.0), page.visual.bounds().size());
    assert!(fit.get_page(1).is_none());

    let shrink = PrintVisual::with_mode(visual.clone(), PrintVisualMode::ShrinkToFit);
    shrink.set_page_size(Size::new(2000.0, 2000.0));
    shrink.compute_page_count();
    assert_eq!(Some(1.0), shrink.scale());

    let actual = PrintVisual::with_mode(visual, PrintVisualMode::ActualSize);
    actual.set_page_size(Size::new(100.0, 100.0));
    assert_eq!(1, actual.page_count());
    assert_eq!(Some(1.0), actual.scale());
}

#[test]
fn print_visual_tiles_a_large_visual_across_pages() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let visual: Ref<Visual> = sized_border(1000.0, 500.0).upcast();
    let tiled = PrintVisual::with_mode(visual, PrintVisualMode::Tile { scale: 1.0 });
    tiled.set_page_size(Size::new(400.0, 300.0));
    assert_eq!(6, tiled.page_count());
    assert_eq!(Some((3, 2)), tiled.page_grid());

    let presenter = |page: usize| -> Ref<PrintVisualPresenter> {
        let root = tiled.get_page(page).expect("a page").visual.cast::<PrintPageRoot>().expect("a page root");
        root.child().and_then(|child| child.cast::<PrintVisualPresenter>()).expect("the presenter")
    };
    assert_eq!(Rect::new(0.0, 0.0, 400.0, 300.0), presenter(0).source_rect());
    assert_eq!(Rect::new(400.0, 300.0, 400.0, 300.0), presenter(4).source_rect());
    assert_eq!(Rect::new(800.0, 300.0, 400.0, 300.0), presenter(5).source_rect());
    assert!(tiled.get_page(6).is_none());

    // At half the size the visual fits two pages side by side.
    let half = PrintVisual::with_mode(tiled.visual().clone(), PrintVisualMode::Tile { scale: 0.5 });
    half.set_page_size(Size::new(400.0, 300.0));
    half.compute_page_count();
    assert_eq!(Some((2, 1)), half.page_grid());
}

#[test]
fn a_visual_shown_in_a_window_is_printed_where_it_is() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let content = sized_border(200.0, 100.0);
    let window = Window::new();
    window.set_content(Some(Control::boxed(&content)));
    window.show();
    window.update_layout();

    let visual: Ref<Visual> = content.clone().upcast();
    let print = PrintVisual::new(visual);
    print.set_page_size(Size::new(400.0, 400.0));
    print.compute_page_count();
    assert_eq!(Some(2.0), print.scale());
    // The visual stays in its window.
    assert!(content.parent().is_some_and(|parent| parent.cast::<PrintPageRoot>().is_none()));
    window.close();
}

#[test]
fn a_paginator_prints_inside_the_margins_of_the_ticket() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let visual: Ref<Visual> = sized_border(1000.0, 500.0).upcast();
    let paginator = PrintVisual::with_mode(visual, PrintVisualMode::Tile { scale: 1.0 });
    let source = PaginatorDocumentSource::new(paginator.clone());
    let ticket = ticket(500.0, 400.0, 50.0);

    assert_eq!(PageCount::Final(6), source.paginate(&ticket));
    assert_eq!(Size::new(400.0, 300.0), paginator.page_size());
    let page = source.get_preview_page(2, &ticket).expect("page 2");
    assert_eq!(Size::new(500.0, 400.0), page.page_size);
    assert_eq!(Rect::new(50.0, 50.0, 400.0, 300.0), page.content_rect);
    assert!(source.get_preview_page(0, &ticket).is_none());
    assert!(source.get_preview_page(7, &ticket).is_none());

    let mut printed = 0;
    source.add_pages(&ticket, &mut |page| {
        printed += 1;
        assert_eq!(Size::new(400.0, 300.0), page.visual.bounds().size());
        ControlFlow::Continue(())
    });
    assert_eq!(6, printed);

    // A job stops when the sink says so.
    let mut printed = 0;
    source.add_pages(&ticket, &mut |_| {
        printed += 1;
        if printed == 2 {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    assert_eq!(2, printed);
}

/// A document of `pages` pages that follows the WinUI pattern.
fn winui_document(pages: usize) -> (Ref<PrintDocument>, Rc<RefCell<Vec<String>>>) {
    let document = PrintDocument::new();
    let log = Rc::new(RefCell::new(Vec::new()));
    {
        let log = log.clone();
        document
            .paginate(move |document, args| {
                log.borrow_mut().push(format!("paginate {}", args.print_ticket().printable_area().width));
                document.set_preview_page_count(pages, PreviewPageCountType::Final);
            })
            .detach();
    }
    {
        let log = log.clone();
        document
            .get_preview_page(move |document, args| {
                log.borrow_mut().push(format!("preview {}", args.page_number()));
                if args.page_number() <= pages {
                    document.set_preview_page(args.page_number(), Border::new());
                }
            })
            .detach();
    }
    {
        let log = log.clone();
        document
            .add_pages(move |document, _| {
                log.borrow_mut().push("add pages".to_string());
                for _ in 0..pages {
                    document.add_page(Border::new());
                }
                document.add_pages_complete();
            })
            .detach();
    }
    (document, log)
}

#[test]
fn print_document_raises_the_events_of_winui() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let (document, log) = winui_document(3);
    let source = document.document_source();
    let ticket = ticket(600.0, 800.0, 100.0);

    assert_eq!(PageCount::Final(3), source.paginate(&ticket));
    let page = source.get_preview_page(2, &ticket).expect("page 2");
    assert_eq!(Rect::new(100.0, 100.0, 400.0, 600.0), page.content_rect);
    assert_eq!(Size::new(400.0, 600.0), page.visual.bounds().size());
    // A page is asked for once per pagination.
    source.get_preview_page(2, &ticket).expect("page 2 again");
    assert!(source.get_preview_page(4, &ticket).is_none());
    assert_eq!(vec!["paginate 400", "preview 2", "preview 4"], *log.borrow());

    // A new ticket paginates again before a page is given.
    let other = ticket.clone().with_page_margins(Thickness::uniform(50.0));
    source.get_preview_page(1, &other).expect("page 1");
    assert_eq!("paginate 500", log.borrow()[3]);

    // Invalidation drops the preview pages and tells the previews.
    let invalidated = Rc::new(Cell::new(0));
    let count = invalidated.clone();
    let _subscription = document.preview_invalidated(move || count.set(count.get() + 1));
    document.invalidate_preview();
    assert_eq!(1, invalidated.get());
    source.get_preview_page(1, &other).expect("page 1 again");
    assert_eq!("preview 1", log.borrow().last().unwrap());
}

#[test]
fn a_job_prints_the_pages_added_in_add_pages() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let (document, log) = winui_document(4);
    let ticket = ticket(600.0, 800.0, 100.0).with_page_ranges(vec![crate::PageRange::new(2, 3)]);
    let job = PrintJob::new("WinUI", document.document_source(), PrintSettings::new(None, ticket.clone()));
    let mut sizes = Vec::new();
    let count = job
        .spool_pages(&ticket, |number, page| {
            sizes.push((number, page.visual.bounds().size()));
            Ok(())
        })
        .unwrap();
    assert_eq!(2, count);
    assert_eq!(vec![(2, Size::new(400.0, 600.0)), (3, Size::new(400.0, 600.0))], sizes);
    assert_eq!(vec!["paginate 400", "add pages"], *log.borrow());
}

#[test]
fn a_page_shown_in_a_window_is_printed_where_it_is() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let content = sized_border(200.0, 100.0);
    let window = Window::new();
    window.set_content(Some(Control::boxed(&content)));
    window.show();
    window.update_layout();

    let document = PrintDocument::new();
    let shown = content.clone();
    document
        .paginate(move |document, _| document.set_preview_page_count(1, PreviewPageCountType::Final))
        .detach();
    document.get_preview_page(move |document, args| document.set_preview_page(args.page_number(), shown.clone())).detach();
    let page = document.document_source().get_preview_page(1, &PrintTicket::new()).expect("page 1");
    let root = page.visual.cast::<PrintPageRoot>().expect("a page root");
    assert!(root.child().and_then(|child| child.cast::<PrintVisualPresenter>()).is_some());
    assert!(content.parent().is_some_and(|parent| parent.cast::<PrintPageRoot>().is_none()));
    window.close();
}

#[test]
fn print_document_is_in_the_default_xml_namespace() {
    register_types();
    let _app = UnitTestApplication::start(TestServices::styled_window());
    FerroRuntimeXamlLoader::register();
    let mut configuration = RuntimeXamlLoaderConfiguration::new();
    configuration.local_assembly = Some(&ASSEMBLY);
    let value = FerroRuntimeXamlLoader::load_document(
        RuntimeXamlLoaderDocument::new("<PrintDocument xmlns=\"https://github.com/ferroui\" />"),
        Some(configuration),
    )
    .unwrap_or_else(|error| panic!("the document failed to load: {}", error.message()));
    assert!(from_markup_value::<Ref<PrintDocument>>(&Some(value)).is_some());
}
