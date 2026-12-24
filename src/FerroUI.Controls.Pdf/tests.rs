//! The tests of the control. Those that open documents need PDFium and run where
//! `ferroui-pdfium-sys` linked one (the validation runs, `FERROUI_PDFIUM_DIR`); the others run
//! everywhere.

use crate::testing::{corpus, many_pages, single_page};
use crate::{PdfDocument, PdfError, PdfPagesPresenter, PdfView};
use ferroui_base::Ref;
use ferroui_controls::testing::{TestServices, UnitTestApplication};

#[test]
fn the_generated_documents_are_well_formed() {
    for (name, pdf) in corpus() {
        // Bytes, not text: the binary comment after the header is not UTF-8, and the offsets count bytes.
        assert!(pdf.starts_with(b"%PDF-1.7"), "{name}");
        assert!(pdf.trim_ascii_end().ends_with(b"%%EOF"), "{name}");
        // Every offset of the cross-reference table points at the object it names.
        let xref = pdf.windows(6).rposition(|window| window == b"\nxref\n").expect("a cross-reference table") + 1;
        let table = std::str::from_utf8(&pdf[xref..]).expect("an ASCII cross-reference table and trailer");
        for (number, line) in table.lines().skip(3).take_while(|line| line.ends_with(" n ")).enumerate() {
            let offset: usize = line[..10].parse().expect("an offset");
            assert!(pdf[offset..].starts_with(format!("{} 0 obj", number + 1).as_bytes()), "{name}: object {}", number + 1);
        }
    }
}

#[test]
fn the_blend_modes_of_the_patch_map_onto_the_compositing_modes() {
    use crate::convert::test_support::blend_mode;
    use ferroui_base::media::imaging::BitmapBlendingMode;
    assert_eq!(None, blend_mode(0));
    assert_eq!(Some(BitmapBlendingMode::Multiply), blend_mode(1));
    assert_eq!(Some(BitmapBlendingMode::Luminosity), blend_mode(15));
    assert_eq!(None, blend_mode(16));
}

#[test]
fn colours_are_packed_as_argb() {
    use crate::convert::test_support::argb;
    assert_eq!(0xFF_FF_00_80, argb(1.0, [1.0, 0.0, 0.5]));
    assert_eq!(0x80_00_00_00, argb(0.5, [0.0, 0.0, 0.0]));
}

#[test]
fn a_view_without_a_template_holds_its_properties() {
    let _scope = UnitTestApplication::start(TestServices::styled_window());
    crate::register_types();
    let view = PdfView::new();
    assert_eq!(1.0, view.zoom_factor());
    view.set_zoom_factor(100.0);
    assert_eq!(crate::MAX_ZOOM_FACTOR, view.zoom_factor());
    view.set_zoom_factor(f64::NAN);
    assert_eq!(1.0, view.zoom_factor());
    assert_eq!(12.0, view.page_spacing());
    assert_eq!(0, view.page_count());
    assert!(view.current_page_index().is_none());
    assert!(view.is_page_cache_enabled());
    assert_eq!(crate::DEFAULT_PAGE_CACHE_BUDGET, view.page_cache_budget());
    view.set_is_page_cache_enabled(false);
    assert!(!view.is_page_cache_enabled());
}

#[test]
fn every_theme_document_builds() {
    let _scope = UnitTestApplication::start(TestServices::styled_window());
    crate::register_types();
    let _ = crate::PdfViewFluentTheme::new();
    let _ = crate::PdfViewSimpleTheme::new();
    let _ = crate::PdfViewWinUITheme::new();
    let _ = crate::PdfViewMacOSTheme::new();
    let _ = crate::PdfViewMaterialTheme::new();
}

