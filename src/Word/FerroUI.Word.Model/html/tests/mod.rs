//! Pages in the style of the programs that make them.

mod programs;
mod trips;

use super::*;
use crate::edit::{Editor, Fragment, PasteMode, Selection};
use crate::props::*;
use crate::resolve::{CellFormat, ListCounters, Resolver};
use crate::tests::{document, paragraphs};
use crate::*;
use std::sync::Arc;

fn of(page: &str) -> Document {
    read(page, None)
}

/// What a document shows, a line for each paragraph: the name of its style where that is not
/// the usual one, its number, and its text, with `*` around bold text, `/` around italic and `_`
/// around underlined text, and `<address>` in front of links. Cells are in `|`.
fn outline(document: &Document) -> Vec<String> {
    let resolver = Resolver::new(document);
    let mut outline = Outline {
        resolver: &resolver,
        counters: ListCounters::default(),
        lines: Vec::new(),
    };
    outline.blocks(&document.body().blocks, None);
    outline.lines
}

struct Outline<'r> {
    resolver: &'r Resolver,
    counters: ListCounters,
    lines: Vec<String>,
}

impl Outline<'_> {
    fn blocks(&mut self, blocks: &[Arc<Block>], cell: Option<&Arc<CellFormat>>) {
        for block in blocks {
            match &**block {
                Block::Paragraph(paragraph) => {
                    let line = self.paragraph(paragraph, cell);
                    self.lines.push(line);
                }
                Block::Table(table) => {
                    let props = self.resolver.table(&table.props);
                    for (index, row) in table.rows.iter().enumerate() {
                        let from = self.lines.len();
                        for (at, cell) in row.cells.iter().enumerate() {
                            self.lines.push("|".into());
                            let format = self.resolver.cell_of(table, &props, index, at);
                            self.blocks(&cell.blocks, Some(&format));
                        }
                        let cells = self.lines.split_off(from).join(" ");
                        self.lines.push(format!("{cells} |"));
                    }
                }
                Block::Other(_) => {}
            }
        }
    }

    fn paragraph(&mut self, paragraph: &Paragraph, cell: Option<&Arc<CellFormat>>) -> String {
        let format = self.resolver.paragraph(&paragraph.props, cell);
        let mut line = String::new();
        if let Some(style) = &paragraph.props.style {
            let style = self.resolver.styles().get(style).unwrap();
            line = format!("[{}] ", style.name);
        }
        if let Some((list, level)) = format.list {
            let label = self.counters.label(self.resolver, list, level).unwrap();
            line.push_str(&format!("{}{label} ", "  ".repeat(level.into())));
        }
        let mut address = None;
        for (start, run) in paragraph.spans() {
            let props = self.resolver.run(&run.props, &format);
            let link = Wrap::chain(run.wrap.as_ref()).find_map(|wrap| match &wrap.kind {
                WrapKind::Hyperlink(link) => {
                    let anchor = link.anchor.as_ref().map(|anchor| format!("#{anchor}"));
                    Some(link.target.as_ref().map(ToString::to_string).or(anchor)?)
                }
                _ => None,
            });
            if link != address {
                if let Some(link) = &link {
                    line.push_str(&format!("<{link}>"));
                }
                address = link;
            }
            let text = match run.content.object().map(|object| &**object) {
                Some(Object::Drawing(_)) => "{drawing}".into(),
                Some(Object::Note { .. }) => "{note}".into(),
                Some(Object::Equation(_)) => "{equation}".into(),
                Some(Object::FieldBegin(_)) => "{".into(),
                Some(Object::FieldSeparator) => ":".into(),
                Some(Object::FieldEnd) => "}".into(),
                Some(_) => "{}".into(),
                None => {
                    String::from_utf16_lossy(&paragraph.text[start..start + run.length as usize])
                }
            };
            let is_lined = address.is_none()
                && props
                    .underline
                    .is_some_and(|line| line.kind != UnderlineKind::None);
            let marks: String = [
                (props.bold == Some(true), '*'),
                (props.italic == Some(true), '/'),
                (is_lined, '_'),
            ]
            .into_iter()
            .filter_map(|(is_on, mark)| is_on.then_some(mark))
            .collect();
            let back: String = marks.chars().rev().collect();
            line.push_str(&format!("{marks}{text}{back}"));
        }
        line
    }
}

