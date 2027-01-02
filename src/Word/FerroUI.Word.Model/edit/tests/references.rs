//! Citations, lists of sources and tables of authorities.

use super::*;
use crate::cite::{Citation, CitationStyle};
use crate::docx::{read_bytes, write_bytes, SaveOptions};
use crate::{CitedSource, Contributors, SourceKind, Sources};

fn source(kind: SourceKind, tag: &str, names: &str, fields: &[(&str, &str)]) -> CitedSource {
    let mut source = CitedSource::new(kind, tag);
    source.set_contributors(kind.author_role(), &Contributors::parse(names));
    for (field, text) in fields {
        source.set(field, text);
    }
    source
}

/// A book, a section of one, an article and a page of the web.
fn sources() -> Sources {
    let mut sources = Sources::default();
    sources.style = Some(CitationStyle::Apa);
    sources.list = vec![
        source(
            SourceKind::Book,
            "Dow01",
            "Downing, Alice Mary; Byrne, Carl",
            &[
                ("Title", "Small Gardens"),
                ("Year", "2001"),
                ("City", "Cork"),
                ("Publisher", "Green Press"),
                ("Edition", "2"),
            ],
        ),
        source(
            SourceKind::BookSection,
            "Ash99",
            "Ash, Bo",
            &[
                ("Title", "Ponds"),
                ("BookTitle", "Water Around Houses"),
                ("Year", "1999"),
                ("Pages", "10-19"),
                ("City", "Oslo"),
                ("Publisher", "Fjord"),
            ],
        ),
        source(
            SourceKind::JournalArticle,
            "Cole10",
            "Cole, Dee",
            &[
                ("Title", "Do Frogs Sleep?"),
                ("JournalName", "Pond Letters"),
                ("Year", "2010"),
                ("Volume", "7"),
                ("Issue", "3"),
                ("Pages", "44"),
            ],
        ),
        source(
            SourceKind::WebSite,
            "Web1",
            "",
            &[
                ("Title", "Frogs at Night"),
                ("InternetSiteTitle", "Pond Site"),
                ("YearAccessed", "2024"),
                ("MonthAccessed", "5"),
                ("DayAccessed", "3"),
                ("URL", "https://example.com/frogs"),
            ],
        ),
    ];
    sources
}

fn entry(style: CitationStyle, tag: &str) -> String {
    let mut sources = sources();
    sources.style = Some(style);
    let source = sources.get(tag).unwrap();
    sources.entry(source).text()
}

#[test]
fn every_style_writes_a_book_its_own_way() {
    let expected = [
        (
            CitationStyle::Apa,
            "Downing, A. M., & Byrne, C. (2001). Small Gardens (2nd ed.). Cork: Green Press.",
        ),
        (
            CitationStyle::Chicago,
            "Downing, Alice Mary, and Carl Byrne. 2001. Small Gardens. 2nd ed. Cork: Green Press.",
        ),
        (
            CitationStyle::Harvard,
            "Downing, A. M. & Byrne, C., 2001. Small Gardens. 2nd ed. Cork: Green Press.",
        ),
        (
            CitationStyle::Ieee,
            "A. M. Downing and C. Byrne, Small Gardens, 2nd ed., Cork: Green Press, 2001.",
        ),
        (
            CitationStyle::Iso690,
            "Downing, Alice Mary and Byrne, Carl. 2001. Small Gardens. 2nd ed. Cork : Green \
             Press, 2001.",
        ),
        (
            CitationStyle::Mla,
            "Downing, Alice Mary and Carl Byrne. Small Gardens. 2nd ed. Cork: Green Press, 2001. \
             Print.",
        ),
    ];
    for (style, text) in expected {
        assert_eq!(entry(style, "Dow01"), text, "{style:?}");
    }
}