#[test]
fn without_pdfium_a_document_does_not_open() {
    if crate::is_pdfium_linked() {
        return;
    }
    let error = PdfDocument::load_from_bytes(single_page(100.0, 100.0, ""), None).unwrap_err();
    assert_eq!(PdfError::NotLinked, error);
    let _scope = UnitTestApplication::start(TestServices::styled_window());
    let view = PdfView::new();
    assert_eq!(Err(PdfError::NotLinked), view.load_from_bytes(single_page(100.0, 100.0, ""), None));
    assert_eq!(Some(PdfError::NotLinked), view.error());
}

/// The tests below open documents; without PDFium they return at once. They hold the PDFium lock
/// (`testing::pdfium_lock`): PDFium's state is the process's, and the harness runs tests in parallel.
fn linked() -> Option<std::sync::MutexGuard<'static, ()>> {
    crate::is_pdfium_linked().then(crate::testing::pdfium_lock)
}

#[test]
fn every_generated_document_opens_and_converts() {
    let Some(_pdfium) = linked() else {
        return;
    };
    let _scope = UnitTestApplication::start(TestServices::styled_window());
    for (name, pdf) in corpus() {
        let document = PdfDocument::load_from_bytes(pdf, None).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(document.page_count() > 0, "{name}");
        for index in 0..document.page_count() {
            let scene = document.scene(index).unwrap_or_else(|| panic!("{name}: page {index}"));
            assert!(scene.count() > 0, "{name}: page {index} has no drawing commands");
        }
    }
}

#[test]
fn a_rotated_page_swaps_its_width_and_height() {
    let Some(_pdfium) = linked() else {
        return;
    };
    let document = PdfDocument::load_from_bytes(crate::testing::rotated(), None).unwrap();
    assert_eq!(ferroui_base::Size::new(200.0, 300.0), document.page_size(0).unwrap());
}

#[test]
fn links_go_to_an_address_and_to_a_page() {
    let Some(_pdfium) = linked() else {
        return;
    };
    use crate::PdfLinkTarget;
    let document = PdfDocument::load_from_bytes(crate::testing::annotations(), None).unwrap();
    let links = document.get_page(0).unwrap().links();
    assert_eq!(2, links.len());
    assert!(links.iter().any(|link| link.target == PdfLinkTarget::Uri("https://example.com/".to_owned())));
    assert!(links.iter().any(|link| matches!(link.target, PdfLinkTarget::Page { index: 1, .. })));
    // In points from the top left corner: the address link is 90 to 120 points from the top.
    let web = links.iter().find(|link| matches!(link.target, PdfLinkTarget::Uri(_))).unwrap();
    assert_eq!(ferroui_base::Rect::new(20.0, 90.0, 100.0, 30.0), web.bounds);
}

#[test]
fn only_the_pages_near_the_viewport_are_realized() {
    let Some(_pdfium) = linked() else {
        return;
    };
    let _scope = UnitTestApplication::start(TestServices::styled_window());
    crate::register_types();
    let presenter: Ref<PdfPagesPresenter> = PdfPagesPresenter::new();
    let document = PdfDocument::load_from_bytes(many_pages(40), None).unwrap();
    presenter.set_document(Some(document));
    presenter.measure(ferroui_base::Size::new(400.0, f64::INFINITY));
    // Before the first viewport: the first two pages.
    assert_eq!(vec![0, 1], presenter.realized_pages());
    let page = presenter.page_bounds(10).unwrap();
    assert!(page.y > 0.0);
    assert_eq!(Some(10), presenter.page_at(page.y + 1.0));
}

#[test]
fn the_heavy_documents_are_well_formed() {
    let pdf = crate::testing::heavy_pages(3);
    assert!(pdf.starts_with(b"%PDF-1.7"));
    assert!(pdf.trim_ascii_end().ends_with(b"%%EOF"));
}

/// A presenter of a document, measured at 900 x 600 with that viewport.
fn presenter_of(pdf: Vec<u8>) -> Ref<PdfPagesPresenter> {
    let presenter: Ref<PdfPagesPresenter> = PdfPagesPresenter::new();
    presenter.set_document(Some(PdfDocument::load_from_bytes(pdf, None).unwrap()));
    presenter.on_viewport(ferroui_base::Rect::new(0.0, 0.0, 900.0, 600.0));
    presenter.measure(ferroui_base::Size::new(900.0, f64::INFINITY));
    presenter
}

