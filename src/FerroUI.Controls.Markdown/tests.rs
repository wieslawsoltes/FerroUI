//! The document the control builds, and what it does with hostile text.

use crate::autolink::find_autolink;
use crate::builder::{is_safe_link, MAX_INLINE_DEPTH, MAX_TABLE_COLUMNS, MAX_TABLE_ROWS};
use crate::{register_types, MarkdownCodeToken, MarkdownHeadingAutomationPeer, MarkdownTextBlock, ASSEMBLY};
use ferroui_base::input::ICommand;
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, FontVariants, IBrush, TextWrapping};
use ferroui_base::metadata::from_markup_value;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::styling::{IStyle, Styles};
use ferroui_base::{BoxedValue, Ref};
use ferroui_controls::automation::peers::{AutomationControlType, ControlAutomationPeer};
use ferroui_controls::documents::{Hyperlink, Inline, InlineUIContainer, Paragraph, Run, Span, Typography};
use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use ferroui_controls::{Application, Border, Grid};
use ferroui_markup_xaml::{RuntimeXamlLoaderConfiguration, RuntimeXamlLoaderDocument};
use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn start() -> UnitTestApplicationScope {
    register_types();
    UnitTestApplication::start(TestServices::styled_window())
}

fn control(markdown: &str) -> Ref<MarkdownTextBlock> {
    let target = MarkdownTextBlock::new();
    target.set_markdown(Some(markdown));
    target
}

fn paragraphs(target: &MarkdownTextBlock) -> Vec<Ref<Paragraph>> {
    target.blocks().snapshot().iter().filter_map(|block| block.cast::<Paragraph>()).collect()
}

fn text(paragraph: &Paragraph) -> String {
    paragraph.inlines().text().unwrap_or_default()
}

/// The inlines of `inlines` and of the spans in them, without recursion.
fn all_inlines(paragraph: &Paragraph) -> Vec<Ref<Inline>> {
    let mut found = Vec::new();
    let mut pending: Vec<Ref<Inline>> = paragraph.inlines().snapshot().iter().cloned().collect();
    while let Some(inline) = pending.pop() {
        if let Some(span) = inline.cast::<Span>() {
            pending.extend(span.inlines().snapshot().iter().cloned());
        }
        found.push(inline);
    }
    found
}

/// The grid of the table in `paragraph`, inside the border of the table.
fn table_grid(paragraph: &Paragraph) -> Ref<Grid> {
    all_inlines(paragraph)
        .into_iter()
        .find_map(|inline| inline.cast::<InlineUIContainer>())
        .and_then(|container| container.child())
        .and_then(|child| child.cast::<Border>())
        .and_then(|frame| frame.child())
        .and_then(|child| child.cast::<Grid>())
        .expect("the table is a grid in a border")
}

fn links(paragraph: &Paragraph) -> Vec<Ref<Hyperlink>> {
    let mut found: Vec<Ref<Hyperlink>> =
        all_inlines(paragraph).into_iter().filter_map(|inline| inline.cast::<Hyperlink>()).collect();
    found.reverse();
    found
}

fn span_depth(paragraph: &Paragraph) -> usize {
    let mut depth = 0;
    let mut level: Vec<Ref<Inline>> = paragraph.inlines().snapshot().iter().cloned().collect();
    loop {
        let next: Vec<Ref<Inline>> = level
            .iter()
            .filter_map(|inline| inline.cast::<Span>())
            .flat_map(|span| span.inlines().snapshot().iter().cloned().collect::<Vec<_>>())
            .collect();
        if level.iter().all(|inline| inline.cast::<Span>().is_none()) {
            return depth;
        }
        depth += 1;
        level = next;
    }
}

#[test]
fn paragraphs_headings_and_emphasis_become_rich_text() {
    let _application = start();
    let target = control("# Title\n\nSome *emphasis* and **strong** text.\n\nSecond ~~gone~~ one.");
    let blocks = paragraphs(&target);

    assert_eq!(3, blocks.len());
    assert_eq!("Title", text(&blocks[0]));
    assert_eq!(target.font_size() * 2.0, blocks[0].font_size());
    assert_eq!("Some emphasis and strong text.", text(&blocks[1]));
    assert_eq!("Second gone one.", text(&blocks[2]));
}

