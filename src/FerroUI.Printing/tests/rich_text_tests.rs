//! `RichTextPaginator`: flowing text across pages, with page templates.

use crate::{
    DocumentPaginator, IPrintDocumentSource, PageCount, PaginatorDocumentSource, PrintPageInfo, PrintPageRoot,
    PrintPageTemplate, PrintTicket, RichTextPaginator,
};
use ferroui_base::media::text_formatting::testing::TextTestScope;
use ferroui_base::{Ref, Size, Thickness};
use ferroui_controls::documents::Paragraph;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Control, DockPanel, RichTextBlock, TextBlock, Window};

fn words(count: usize) -> String {
    (1..=count).map(|n| format!("word{n}")).collect::<Vec<_>>().join(" ")
}

fn rich(text: &str) -> Ref<RichTextBlock> {
    let block = RichTextBlock::new();
    block.blocks().add(Paragraph::with_text(text));
    block
}

/// The text of the footer of a page composed with page numbers.
fn footer_text(page: &Ref<PrintPageRoot>) -> String {
    let panel = page.child().and_then(|child| child.cast::<DockPanel>()).expect("a composed page");
    let children = panel.children();
    let footer = children.get(0);
    footer.cast::<TextBlock>().and_then(|text| text.text()).expect("the footer text")
}

#[test]
fn text_flows_across_pages_without_losing_any() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let _text = TextTestScope::new();
    let block = rich(&words(400));
    let paginator = RichTextPaginator::new(block.clone());
    paginator.set_page_size(Size::new(200.0, 120.0));
    paginator.compute_page_count();

    let count = paginator.page_count();
    assert!(count > 2, "the text needs several pages, got {count}");
    assert!(paginator.is_page_count_valid());
    assert!(!paginator.is_truncated());

    // Each page starts where the page before ended, and the last one ends the text.
    let length = block.document().text_length();
    let mut end = 0;
    for number in 0..count {
        let body = paginator.page_block(number).expect("a body");
        assert_eq!(end, body.content_start(), "page {number} continues the text");
        assert!(body.content_end() > body.content_start(), "page {number} holds text");
        end = body.content_end();
        let page = paginator.get_page(number).expect("a page");
        assert_eq!(Size::new(200.0, 120.0), page.visual.bounds().size());
    }
    assert_eq!(length, end);
    assert!(!paginator.page_block(count - 1).unwrap().has_overflow_content());
    assert!(paginator.get_page(count).is_none());
}

#[test]
fn pages_are_laid_out_as_they_are_asked_for() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let _text = TextTestScope::new();
    let paginator = RichTextPaginator::new(rich(&words(400)));
    paginator.set_page_size(Size::new(200.0, 120.0));
    assert!(paginator.get_page(1).is_some());
    assert_eq!(2, paginator.page_count());
    assert!(!paginator.is_page_count_valid());
}

#[test]
fn a_new_page_size_paginates_again() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let _text = TextTestScope::new();
    let paginator = RichTextPaginator::new(rich(&words(400)));
    let source = PaginatorDocumentSource::new(paginator.clone());
    let small = PrintTicket::new()
        .with_page_media_size(crate::PageMediaSize::custom(240.0, 160.0))
        .with_page_margins(Thickness::uniform(20.0));
    let PageCount::Final(small_count) = source.paginate(&small) else { panic!("a final count") };
    let large = small.clone().with_page_media_size(crate::PageMediaSize::custom(480.0, 640.0));
    let PageCount::Final(large_count) = source.paginate(&large) else { panic!("a final count") };
    assert!(large_count < small_count, "{large_count} < {small_count}");
    // Back to the first size: the same pages.
    assert_eq!(PageCount::Final(small_count), source.paginate(&small));
}

#[test]
fn page_numbers_get_the_final_page_count() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let _text = TextTestScope::new();
    let paginator = RichTextPaginator::with_template(rich(&words(300)), PrintPageTemplate::page_numbers());
    paginator.set_page_size(Size::new(220.0, 160.0));
    paginator.compute_page_count();
    let count = paginator.page_count();
    assert!(count > 1);
    for number in 0..count {
        let root = paginator.get_page(number).unwrap().visual.cast::<PrintPageRoot>().unwrap();
        assert_eq!(format!("Page {} of {}", number + 1, count), footer_text(&root));
    }
}

#[test]
fn headers_and_footers_take_their_room_from_the_body() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let _text = TextTestScope::new();
    let plain = RichTextPaginator::new(rich(&words(300)));
    plain.set_page_size(Size::new(220.0, 160.0));
    plain.compute_page_count();

    let header = |info: &PrintPageInfo| -> Ref<Control> {
        let text = TextBlock::new();
        text.set_text(Some(&format!("Header {}", info.page_number)));
        text.set_height(40.0);
        text.upcast()
    };
    let decorated = RichTextPaginator::with_template(
        rich(&words(300)),
        PrintPageTemplate::new().with_header(header).with_spacing(10.0),
    );
    decorated.set_page_size(Size::new(220.0, 160.0));
    decorated.compute_page_count();
    assert!(decorated.page_count() > plain.page_count());
    let body = decorated.page_block(0).unwrap();
    assert!(body.bounds().height <= 110.0, "{}", body.bounds().height);
}

#[test]
fn a_block_shown_elsewhere_or_an_empty_page_paginates_to_nothing() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let _text = TextTestScope::new();
    let block = rich(&words(10));
    let window = Window::new();
    window.set_content(Some(Control::boxed(&block)));
    let paginator = RichTextPaginator::new(block);
    paginator.set_page_size(Size::new(200.0, 200.0));
    paginator.compute_page_count();
    assert_eq!(0, paginator.page_count());
    assert!(paginator.is_truncated());

    let paginator = RichTextPaginator::new(rich(&words(10)));
    paginator.set_page_size(Size::new(0.0, 200.0));
    paginator.compute_page_count();
    assert_eq!(0, paginator.page_count());
    assert!(paginator.is_truncated());
}

#[test]
fn page_number_text_says_the_count_once_known() {
    assert_eq!("Page 3", PrintPageTemplate::page_number_text(&PrintPageInfo { page_number: 3, page_count: None }));
    assert_eq!(
        "Page 3 of 12",
        PrintPageTemplate::page_number_text(&PrintPageInfo { page_number: 3, page_count: Some(12) })
    );
}