/// The bytes of the texture of a heavy page (612 x 792 points) at `zoom`, one device pixel a
/// device-independent pixel.
fn page_bytes(zoom: f64) -> u64 {
    let width = (612.0 * 96.0 / 72.0 * zoom).ceil() as u64;
    let height = (792.0 * 96.0 / 72.0 * zoom).ceil() as u64;
    width * height * 4
}

#[test]
fn heavy_pages_are_drawn_from_textures_within_the_budget() {
    let Some(_pdfium) = linked() else {
        return;
    };
    let _scope = UnitTestApplication::start(TestServices::styled_window());
    crate::register_types();
    let presenter = presenter_of(crate::testing::heavy_pages(3));
    // The map and the drawing are in the viewport and the margin under it.
    assert_eq!(vec![0, 1], presenter.realized_pages());
    assert_eq!(vec![0, 1], presenter.textured_pages());
    assert_eq!(2 * page_bytes(1.0), presenter.page_cache_bytes());

    // Turned off, every page is drawn from its commands and the bytes go back to the budget.
    presenter.set_page_cache_enabled(false);
    presenter.measure(ferroui_base::Size::new(900.0, f64::INFINITY));
    assert!(presenter.textured_pages().is_empty());
    assert_eq!(0, presenter.page_cache_bytes());

    // A budget of one page: the nearer page gets it, the other is drawn from its commands.
    presenter.set_page_cache_enabled(true);
    presenter.set_page_cache_budget(page_bytes(1.0));
    presenter.measure(ferroui_base::Size::new(900.0, f64::INFINITY));
    assert_eq!(vec![0], presenter.textured_pages());
}

#[test]
fn light_pages_are_drawn_from_their_commands() {
    let Some(_pdfium) = linked() else {
        return;
    };
    let _scope = UnitTestApplication::start(TestServices::styled_window());
    crate::register_types();
    let presenter = presenter_of(many_pages(4));
    assert!(!presenter.realized_pages().is_empty());
    assert!(presenter.textured_pages().is_empty());
    assert_eq!(0, presenter.page_cache_bytes());
}

#[test]
fn a_zoom_gesture_scales_the_textures_and_the_rest_draws_them_again() {
    let Some(_pdfium) = linked() else {
        return;
    };
    let _scope = UnitTestApplication::start(TestServices::styled_window());
    crate::register_types();
    let presenter = presenter_of(crate::testing::heavy_pages(3));
    assert_eq!(vec![0, 1], presenter.textured_pages());

    // During the gesture the page in view keeps its texture of the former zoom; at twice the
    // zoom the drawing has left the realized pages and given its texture back.
    presenter.set_zoom(2.0);
    presenter.measure(ferroui_base::Size::new(900.0, f64::INFINITY));
    assert_eq!(vec![0], presenter.textured_pages());
    assert_eq!(page_bytes(1.0), presenter.page_cache_bytes());

    // At rest the page is drawn again at the new zoom.
    presenter.end_zoom();
    presenter.measure(ferroui_base::Size::new(900.0, f64::INFINITY));
    assert_eq!(vec![0], presenter.textured_pages());
    assert_eq!(page_bytes(2.0), presenter.page_cache_bytes());
}

/// The bitmaps a scene draws, in order, soft masks included.
fn bitmaps_of(nodes: &[crate::scene::Node], out: &mut Vec<std::rc::Rc<ferroui_base::media::imaging::Bitmap>>) {
    use crate::scene::Node;
    for node in nodes {
        match node {
            Node::Image { bitmap, .. } => out.push(bitmap.clone()),
            Node::Group(group) => {
                bitmaps_of(&group.children, out);
                if let Some(mask) = &group.mask {
                    bitmaps_of(&mask.nodes, out);
                }
            }
            Node::Path { .. } => {}
        }
    }
}