#[test]
fn lists_number_their_items_and_indent_by_depth() {
    let _application = start();
    let target = control("3. three\n4. four\n   - inner\n\nafter");
    let blocks = paragraphs(&target);
    let lines: Vec<String> = blocks.iter().map(|block| text(block)).collect();

    assert_eq!(vec!["3. three", "4. four", "\u{2022} inner", "after"], lines);
    assert!(blocks[2].left_indent() > blocks[1].left_indent());
    assert_eq!(0.0, blocks[3].left_indent());
}

#[test]
fn task_lists_show_their_state() {
    let _application = start();
    let target = control("- [x] done\n- [ ] open");
    let lines: Vec<String> = paragraphs(&target).iter().map(|block| text(block)).collect();

    assert_eq!(vec!["\u{2022} \u{2611} done", "\u{2022} \u{2610} open"], lines);
}

#[test]
fn a_code_block_keeps_its_lines() {
    let _application = start();
    let target = control("```rust\nfn a() {}\n\n  b\n```");
    let blocks = paragraphs(&target);

    assert_eq!(1, blocks.len());
    // A line break is U+000B in the text of a rich text element.
    assert_eq!("fn a() {}\u{b}\u{b}  b", text(&blocks[0]));
}

#[test]
fn a_table_is_a_grid_with_its_cells() {
    let _application = start();
    let target = control("| a | b |\n|---|--:|\n| 1 | 2 |\n| 3 | 4 |");
    let blocks = paragraphs(&target);

    assert_eq!(1, blocks.len());
    let grid = table_grid(&blocks[0]);
    assert_eq!(2, grid.column_definitions().count());
    assert_eq!(3, grid.row_definitions().count());
    assert_eq!(6, grid.children().count());
}

#[test]
fn a_table_past_its_limits_is_cut_and_says_so() {
    let _application = start();
    let columns = MAX_TABLE_COLUMNS + 10;
    let head = format!("|{}\n|{}\n", "a|".repeat(columns), "-|".repeat(columns));
    let rows = format!("|{}\n", "1|".repeat(columns)).repeat(MAX_TABLE_ROWS + 5);
    let target = control(&(head + &rows));
    let blocks = paragraphs(&target);

    let grid = table_grid(&blocks[0]);
    assert_eq!(MAX_TABLE_COLUMNS, grid.column_definitions().count());
    assert_eq!(MAX_TABLE_ROWS, grid.row_definitions().count());
    // The head is one of the rows kept, so six rows are left out.
    assert_eq!("6 more rows", text(&blocks[1]));
}

#[test]
fn only_safe_addresses_open() {
    for address in ["https://example.com", "HTTP://example.com", "mailto:a@example.com", "page.md", "#part", "a/b:c"] {
        assert!(is_safe_link(address), "{address}");
    }
    for address in ["javascript:alert(1)", "file:///etc/passwd", " JavaScript:x", "ms-settings:", "data:text/html,x"] {
        assert!(!is_safe_link(address), "{address}");
    }
}

#[test]
fn a_link_with_an_unsafe_address_is_text() {
    let _application = start();
    let target = control("[safe](https://example.com) and [bad](javascript:alert(1))");
    let blocks = paragraphs(&target);
    let links: Vec<Ref<Hyperlink>> =
        all_inlines(&blocks[0]).into_iter().filter_map(|inline| inline.cast::<Hyperlink>()).collect();

    assert_eq!(1, links.len());
    assert_eq!(Some("https://example.com".to_string()), links[0].navigate_uri());
    assert_eq!("safe and bad", text(&blocks[0]));
}

#[test]
fn a_handled_link_click_reaches_the_control() {
    let _application = start();
    let target = control("[safe](https://example.com)");
    let clicked = Rc::new(Cell::new(0));
    let count = clicked.clone();
    let _subscription = target.link_clicked(move |args| {
        count.set(count.get() + 1);
        args.set_handled(true);
    });
    let link = all_inlines(&paragraphs(&target)[0])
        .into_iter()
        .find_map(|inline| inline.cast::<Hyperlink>())
        .expect("the link");

    assert!(link.navigate());
    assert_eq!(1, clicked.get());
}