#[test]
fn parts_articles_and_pages_of_the_web_name_where_they_are() {
    assert_eq!(
        entry(CitationStyle::Apa, "Ash99"),
        "Ash, B. (1999). Ponds. In Water Around Houses (pp. 10-19). Oslo: Fjord."
    );
    // A title with a sign at its end gets no stop.
    assert_eq!(
        entry(CitationStyle::Apa, "Cole10"),
        "Cole, D. (2010). Do Frogs Sleep? Pond Letters, 7(3), 44."
    );
    assert_eq!(
        entry(CitationStyle::Mla, "Cole10"),
        "Cole, Dee. \"Do Frogs Sleep?\" Pond Letters 7.3 (2010): 44. Print."
    );
    assert_eq!(
        entry(CitationStyle::Ieee, "Cole10"),
        "D. Cole, \"Do Frogs Sleep?,\" Pond Letters, vol. 7, no. 3, p. 44, 2010."
    );
    assert_eq!(
        entry(CitationStyle::Apa, "Web1"),
        "Frogs at Night. (n.d.). Retrieved May 3, 2024, from Pond Site: https://example.com/frogs"
    );
    assert_eq!(
        entry(CitationStyle::Harvard, "Web1"),
        "Anon., n.d. Frogs at Night. [Online] Available at: https://example.com/frogs \
         [Accessed 3 May 2024]."
    );
    for style in CitationStyle::ALL {
        for source in &sources().list {
            let text = entry(*style, source.tag());
            for wrong in ["..", ". .", "  ", " ,", ",.", " ."] {
                assert!(!text.contains(wrong), "{style:?}: {text}");
            }
        }
    }
}

#[test]
fn citations_follow_the_style_and_their_order() {
    let mut editor = editor(&["One", "Two", "List"]);
    assert!(editor.set_sources(&sources()));
    editor.set_caret(at(0, 3));
    assert!(editor.insert_citation("Dow01"));
    editor.set_caret(at(1, 3));
    assert!(editor.insert_citation("Cole10"));
    editor.set_caret(at(2, 4));
    assert!(editor.insert_bibliography(Some("Works"), &NoSource));
    let shown = |editor: &Editor| text(editor);
    assert_eq!(
        shown(&editor),
        "One (Downing & Byrne, 2001)\nTwo (Cole, 2010)\nWorks\n\
         Ash, B. (1999). Ponds. In Water Around Houses (pp. 10-19). Oslo: Fjord.\n\
         Cole, D. (2010). Do Frogs Sleep? Pond Letters, 7(3), 44.\n\
         Downing, A. M., & Byrne, C. (2001). Small Gardens (2nd ed.). Cork: Green Press.\n\
         Frogs at Night. (n.d.). Retrieved May 3, 2024, from Pond Site: https://example.com/frogs\n\
         \nList\n"
    );
    let italic = top(&editor, 3)
        .runs
        .iter()
        .any(|run| run.props.italic == Some(true));
    assert!(italic, "the title of the book");

    let mut numbered = sources();
    numbered.style = Some(CitationStyle::Ieee);
    assert!(editor.set_sources(&numbered));
    let now = shown(&editor);
    assert!(
        now.starts_with("One [1]\nTwo [2]\nWorks\n[1]\tA. M. Downing"),
        "{now}"
    );
    assert!(now.contains("\n[2]\tD. Cole"), "{now}");

    // A source that is cited first gets the first number.
    editor.set_caret(at(0, 0));
    assert!(editor.insert_citation("Ash99"));
    let now = shown(&editor);
    assert!(
        now.starts_with("[1]One [2]\nTwo [3]\nWorks\n[1]\tB. Ash"),
        "{now}"
    );
    assert!(editor.undo());
    assert!(editor.undo());
    assert!(shown(&editor).starts_with("One (Downing & Byrne, 2001)\n"));
    assert_eq!(editor.document().sources().style, Some(CitationStyle::Apa));
}

#[test]
fn a_citation_has_pages_and_more_sources() {
    let mut editor = editor(&["Frogs"]);
    editor.set_sources(&sources());
    editor.set_caret(at(0, 5));
    editor.insert_citation("Cole10");
    let inside = at(0, top(&editor, 0).len() - 2);
    let (field, mut citation) = editor.document().citation_at(&inside).unwrap();
    citation.items[0].pages = Some("44-45".into());
    citation.items[0].no_year = true;
    assert!(editor.set_citation(&field, &citation));
    assert_eq!(text(&editor), "Frogs (Cole, pp. 44-45)\n");
    // At the end of it one more source joins it.
    assert!(editor.insert_citation("Ash99"));
    assert_eq!(text(&editor), "Frogs (Cole, pp. 44-45; Ash, 1999)\n");
    let (field, citation) = editor.document().citation_at(&inside).unwrap();
    assert_eq!(
        citation.to_code(),
        "CITATION Cole10 \\p 44-45 \\y \\l 1033 \\m Ash99"
    );
    assert_eq!(citation.items.len(), 2);
    assert!(editor.set_citation(&field, &Citation::default()));
    assert_eq!(text(&editor), "Frogs \n");
}