fn props(document: &Document, index: usize) -> ParagraphProps {
    let resolver = Resolver::new(document);
    let props = &paragraphs(document)[index].props;
    resolver.paragraph(props, None).props.clone()
}

/// The properties of a part of the text, with all that the styles say.
fn look(document: &Document, text: &str) -> RunProps {
    let resolver = Resolver::new(document);
    for paragraph in paragraphs(document) {
        let format = resolver.paragraph(&paragraph.props, None);
        for (start, run) in paragraph.spans() {
            let own = &paragraph.text[start..start + run.length as usize];
            if String::from_utf16_lossy(own).contains(text) {
                return (*resolver.run(&run.props, &format)).clone();
            }
        }
    }
    panic!("no {text:?} in {:?}", document.body().plain_text());
}

fn shows(border: &Option<Border>) -> bool {
    border.as_ref().is_some_and(Border::is_visible)
}

fn table(document: &Document) -> &Table {
    document
        .body()
        .blocks
        .iter()
        .find_map(|block| block.table())
        .unwrap()
}

fn drawings(document: &Document) -> Vec<&Drawing> {
    let mut all = Vec::new();
    for paragraph in paragraphs(document) {
        for run in &paragraph.runs {
            if let Some(Object::Drawing(drawing)) = run.content.object().map(|object| &**object) {
                all.push(drawing);
            }
        }
    }
    all
}

/// A picture with one grey point.
const DOT: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGNoAAAAggCBd81ytgAAAABJRU5ErkJggg==";

#[test]
fn text_has_its_elements() {
    let document = of(concat!(
        "<!DOCTYPE html><title>A  page</title><body><h1>Title</h1>\n\n<p>One   <b>bold</b> <i>it<b>both</b></i>\n",
        "<u>line</u> &amp; &eacute;&#8212;<p>Two<br>lines<hr><h3>Sub</h3>",
        "<pre>a  b\n  c</pre><blockquote>Said</blockquote><script>alert('<p>no')</script>",
    ));
    assert_eq!(
        outline(&document),
        [
            "[heading 1] *Title*",
            "One *bold* /it/*/both/* _line_ & é—",
            "Two\nlines",
            "",
            "[heading 3] *Sub*",
            "[HTML Preformatted] a  b\n  c",
            "Said",
        ]
        .map(|line| line.replace('\n', &char::from(chars::LINE_BREAK as u8).to_string()))
    );
    assert_eq!(document.core.title.as_deref(), Some("A page"));
    let borders = props(&document, 3).borders.unwrap();
    assert!(shows(&borders.bottom) || shows(&borders.top));
    assert_eq!(
        look(&document, "a  b").font_ascii,
        Some(FontRef::Name("Courier New".into()))
    );
    assert_eq!(props(&document, 6).indent_start, Some(600));
}