#[test]
fn html_is_shown_as_text() {
    let _application = start();
    let target = control("before <script>alert(1)</script> after");

    assert_eq!("before <script>alert(1)</script> after", text(&paragraphs(&target)[0]));
}

#[test]
fn an_image_without_a_resolver_is_its_alternative_text() {
    let _application = start();
    let target = control("![a *fine* picture](https://example.com/a.png)");
    let blocks = paragraphs(&target);

    assert_eq!("a fine picture", text(&blocks[0]));
    assert!(all_inlines(&blocks[0]).iter().all(|inline| inline.cast::<InlineUIContainer>().is_none()));
}

#[test]
fn the_resolver_is_asked_for_the_address_of_an_image() {
    let _application = start();
    let asked = Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = asked.clone();
    let target = MarkdownTextBlock::new();
    target.set_image_resolver(Some(Rc::new(move |address: &str| {
        seen.borrow_mut().push(address.to_string());
        None
    })));
    target.set_markdown(Some("![alt](pictures/a.png)"));

    assert_eq!(vec!["pictures/a.png".to_string()], *asked.borrow());
    assert_eq!("alt", text(&paragraphs(&target)[0]));
}

#[test]
fn deeply_nested_input_is_bounded() {
    let _application = start();
    // Quotes, lists and emphasis nested far past anything a person writes.
    let quotes = ">".repeat(20_000) + " deep";
    let lists: String = (0..2_000).map(|depth| " ".repeat(depth * 2) + "- x\n").collect();
    let emphasis = "*a **b ".repeat(5_000);
    let links = "[".repeat(20_000) + "x" + &"](u)".repeat(20_000);

    for markdown in [quotes, lists, emphasis, links] {
        let target = control(&markdown);
        for block in paragraphs(&target) {
            assert!(span_depth(&block) <= MAX_INLINE_DEPTH);
        }
    }
}

#[test]
fn a_new_text_replaces_the_document() {
    let _application = start();
    let target = control("one\n\ntwo");
    assert_eq!(2, paragraphs(&target).len());

    target.set_markdown(Some("three"));
    assert_eq!(1, paragraphs(&target).len());

    target.set_markdown(None);
    assert!(paragraphs(&target).is_empty());
}

#[test]
fn web_and_mail_addresses_in_text_become_links() {
    let _application = start();
    let target = control("See https://example.com/a_(b), www.example.org. or me@example.com!");
    let blocks = paragraphs(&target);
    let found: Vec<Option<String>> = links(&blocks[0]).iter().map(|link| link.navigate_uri()).collect();

    assert_eq!(
        vec![
            Some("https://example.com/a_(b)".to_string()),
            Some("http://www.example.org".to_string()),
            Some("mailto:me@example.com".to_string()),
        ],
        found
    );
    assert_eq!("See https://example.com/a_(b), www.example.org. or me@example.com!", text(&blocks[0]));
}

#[test]
fn the_autolink_rules_of_github_hold() {
    let found = |text: &str| find_autolink(text).map(|link| text[link.start..link.end].to_string());

    assert_eq!(Some("www.commonmark.org".to_string()), found("Visit www.commonmark.org."));
    assert_eq!(Some("www.google.com/search?q=Markup+(business)".to_string()), found("www.google.com/search?q=Markup+(business))"));
    assert_eq!(Some("https://example.com".to_string()), found("(https://example.com)"));
    assert_eq!(Some("foo@bar.baz".to_string()), found("foo@bar.baz"));
    assert_eq!(Some("http://a.b.c".to_string()), found("http://a.b.c&amp;"));
    // No period in the domain, an underscore in its last segments, a word before the address.
    assert_eq!(None, found("http://localhost/page"));
    assert_eq!(None, found("www.a_b.c_d"));
    assert_eq!(None, found("xhttps://example.com"));
    assert_eq!(None, found("a@b"));
}

#[test]
fn an_address_inside_a_link_or_code_stays_text() {
    let _application = start();
    let target = control("[go to https://example.com](https://example.org) `www.example.com`");
    let found: Vec<Option<String>> = links(&paragraphs(&target)[0]).iter().map(|link| link.navigate_uri()).collect();

    assert_eq!(vec![Some("https://example.org".to_string())], found);
}