#[test]
fn sources_are_in_the_file() {
    let mut editor = editor(&["Frogs"]);
    editor.set_sources(&sources());
    editor.set_caret(at(0, 5));
    editor.insert_citation("Cole10");
    let bytes = write_bytes(editor.document(), SaveOptions::default()).unwrap();
    let document = read_bytes(bytes).unwrap();
    assert_eq!(document.sources().list, sources().list);
    assert_eq!(document.sources().style, Some(CitationStyle::Apa));
    assert!(document.data_parts()[0].id.is_some());
    // Written again without a change there is still one part, and after one too.
    let mut changed = Editor::new(document);
    let mut list = changed.document().sources();
    list.style = Some(CitationStyle::Mla);
    list.put(source(
        SourceKind::Art,
        "New",
        "Fox, Eve",
        &[("Title", "Pond")],
    ));
    changed.set_sources(&list);
    let bytes = write_bytes(changed.document(), SaveOptions::default()).unwrap();
    let document = read_bytes(bytes).unwrap();
    assert_eq!(document.data_parts().len(), 1);
    assert_eq!(document.sources().list.len(), 5);
    assert_eq!(document.sources().style, Some(CitationStyle::Mla));
    // Text with a citation takes the source to another document.
    let copied = changed.copy_range(&TextRange {
        start: at(0, 0),
        end: at(0, top(&changed, 0).len()),
    });
    let mut other = super::editor(&[""]);
    other.paste(&copied, PasteMode::KeepSource);
    let tags: Vec<String> = other
        .document()
        .sources()
        .list
        .iter()
        .map(|source| source.tag().to_owned())
        .collect();
    assert_eq!(tags, ["Cole10"]);
}

#[test]
fn names_are_read_as_people_write_them() {
    let names = Contributors::parse("Downing, Alice Mary; Carl Byrne; Plato");
    assert_eq!(names.to_text(), "Downing, Alice Mary; Byrne, Carl; Plato");
    let mut sources = sources();
    let same = source(SourceKind::Book, "", "Cole, Dee", &[("Year", "2010")]);
    assert_eq!(sources.free_tag(&same), "Col10");
    sources.put(source(SourceKind::Book, "Col10", "Cole, Dee", &[]));
    assert_eq!(sources.free_tag(&same), "Col101");
}

#[test]
fn authorities_have_tables_by_their_kind() {
    let mut editor = editor(&[
        "First Frog v. Toad, 12 Pond 3 (1999), says it.",
        "As Frog v. Toad says.",
        "Nothing here.",
        "The Pond Act and Frog v. Toad again.",
        "end",
    ]);
    editor.select(range((0, 6), (0, 37)));
    editor.toggle(Toggle::Italic);
    let count = editor.mark_authority("Frog v. Toad, 12 Pond 3 (1999)", "Frog v. Toad", 1, true);
    assert_eq!(count, 3);
    editor.select(range((3, 4), (3, 12)));
    assert_eq!(
        editor.mark_authority("Pond Act \"A\"", "Pond Act", 2, false),
        1
    );
    assert_eq!(editor.marked_authorities(), [1, 2]);
    editor.set_caret(at(4, 0));
    let options = AuthorityOptions {
        categories: vec![1, 2],
        ..AuthorityOptions::default()
    };
    assert!(editor.insert_authorities(&options, &Pages));
    let all = text(&editor);
    let (_, tables) = all.split_once("again.\n").unwrap();
    assert_eq!(
        tables,
        "Cases\nFrog v. Toad, 12 Pond 3 (1999)\t1, 2, 4\n\n\
         Statutes\nPond Act \"A\"\t4\n\nend\n"
    );
    let entry = top(&editor, 5);
    assert_eq!(entry.runs[0].props.italic, Some(true));
    assert_eq!(entry.runs[0].props.vanish, None);
    // An update makes the same again.
    assert!(editor.update_fields(None, FieldUpdate::All, &Pages));
    assert_eq!(text(&editor), all);
}

#[test]
fn text_goes_on_behind_a_citation() {
    let mut editor = editor(&["Frogs"]);
    let mut known = sources();
    known.put(CitedSource::new(SourceKind::Other, "Later"));
    editor.set_sources(&known);
    editor.set_caret(at(0, 5));
    editor.insert_citation("Cole10");
    editor.insert_text(" and toads");
    // A source that has only a name stands for one that comes later.
    editor.insert_citation("Later");
    editor.insert_text(".");
    assert_eq!(text(&editor), "Frogs (Cole, 2010) and toads (Later).\n");
    let controls = editor.document().controls(StoryId::BODY);
    let held: Vec<String> = controls
        .iter()
        .map(|placed| editor.document().text_of(&placed.range))
        .collect();
    assert_eq!(held, ["(Cole, 2010)", "(Later)"]);
}