#[test]
fn an_image_is_made_once_for_every_page_and_placement() {
    let Some(_pdfium) = linked() else {
        return;
    };
    let _scope = UnitTestApplication::start(TestServices::styled_window());
    let document = PdfDocument::load_from_bytes(crate::testing::repeated_image(3), None).unwrap();
    let mut bitmaps = Vec::new();
    for index in 0..document.page_count() {
        bitmaps_of(&document.scene(index).unwrap().root, &mut bitmaps);
    }
    // Two placements on each of three pages, and the copy on the last one: one bitmap.
    assert_eq!(7, bitmaps.len());
    assert!(bitmaps.iter().all(|bitmap| std::rc::Rc::ptr_eq(bitmap, &bitmaps[0])));
    assert_eq!((1, 6), document.image_counts());
}

#[test]
fn an_image_placed_twice_on_a_page_is_one_bitmap() {
    let Some(_pdfium) = linked() else {
        return;
    };
    let _scope = UnitTestApplication::start(TestServices::styled_window());
    let document = PdfDocument::load_from_bytes(crate::testing::images(), None).unwrap();
    let mut bitmaps = Vec::new();
    bitmaps_of(&document.scene(0).unwrap().root, &mut bitmaps);
    // The image with a soft mask twice, the grey image and the stencil mask.
    assert_eq!(4, bitmaps.len());
    assert!(std::rc::Rc::ptr_eq(&bitmaps[0], &bitmaps[3]));
    assert!(!std::rc::Rc::ptr_eq(&bitmaps[0], &bitmaps[1]));
    assert_eq!((3, 1), document.image_counts());
}

#[test]
fn fit_zoom_clamps_and_handles_invalid_dimensions() {
    use crate::pdf_view::fit_zoom_for;
    use ferroui_base::Size;
    assert_eq!(None, fit_zoom_for(Size::new(0.0, 600.0), Size::new(612.0, 792.0), 12.0, false));
    assert_eq!(None, fit_zoom_for(Size::new(800.0, 600.0), Size::new(0.0, 792.0), 12.0, false));
    assert_eq!(None, fit_zoom_for(Size::new(20.0, 600.0), Size::new(612.0, 792.0), 12.0, false));
    let zoom_w = fit_zoom_for(Size::new(840.0, 600.0), Size::new(612.0, 792.0), 12.0, false).unwrap();
    assert!((zoom_w - 1.0).abs() < 1e-6);
    let zoom_p = fit_zoom_for(Size::new(840.0, 600.0), Size::new(612.0, 792.0), 12.0, true).unwrap();
    assert!(zoom_p < zoom_w);
    assert!((crate::MIN_ZOOM_FACTOR..=crate::MAX_ZOOM_FACTOR).contains(&zoom_p));
    let huge = fit_zoom_for(Size::new(100_000.0, 100_000.0), Size::new(10.0, 10.0), 0.0, false).unwrap();
    assert_eq!(crate::MAX_ZOOM_FACTOR, huge);
}

#[test]
fn automation_peer_reports_document_control_type_and_metadata() {
    use ferroui_controls::automation::peers::{AutomationControlType, ControlAutomationPeer};
    let _scope = UnitTestApplication::start(TestServices::styled_window());
    let view = PdfView::new();
    let peer = ControlAutomationPeer::create_peer_for_element(&view);
    assert_eq!(AutomationControlType::Document, peer.get_automation_control_type());
    assert_eq!("PdfView", peer.get_class_name());
    assert_eq!("PDF document", peer.get_name());
    assert_eq!("", peer.get_help_text());

    let Some(_pdfium) = linked() else {
        return;
    };
    view.load_from_bytes(crate::testing::outlined_document(), None).unwrap();
    assert_eq!("FerroUI PDF Guide", peer.get_name());
    assert_eq!("Page 1 of 2", peer.get_help_text());
}