#[test]
fn css_decides_how_text_looks() {
    let document = of(concat!(
        "<style>p { color: navy } .big { font-size: 1.5em; font-family: 'Gill Sans', serif }\n",
        "#one { text-align: center; margin: 6pt 1in 12pt 0.5in; text-indent: -18pt; line-height: 2 }\n",
        "div p.big > em { font-style: normal; color: rgb(10% 20% 30%) } p.big { color: #c00 }\n",
        "@media screen { p { color: green } } @media print { p { color: red } } @media (max-width: 10px) { p { color: red } }</style>",
        "<div><p id=one class=big>A<em>b</em></p></div><p>c<span style='color:hsl(0,100%,50%);",
        "background:yellow;text-transform:uppercase;letter-spacing:1pt'>d</span>",
        "<sub>e</sub><sup>f</sup><s>g</s><small>h</small><font size=5 color=teal face=Arial>i</font>",
    ));
    let one = props(&document, 0);
    assert_eq!(one.justification, Some(Justification::Center));
    assert_eq!(
        (one.indent_start, one.indent_end, one.first_line),
        (Some(720), Some(1440), Some(-360))
    );
    // The larger of two distances between paragraphs counts.
    assert_eq!((one.before.unwrap_or(0), one.after), (0, Some(240)));
    let first = look(&document, "A");
    assert_eq!(first.color, Some(Color::Rgb([0xCC, 0, 0])));
    assert_eq!(first.size, Some(36));
    assert_eq!(first.font_ascii, Some(FontRef::Name("Gill Sans".into())));
    let inner = look(&document, "b");
    assert_eq!(inner.color, Some(Color::Rgb([26, 51, 77])));
    assert_ne!(inner.italic, Some(true));
    assert_eq!(look(&document, "c").color, Some(Color::Rgb([0, 128, 0])));
    let marked = look(&document, "d");
    assert_eq!(marked.color, Some(Color::Rgb([255, 0, 0])));
    assert_eq!(marked.highlight, Some(Highlight::Yellow));
    assert_eq!((marked.caps, marked.spacing), (Some(true), Some(20)));
    assert_eq!(
        look(&document, "e").vertical,
        Some(VerticalPosition::Subscript)
    );
    assert_eq!(
        look(&document, "f").vertical,
        Some(VerticalPosition::Superscript)
    );
    assert_eq!(look(&document, "g").strike, Some(true));
    assert!(look(&document, "h").size < Some(24));
    let font = look(&document, "i");
    assert_eq!(
        (font.size, font.color),
        (Some(36), Some(Color::Rgb([0, 128, 128])))
    );
}

#[test]
fn lists_have_their_numbers() {
    let document = of(concat!(
        "<ul><li>a<ul><li>b</ul><li>c</ul>",
        "<ol start=3 type=A><li>d<ol><li>e<li>f</ol><li value=9>g</ol>",
        "<ol style='list-style-type: lower-roman'><li><p>h</p><p>more</p><li>i</ol>",
        "<ul style='list-style:none'><li>j</ul>",
    ));
    let lines = outline(&document);
    let all: Vec<&str> = lines
        .iter()
        .map(|line| line.trim_start_matches("[List Paragraph] "))
        .collect();
    assert_eq!(
        all[3..],
        ["C. d", "  1. e", "  2. f", "I. g", "i. h", "more", "ii. i", "j"]
    );
    assert!(all[0].ends_with(" a") && all[1].starts_with("  ") && all[1].ends_with(" b"));
    assert_ne!(
        all[0].trim_end_matches(" a"),
        all[1].trim().trim_end_matches(" b")
    );
    // The text in an item is under the one behind the number.
    assert_eq!(props(&document, 3).indent_start, Some(720));
    assert_eq!(props(&document, 4).indent_start, Some(1440));
    assert_eq!(props(&document, 8).indent_start, Some(720));
    assert_eq!(props(&document, 3).first_line, Some(-360));
}

#[test]
fn tables_have_spans_widths_and_borders() {
    let document = of(concat!(
        "<table border=1 width=400 cellpadding=8 bgcolor=#eeeeee><caption>Cap</caption>",
        "<col width=100><col span=2><thead><tr><th>a<th colspan=2>b</thead><tr><td rowspan=2>x",
        "<td style='background:#0f0;vertical-align:middle;border:2pt dashed red'>c<td>d",
        "<tr><td colspan=2><table><tr><td>in</table></table>after",
    ));
    assert_eq!(
        outline(&document),
        [
            "Cap",
            "| *a* | *b* |",
            "| x | c | d |",
            "|  | | in |  |",
            "after"
        ]
    );
    let table = table(&document);
    assert_eq!(table.grid.iter().sum::<i32>(), 6000);
    assert_eq!(table.grid[0], 1500);
    let cell = |row: usize, cell: usize| &table.rows[row].cells[cell].props;
    assert_eq!(cell(1, 0).vertical_merge, Some(CellMerge::Restart));
    assert_eq!(cell(2, 0).vertical_merge, Some(CellMerge::Continue));
    assert_eq!(cell(0, 1).span(), 2);
    assert_eq!(cell(1, 1).vertical_align, Some(VerticalAlign::Center));
    assert_eq!(cell(1, 1).shading.unwrap().fill, Color::Rgb([0, 255, 0]));
    let border = cell(1, 1).borders.as_ref().unwrap().top.clone().unwrap();
    assert_eq!((border.size, border.color), (16, Color::Rgb([255, 0, 0])));
    assert_eq!(border.kind, BorderKind::Dashed);
    assert_eq!(table.rows[0].props.header, Some(true));
    assert_eq!(table.rows[1].props.header, None);
}

