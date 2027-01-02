//! What word processors, mail programs and others write.

use super::*;

#[test]
fn word_pages_have_their_styles_lists_and_notes() {
    let document = of(include_str!("word.html"));
    let lines = outline(&document);
    let expected = [
        "[heading 1] Report heading",
        "Some text with *bold*, /italic words/ and mispelled ones   with spaces{note}.",
        "[List Paragraph] \u{F0B7} One",
        "[List Paragraph]   o Inner",
        "[List Paragraph] 1) First number",
        "[My Box] Boxed text { PAGE :3}",
        "| A1 | B1 |",
        "|  |",
        "",
        "\tAfter inserted and gone\u{C}",
        "Next page",
    ];
    assert_eq!(lines, expected.map(ToString::to_string));
    let resolver = Resolver::new(&document);
    let boxed = props(&document, 5);
    assert!(shows(&boxed.borders.unwrap().top));
    let style = resolver.styles().by_name("My Box").unwrap();
    assert_eq!(style.props.run.color, Some(Color::Rgb([0xC0, 0, 0])));
    let first = props(&document, 1);
    assert_eq!((first.after, first.line), (Some(160), Some(257)));
    let size = document.section.size();
    assert_eq!((size.width, size.height), (11_906, 16_838));
    let list = props(&document, 3);
    assert_eq!(
        (list.indent_start, list.first_line),
        (Some(1440), Some(-360))
    );
    // The note has its text, and the revisions their authors.
    let note = document
        .footnotes
        .iter()
        .find(|note| note.separator.is_none())
        .unwrap();
    assert_eq!(
        document.story(note.story).unwrap().plain_text().trim(),
        "The note."
    );
    let revision = paragraphs(&document)
        .into_iter()
        .flat_map(|paragraph| &paragraph.runs)
        .filter_map(|run| Wrap::chain(run.wrap.as_ref()).next())
        .find_map(|wrap| match &wrap.kind {
            WrapKind::Revision(revision) => Some(revision.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(revision.kind, RevisionKind::Inserted);
    assert_eq!(&*revision.author.name, "Some Body");
    let table = table(&document);
    assert_eq!(table.grid, [4508, 4508]);
    assert_eq!(
        table.rows[0].cells[1].props.shading.unwrap().fill,
        Color::Rgb([0xFF, 0xC0, 0])
    );
}

#[test]
fn google_docs_come_as_they_look() {
    let page = include_str!("docs.html");
    let fragment = Fragment::from_html(page, None);
    assert!(fragment.is_whole());
    let document = fragment.document();
    let lines = outline(document);
    let text: Vec<&str> = lines
        .iter()
        .map(|line| line.trim_start_matches("[List Paragraph] "))
        .collect();
    assert_eq!(text[0], "[heading 1] Plan for the week");
    assert_eq!(text[1], "Plain and */_marked_/*  text, x2");
    let items: Vec<&str> = text
        .iter()
        .filter(|line| line.contains("Milk") || line.contains("Half") || line.contains("Bread"))
        .copied()
        .collect();
    assert_eq!(items.len(), 3, "{text:?}");
    assert!(items[1].starts_with("  ") && !items[0].starts_with(' ') && !items[2].starts_with(' '));
    assert!(text.contains(&"| Day | Work |"), "{text:?}");
    assert_eq!(text.last(), Some(&"<https://example.org/x>link text"));
    let plain = look(document, "Plain");
    assert_eq!(plain.size, Some(22));
    assert_eq!(plain.font_ascii, Some(FontRef::Name("Arial".into())));
    // What everything has is not stated at the text.
    let own = &paragraphs(document)[1].runs[0].props;
    assert_eq!((own.bold, own.color, own.shading), (None, None, None));
    assert_eq!(look(document, "marked").highlight, Some(Highlight::Yellow));
    assert_eq!(
        look(document, "2").vertical,
        Some(VerticalPosition::Superscript)
    );
    let first = props(document, 1);
    assert_eq!(
        (first.before.unwrap_or(0), first.after.unwrap_or(0)),
        (0, 0)
    );
    assert_eq!(table(document).grid.iter().sum::<i32>(), 9360);
}

#[test]
fn libre_office_pages_come_as_they_look() {
    let document = of(include_str!("office.html"));
    let lines = outline(&document);
    let text: Vec<&str> = lines
        .iter()
        .map(|line| line.trim_start_matches("[List Paragraph] "))
        .collect();
    assert_eq!(
        text,
        [
            "[heading 1] *Garden notes*",
            "Rain on *Monday*, then sun and wind.",
            "1. Dig",
            "2. Plant",
            "  a. Beans",
            "| Bed |  |",
            "",
            "Seen{note} there",
        ]
    );
    assert_eq!(look(&document, "wind").size, Some(20));
    assert_eq!(look(&document, "sun").color, Some(Color::Rgb([255, 0, 0])));
    let table = table(&document);
    assert_eq!(table.props.width, Some(Measure::Percent(5000)));
    assert_eq!(table.grid[0], table.grid[1]);
    let borders = table.rows[0].cells[0].props.borders.clone().unwrap();
    assert!(shows(&borders.top));
    assert!(!shows(&borders.right));
    assert_eq!(props(&document, 8).page_break_before, Some(true));
    let size = document.section.size();
    assert_eq!((size.width, size.height), (11_906, 16_838));
    let note = &document
        .footnotes
        .iter()
        .find(|note| note.separator.is_none())
        .unwrap();
    assert_eq!(
        document.story(note.story).unwrap().plain_text().trim(),
        "By the gate"
    );
}

#[test]
fn mails_come_as_they_look() {
    let document = of(include_str!("mail.html"));
    let lines = outline(&document);
    assert_eq!(
        lines,
        [
            "Hello Ada,",
            "",
            "see below.",
            "*From:* Grace <grace@example.org>\u{B}*Subject:* Lunch",
            "At noon?",
            "",
            "Grace",
            "Where?",
        ]
    );
    let line = props(&document, 3).borders.unwrap();
    assert!(shows(&line.top));
    assert!(!shows(&line.left));
    let quote = props(&document, 7);
    assert!(shows(&quote.borders.unwrap().left));
    assert!(quote.indent_start > Some(50));
}

#[test]
fn spreadsheets_come_as_tables() {
    let page = concat!(
        "<html xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><head><meta name=Generator content=\"Microsoft Excel 15\"><style><!--table\n",
        "\t{mso-displayed-decimal-separator:\"\\.\";}\ntd\n\t{padding-top:1px;padding-right:1px;padding-left:1px;mso-ignore:padding;color:black;",
        "font-size:11.0pt;font-family:Calibri, sans-serif;text-align:general;vertical-align:bottom;border:none;white-space:nowrap;}\n",
        ".xl65\n\t{font-weight:700;text-align:center;border:.5pt solid windowtext;background:#FFF2CC;mso-pattern:black none;}\n--></style></head>",
        "<body link=\"#0563C1\"><table border=0 cellpadding=0 cellspacing=0 width=128 style='border-collapse:collapse;width:96pt'>",
        "<!--StartFragment--><col width=64 span=2 style='width:48pt'><tr height=20 style='height:15.0pt'>",
        "<td height=20 class=xl65 width=64 style='height:15.0pt;width:48pt'>Sum</td><td align=right width=64 style='width:48pt'>12.5</td></tr>",
        "<!--EndFragment--></table></body></html>",
    );
    let fragment = Fragment::from_html(page, None);
    assert!(!fragment.is_whole());
    let document = fragment.document();
    assert_eq!(outline(document), ["| *Sum* | 12.5 |", ""]);
    let table = table(document);
    assert_eq!(table.grid, [960, 960]);
    let props = &table.rows[0].cells[0].props;
    assert!(shows(&props.borders.as_ref().unwrap().top));
    assert_eq!(props.shading.unwrap().fill, Color::Rgb([0xFF, 0xF2, 0xCC]));
    let all = paragraphs(document);
    assert_eq!(all[1].props.justification, Some(Justification::End));
}