#[test]
fn footnotes_are_numbered_and_listed_at_the_end() {
    let _application = start();
    let target = control("First[^b] and second[^a].\n\n[^a]: Note a.\n[^b]: Note b.\n\nAfter.");
    let lines: Vec<String> = paragraphs(&target).iter().map(|block| text(block)).collect();

    assert_eq!("First[1] and second[2].", lines[0]);
    assert_eq!("After.", lines[1]);
    // A thematic break, then the notes by number.
    assert_eq!(vec!["1. Note b.".to_string(), "2. Note a.".to_string()], lines[3..].to_vec());
    let reference = all_inlines(&paragraphs(&target)[0])
        .into_iter()
        .filter_map(|inline| inline.cast::<Run>())
        .find(|run| run.text().as_deref() == Some("[1]"))
        .expect("the reference");
    assert_eq!(FontVariants::Superscript, Typography::get_variants(&reference));
}

#[test]
fn an_alert_has_its_title() {
    let _application = start();
    let target = control("> [!WARNING]\n> Mind the gap.");
    let lines: Vec<String> = paragraphs(&target).iter().map(|block| text(block)).collect();

    assert_eq!(vec!["Warning", "Mind the gap."], lines);
    assert!(paragraphs(&target)[1].left_indent() > 0.0);
}

#[test]
fn an_html_block_is_text_line_by_line() {
    let _application = start();
    let target = control("<div>\n<b>bold</b>\n</div>");

    assert_eq!("<div>\u{b}<b>bold</b>\u{b}</div>", text(&paragraphs(&target)[0]));
}

#[test]
fn the_highlighter_colours_the_tokens_of_a_fenced_block() {
    let _application = start();
    let asked = Rc::new(RefCell::new(Vec::new()));
    let seen = asked.clone();
    let red = Color::from_argb(0xFF, 0xFF, 0, 0);
    let target = MarkdownTextBlock::new();
    target.set_code_highlighter(Some(Rc::new(move |language: &str, code: &str| {
        seen.borrow_mut().push((language.to_string(), code.to_string()));
        vec![MarkdownCodeToken::new(0..2, Some(red)), MarkdownCodeToken::new(1..4, Some(red))]
    })));
    target.set_markdown(Some("```rust title\nfn a() {}\nb\n```\n\n    indented"));

    assert_eq!(vec![("rust".to_string(), "fn a() {}\nb".to_string())], *asked.borrow());
    let runs: Vec<Ref<Run>> = paragraphs(&target)[0]
        .inlines()
        .snapshot()
        .iter()
        .filter_map(|inline| inline.cast::<Run>())
        .collect();
    let texts: Vec<String> = runs.iter().map(|run| run.text().unwrap_or_default()).collect();
    // The overlapping second token is left out.
    assert_eq!(vec!["fn", " a() {}", "b"], texts);
    let brush = runs[0].foreground().expect("the token colour");
    assert_eq!(Some(red), brush.as_any().downcast_ref::<ImmutableSolidColorBrush>().map(|solid| solid.color()));
    assert_eq!("indented", text(&paragraphs(&target)[1]));
}

struct RecordingCommand(RefCell<Vec<String>>);

impl ICommand for RecordingCommand {
    fn can_execute(&self, _parameter: Option<&BoxedValue>) -> bool {
        true
    }
    fn execute(&self, parameter: Option<&BoxedValue>) {
        let address = parameter.and_then(|value| value.as_any().downcast_ref::<String>().cloned());
        self.0.borrow_mut().push(address.unwrap_or_default());
    }
    fn can_execute_changed(&self, _handler: Rc<dyn Fn()>) -> Subscription {
        Subscription::new(Disposable::empty())
    }
}

#[test]
fn a_link_runs_the_link_command_with_its_address() {
    let _application = start();
    let target = control("[page](docs/page.md)");
    let command = Rc::new(RecordingCommand(RefCell::new(Vec::new())));
    target.set_link_command(Some(command.clone()));
    let link = links(&paragraphs(&target)[0]).pop().expect("the link");

    assert!(link.navigate());
    assert_eq!(vec!["docs/page.md".to_string()], *command.0.borrow());
}