#[test]
fn links_lead_out_and_to_places() {
    let document = of(concat!(
        "<base href='https://example.org/dir/'><p><a href='page?a=1&amp;b=2' title=Tip>out</a> ",
        "<a href=#there>in</a> <a name=x></a><a href='javascript:alert(1)'>no</a>",
        "<h2 id=there>There</h2>",
    ));
    let lines = outline(&document);
    assert!(
        lines[0].starts_with("<https://example.org/dir/page?a=1&b=2>out <#"),
        "{lines:?}"
    );
    assert!(lines[0].ends_with(">in no"), "{lines:?}");
    let name = lines[0]
        .split("<#")
        .nth(1)
        .unwrap()
        .split('>')
        .next()
        .unwrap();
    let marks: Vec<_> = paragraphs(&document)[1]
        .points
        .iter()
        .filter_map(|point| match &point.kind {
            PointKind::BookmarkStart { name, .. } => Some(name.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(marks, [name]);
    assert_eq!(
        look(&document, "out").underline.unwrap().kind,
        UnderlineKind::Single
    );
}

#[test]
fn linked_pictures_are_links() {
    let mut editor = Editor::new(of(&format!("<p><img src='{DOT}' width=48 height=24>")));
    let at = editor.document().drawings(StoryId::BODY)[0].0.clone();
    editor.select(Selection::new(at.clone(), at.with_offset(1)));
    let mut link = Hyperlink::to("https://example.com/a#b");
    link.tooltip = Some("Tip".into());
    assert!(editor.set_link(&link, None));
    let page = write(editor.document(), &Options::default());
    assert!(
        page.contains("<a href=\"https://example.com/a#b\" title=\"Tip\""),
        "{page}"
    );
    assert_eq!(outline(&of(&page)), ["<https://example.com/a#b>{drawing}"]);
}

#[test]
fn pictures_come_from_their_addresses() {
    let asked = std::cell::RefCell::new(Vec::new());
    let (data, kind) = data::from_address(DOT).unwrap();
    let get = |address: &str| {
        asked.borrow_mut().push(address.to_owned());
        (address == "a.png").then(|| (data.clone(), kind.clone()))
    };
    let page = format!(
        "<p><img src='{DOT}' width=48 height=24 alt=Dot>x<img src=a.png><img src=a.png><img src=b.png alt='not there'><img src=c.png><img src=d.gif width=1 height=1>",
    );
    let document = read(&page, Some(&get));
    assert_eq!(
        outline(&document),
        ["{drawing}x{drawing}{drawing}not there"]
    );
    assert_eq!(*asked.borrow(), ["a.png", "b.png", "c.png"]);
    let all = drawings(&document);
    assert_eq!((all[0].width, all[0].height), (457_200, 228_600));
    assert_eq!(all[0].description, "Dot");
    assert_eq!((all[1].width, all[1].height), (9525, 9525));
    // The same picture is there once.
    assert_eq!(
        document
            .resources
            .iter()
            .filter(|resource| !resource.external)
            .count(),
        1
    );
    // Without anybody to ask, the text is there.
    assert_eq!(outline(&of("<img src=a.png alt=text>")), ["text"]);
}

#[test]
fn equations_come_back() {
    let page = "<p>x <math><mfrac><mn>1</mn><msup><mi>b</mi><mn>2</mn></msup></mfrac></math>";
    let document = of(page);
    assert_eq!(outline(&document), ["x {equation}"]);
    let again = write(&document, &Options::default());
    let plain = again.split("<math").nth(1).unwrap();
    for part in ["<mfrac>", "<msup>", ">b<", ">2<"] {
        assert!(plain.contains(part), "{plain}");
    }
    assert_eq!(outline(&of(&again)), ["x {equation}"]);
}

#[test]
fn broken_pages_give_what_can_be_read() {
    let pages = [
        ("<p>a<b>b<i>c</b>d</i>e", "a*b**/c/*/d/e"),
        ("</p></div>a</span><td>b", "ab"),
        ("<table><tr><td>a<table><td>b", "| a | b |  |"),
        ("<table>x<tr>y<td>a</table>", "xy | a |"),
        ("<ul>a<li>b</ul></ul></ul>", "a"),
        ("a<!-- b", "a"),
        ("a<style>b", "a"),
        ("a &amp b &nosuch; &#x110000; &#0;", "a & b"),
        (
            "<p style='margin:1e999pt;font-size:-5px;line-height:0'>a",
            "a",
        ),
        ("<td colspan=999999999 rowspan=99999999>a", "a"),
        ("<ol start=99999999999999><li value=-5>a", "a"),
    ];
    for (page, start) in pages {
        let document = of(page);
        let lines = outline(&document).join(" ");
        let text =
            lines.trim_start_matches(|char: char| !char.is_ascii_alphabetic() && char != '|');
        assert!(
            text.contains(start) || lines.contains(start),
            "{page}: {lines}"
        );
        let _ = write(&document, &Options::default());
        let _ = docx::write_bytes(&document, docx::SaveOptions::default()).unwrap();
    }
    for name in [
        "div",
        "b",
        "span style='margin:1pt'",
        "ul><li",
        "table><tr><td",
        "blockquote",
        "a href=x",
    ] {
        let page = format!("{}x", format!("<{name}>").repeat(20_000));
        let document = of(&page);
        assert!(document.body().plain_text().contains('x'), "{name}");
        let _ = write(&document, &Options::default());
    }
    let whole = include_str!("word.html");
    let ends = whole.char_indices().map(|(at, _)| at).step_by(7);
    for end in ends {
        let _ = of(&whole[..end]);
    }
}

#[test]
fn the_clipboard_of_windows_has_a_header() {
    let data = to_clipboard("<p>é</p>");
    let text = String::from_utf8(data.clone()).unwrap();
    let number = |name: &str| -> usize {
        let value = text.split(&format!("\r\n{name}:")).nth(1).unwrap();
        value[..10].parse().unwrap()
    };
    assert!(text.starts_with("Version:0.9\r\nStartHTML:"));
    assert!(text[number("StartHTML")..].starts_with("<!DOCTYPE html>"));
    assert_eq!(number("EndHTML"), data.len());
    assert_eq!(
        &text[number("StartFragment")..number("EndFragment")],
        "<p>é</p>"
    );
    assert!(from_clipboard(&data).contains("<!--StartFragment--><p>é</p><!--EndFragment-->"));

    // The content of a page is what its body has, or what it says.
    let of_page = to_clipboard("<html><BODY class='>'>a</body></html>");
    let text = from_clipboard(&of_page);
    assert_eq!(
        text,
        "<html><BODY class='>'><!--StartFragment-->a<!--EndFragment--></body></html>"
    );
    assert_eq!(from_clipboard(&to_clipboard(&text)), text);

    // Others leave the comments out, have wrong numbers, or no header at all.
    let page = "<b>xyz</b>";
    let header = |end: &str| {
        format!("Version:1.0\nStartHTML:00000092\nEndHTML:{end}\nStartFragment:00000096\nEndFragment:00000098\n{page}\0")
    };
    let good = header("00000102");
    assert_eq!(good.find("<b>"), Some(92));
    assert_eq!(
        from_clipboard(good.as_bytes()),
        "<b>x<!--StartFragment-->yz<!--EndFragment--></b>"
    );
    assert_eq!(
        from_clipboard(header("99999999").as_bytes()),
        "<b>x<!--StartFragment-->yz<!--EndFragment--></b>"
    );
    assert!(
        from_clipboard(b"Version:0.9\r\nStartHTML:-1\r\nEndHTML:-1\r\n<i>a</i>")
            .contains("<i>a</i>")
    );
    assert_eq!(from_clipboard(page.as_bytes()), page);
    assert_eq!(from_clipboard(b""), "");
    assert_eq!(from_clipboard(b"Version:0.9"), "");
    for end in 0..good.len() {
        let _ = from_clipboard(&good.as_bytes()[..end]);
    }
}

/// The text of a paragraph into which something is pasted.
fn pasted(fragment: &Fragment) -> Vec<String> {
    let mut document = Document::blank();
    document.set_story(
        StoryId::BODY,
        Arc::new(Story {
            kind: StoryKind::Body,
            blocks: vec![Arc::new(Block::Paragraph(Paragraph::new("<>")))],
        }),
    );
    let mut editor = Editor::new(document);
    let place = Position::new(StoryId::BODY, Path::top(0), 1);
    editor.select(edit::Selection::at(place));
    assert!(editor.paste(fragment, PasteMode::KeepSource));
    outline(editor.document())
}

#[test]
fn text_without_an_end_stays_in_its_paragraph() {
    let inline = |page: &str| {
        let fragment = Fragment::from_html(page, None);
        (fragment.is_whole(), pasted(&fragment))
    };
    let both = |is_whole: bool, lines: &[&str]| {
        (
            is_whole,
            lines.iter().map(ToString::to_string).collect::<Vec<_>>(),
        )
    };
    let mark = |page: &str| {
        format!("<html><body><!--StartFragment-->{page}<!--EndFragment--></body></html>")
    };
    assert_eq!(
        inline("<meta charset=utf-8><span>a <b>b</b></span>"),
        both(false, &["<a *b*>"])
    );
    assert_eq!(inline(&mark("a <b>b</b>")), both(false, &["<a *b*>"]));
    assert_eq!(inline(&mark("<p>a</p>")), both(true, &["<a", ">"]));
    assert_eq!(
        inline(&mark("<p>a</p><p>b</p>")),
        both(true, &["<a", "b", ">"])
    );
    assert_eq!(inline(&mark("<p>a</p>b")), both(false, &["<a", "b>"]));
    // The element around it was not copied with it.
    assert_eq!(
        inline("<h1>no <!--StartFragment--><i>a</i><!--EndFragment--> no</h1>"),
        both(false, &["<*/a/*>"])
    );
    assert_eq!(
        inline("<p>x<!--StartFragment-->a</p><p>b<!--EndFragment-->y</p>"),
        both(false, &["<a", "b>"])
    );
    // Browsers on a Mac.
    assert_eq!(
        inline("a<br class='Apple-interchange-newline'>"),
        both(true, &["<a", ">"])
    );
}

#[test]
fn fragments_go_through_both_formats() {
    let mut document = document(concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">one </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>bold</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>two</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>c</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"#,
    ));
    document.styles = Document::blank().styles;
    let at = |block: usize, offset: usize| Position::new(StoryId::BODY, Path::top(block), offset);
    let mut editor = Editor::new(document);
    for (from, to, is_whole, lines) in [
        (at(0, 2), at(0, 6), false, vec!["<e *bo*>"]),
        (at(0, 4), at(1, 2), false, vec!["<*bold*", "tw>"]),
        (at(0, 4), at(1, 0), true, vec!["<*bold*", ">"]),
        (at(1, 0), at(3, 0), false, vec!["<two", "| c |", ">"]),
    ] {
        editor.select(edit::Selection::new(from, to));
        let fragment = editor.copy().unwrap();
        let options = Options::default();
        let page = fragment.to_html(&options);
        let body = fragment.to_html(&Options {
            body_only: true,
            ..options
        });
        let data = to_clipboard(&page);
        let text = fragment.to_rtf();
        for (name, copy) in [
            ("itself", fragment.clone()),
            ("html", Fragment::from_html(&page, None)),
            ("body", Fragment::from_html(&body, None)),
            ("windows", Fragment::from_html(&from_clipboard(&data), None)),
            ("rtf", Fragment::from_rtf(&text).unwrap()),
        ] {
            assert_eq!(pasted(&copy), lines, "{name}: {page}");
            let has_end = copy.text().ends_with('\n') || copy.is_whole();
            assert!(!has_end || is_whole || lines.len() == 3, "{name}");
        }
    }
    assert!(Fragment::from_rtf(b"text").is_err());
}