#[test]
fn metadata_bookmarks_page_labels_text_and_search_work_end_to_end() {
    let Some(_pdfium) = linked() else {
        return;
    };
    use crate::{PdfLinkTarget, PdfSearchOptions};
    let _scope = UnitTestApplication::start(TestServices::styled_window());
    crate::register_types();

    let document = PdfDocument::load_from_bytes(crate::testing::outlined_document(), None).unwrap();
    assert_eq!(2, document.page_count());

    let meta = document.metadata();
    assert_eq!(Some("FerroUI PDF Guide".to_owned()), meta.title);
    assert_eq!(Some("FerroUI".to_owned()), meta.author);
    assert_eq!(Some("PDF Control".to_owned()), meta.subject);
    assert_eq!(Some("pdf,gpu,ferroui".to_owned()), meta.keywords);

    let bookmarks = document.bookmarks();
    assert_eq!(2, bookmarks.len());
    assert_eq!("Chapter 1", bookmarks[0].title);
    assert!(matches!(bookmarks[0].target, PdfLinkTarget::Page { index: 0, .. }));
    assert_eq!(1, bookmarks[0].children.len());
    assert_eq!("Section 1.1", bookmarks[0].children[0].title);
    assert_eq!("Chapter 2", bookmarks[1].title);
    assert!(matches!(bookmarks[1].target, PdfLinkTarget::Page { index: 1, .. }));

    assert_eq!(Some("i".to_owned()), document.page_label(0));
    assert_eq!(Some("P-1".to_owned()), document.page_label(1));
    assert_eq!(None, document.page_label(99));

    let page0 = document.get_page(0).unwrap();
    let text0 = page0.extract_text();
    assert!(text0.contains("Chapter One: FerroUI PDF"), "page 0 text: {text0:?}");
    assert!(text0.contains("Searchable vector text"), "page 0 text: {text0:?}");

    let all_matches = document.search("ferroui", PdfSearchOptions::default());
    assert_eq!(2, all_matches.len());
    assert_eq!(0, all_matches[0].page_index);
    assert_eq!(1, all_matches[1].page_index);
    assert!(!all_matches[0].bounds.is_empty());
    assert!(!all_matches[1].bounds.is_empty());

    let case_miss = document.search("ferroui", PdfSearchOptions { case_sensitive: true, whole_word: false });
    assert!(case_miss.is_empty());
    let case_hit = document.search("FerroUI", PdfSearchOptions { case_sensitive: true, whole_word: true });
    assert_eq!(2, case_hit.len());

    // Selection and highlight overlay synchronization on PdfView and PdfPagesPresenter.
    let presenter = presenter_of(crate::testing::outlined_document());
    assert_eq!(0, presenter.overlay_count());
    presenter.set_search_highlights(all_matches.clone(), Some(0));
    assert!(presenter.overlay_count() >= 1);
    presenter.set_search_highlights(Vec::new(), None);
    assert_eq!(0, presenter.overlay_count());

    let view = PdfView::new();
    view.set_document(Some(document));
    assert_eq!(2, view.search("FerroUI", PdfSearchOptions::default()));
    assert_eq!(Some(0), view.active_search_match_index());
    assert_eq!(Some(1), view.next_search_match());
    assert_eq!(Some(0), view.next_search_match());
    assert_eq!(Some(1), view.previous_search_match());
    view.clear_search();
    assert_eq!(None, view.active_search_match_index());
    assert!(view.search_matches().is_empty());

    let hit = &all_matches[0];
    view.select_text(0, hit.char_index, hit.char_index + hit.char_count);
    assert_eq!(Some("FerroUI".to_owned()), view.selected_text());
    let first_rect = hit.bounds[0];
    let center = ferroui_base::Point::new(first_rect.x + first_rect.width * 0.5, first_rect.y + first_rect.height * 0.5);
    assert!(page0.char_index_at(center, 6.0).is_some());
    view.clear_selection();
    assert_eq!(None, view.selected_text());
}