#[test]
fn headings_have_their_level_for_automation() {
    let _application = start();
    let target = control("# One\n\ntext\n\n### Three");
    let peer = ControlAutomationPeer::create_peer_for_element(&target);
    let headings: Vec<(String, i32)> = peer
        .get_children()
        .iter()
        .filter(|child| child.cast::<MarkdownHeadingAutomationPeer>().is_some())
        .map(|child| (child.get_name(), child.get_heading_level()))
        .collect();

    assert_eq!(vec![("One".to_string(), 1), ("Three".to_string(), 3)], headings);
    assert_eq!(AutomationControlType::Text, peer.get_children()[0].get_automation_control_type());

    target.set_markdown(Some("## Two"));
    let headings: Vec<i32> = peer.get_children().iter().map(|child| child.get_heading_level()).collect();
    assert_eq!(vec![2], headings);
}

#[test]
fn the_brushes_of_the_control_style_code_quotes_and_tables() {
    let _application = start();
    let target = control("`code`\n\n> quote\n\n| a |\n|---|\n| 1 |");
    let green: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(0xFF, 0, 0x80, 0)));
    target.set_code_background(Some(green.clone()));
    target.set_quote_foreground(Some(green.clone()));
    target.set_table_border_brush(Some(green.clone()));
    let blocks = paragraphs(&target);

    let code = all_inlines(&blocks[0]).into_iter().find_map(|inline| inline.cast::<Run>()).expect("the code");
    assert!(code.background().is_some_and(|brush| Rc::ptr_eq(&brush, &green)));
    assert!(blocks[1].foreground().is_some_and(|brush| Rc::ptr_eq(&brush, &green)));
    let frame = table_grid(&blocks[2]).parent().and_then(|parent| parent.cast::<Border>()).expect("the frame");
    assert!(frame.border_brush().is_some_and(|brush| Rc::ptr_eq(&brush, &green)));
}

#[test]
fn every_theme_document_gives_the_control_its_theme() {
    let _application = start();
    FerroRuntimeXamlLoader::register();
    for theme in ["Fluent", "Simple", "WinUI", "MacOS", "Material"] {
        let xaml = format!(
            "<Styles xmlns=\"https://github.com/ferroui\">\
               <StyleInclude Source=\"ferres://FerroUI.Controls.Markdown/Themes/{theme}/{theme}.xaml\" />\
             </Styles>"
        );
        let mut configuration = RuntimeXamlLoaderConfiguration::new();
        configuration.local_assembly = Some(&ASSEMBLY);
        let loaded = FerroRuntimeXamlLoader::load_document(RuntimeXamlLoaderDocument::new(&xaml), Some(configuration))
            .unwrap_or_else(|error| panic!("{theme}.xaml failed to load: {}", error.message()));
        let styles = from_markup_value::<Ref<Styles>>(&Some(loaded)).expect("a Styles");
        let style: Rc<dyn IStyle> = styles.clone().into();
        let application = Application::current().expect("the application");
        application.styles().add(style.clone());

        let target = control("text");
        let window = ferroui_controls::Window::new();
        window.set_content(Some(ferroui_controls::Control::boxed(&target)));
        window.show();
        window.update_layout();
        assert_eq!(TextWrapping::Wrap, target.text_wrapping(), "{theme}");
        window.close();
    }
}

#[test]
fn the_theme_classes_build_their_documents() {
    let _application = start();
    let styles = [
        crate::MarkdownTextBlockFluentTheme::new().as_style(),
        crate::MarkdownTextBlockSimpleTheme::new().as_style(),
        crate::MarkdownTextBlockWinUITheme::new().as_style(),
        crate::MarkdownTextBlockMacOSTheme::new().as_style(),
        crate::MarkdownTextBlockMaterialTheme::new().as_style(),
    ];
    let application = Application::current().expect("the application");
    for style in styles {
        application.styles().add(style);
        let target = control("text");
        let window = ferroui_controls::Window::new();
        window.set_content(Some(ferroui_controls::Control::boxed(&target)));
        window.show();
        window.update_layout();
        assert_eq!(TextWrapping::Wrap, target.text_wrapping());
        window.close();
    }
}
