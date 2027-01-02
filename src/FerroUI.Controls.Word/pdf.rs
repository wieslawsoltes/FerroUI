//! Documents as PDF documents, with their links, with the headings as an outline, and with what
//! their parts are for programs that read them aloud.

use crate::pdf_tags::{ParagraphLinks, Tags};
use crate::print::{PaperFit, WordPages, WordPrintOptions};
use crate::session::WordSession;
use ferroui_printing::{
    print_to_pdf_with, PageResolution, PdfBookmark, PdfLink, PdfNavigation, PdfOptions, PdfPlace,
    PdfTarget, PrintError,
};
use ferroui_word_layout::Locator;
use ferroui_word_model::edit::Heading;
use ferroui_word_model::{Document, Hyperlink, Position, StoryId, TextRange};
use rustc_hash::FxHashMap;
use std::rc::Rc;

/// The pictures of a PDF document are for the screen and for usual printers.
const PDF_RESOLUTION: PageResolution = PageResolution::uniform(200);

/// Finds what the links of a document lead to on the pages that are written.
struct Places<'a> {
    document: &'a Document,
    locator: Locator<'a>,
    /// The index among the written pages of each page of the document.
    written: FxHashMap<usize, usize>,
    bookmarks: FxHashMap<String, Position>,
    links: Vec<PdfLink>,
    /// The same links by their paragraphs, without those of headers and footers.
    linked: ParagraphLinks,
}

impl Places<'_> {
    fn place(&self, at: &Position, near: usize) -> Option<PdfPlace> {
        let caret = self.locator.caret(at, false, near)?;
        Some(PdfPlace {
            page: *self.written.get(&caret.page)?,
            top: caret.place.bounds().y,
        })
    }

    fn target(&self, link: &Hyperlink) -> Option<PdfTarget> {
        let Some(target) = &link.target else {
            let anchor = link.anchor.as_deref()?;
            let found = self.bookmarks.get(&anchor.to_lowercase());
            return match found {
                Some(at) => self.place(at, 0),
                None if anchor.eq_ignore_ascii_case("_top") => {
                    self.place(&self.document.start_of(StoryId::BODY), 0)
                }
                None => None,
            }
            .map(PdfTarget::Place);
        };
        Some(PdfTarget::Uri(match &link.anchor {
            Some(anchor) => format!("{target}#{anchor}"),
            None => target.to_string(),
        }))
    }

    /// The text of a link, for one that says nothing else of where it leads.
    fn words(&self, range: &TextRange) -> String {
        let text = self.document.paragraph(&range.start).map(|paragraph| {
            let length = paragraph.len();
            let (from, to, _) = range.in_paragraph(&range.start.path, length)?;
            let units = paragraph.text[from..to].iter();
            let units: Vec<u16> = units.copied().filter(|unit| *unit >= 32).collect();
            Some(String::from_utf16_lossy(&units))
        });
        text.flatten().unwrap_or_default().trim().to_owned()
    }

    /// Remembers that the links from an index on are those of a range.
    fn keep(&mut self, range: &TextRange, first: usize) {
        let links: Vec<usize> = (first..self.links.len()).collect();
        if links.is_empty() {
            return;
        }
        let (start, end) = (&range.start, &range.end);
        let to = match start.path == end.path {
            true => end.offset as usize,
            false => usize::MAX,
        };
        let key = (start.story, start.path.clone());
        let own = self.linked.entry(key).or_default();
        own.push((start.offset as usize, to, links));
    }

    /// The areas of a range on the pages from `first` to `last`.
    fn add(&mut self, range: &TextRange, link: &Hyperlink, first: usize, last: usize) {
        let Some(target) = self.target(link) else {
            return;
        };
        let description = link.tooltip.clone().or_else(|| link.target.clone());
        let description = description.map_or_else(|| self.words(range), |text| text.to_string());
        for page in first..=last {
            let Some(index) = self.written.get(&page).copied() else {
                continue;
            };
            let object = self
                .document
                .drawing_at(&range.start)
                .and_then(|_| self.locator.object(&range.start, page))
                .filter(|object| object.page == page);
            let areas = match object {
                Some(object) => vec![object.place],
                None => self.locator.selection(page, range),
            };
            self.links.extend(areas.iter().map(|area| PdfLink {
                page: index,
                area: area.bounds(),
                target: target.clone(),
                description: Some(description.clone()),
            }));
        }
    }

    /// The links of stories that are at one place of the document each.
    fn add_story(&mut self, story: StoryId) {
        let mut near = 0;
        let mut end: Option<Position> = None;
        for (range, link) in self.document.links(story) {
            // The number of a page in a line of a table of contents leads where the line does.
            if end.as_ref().is_some_and(|end| range.end <= *end) {
                continue;
            }
            let Some(first) = self.locator.page_of(&range.start, near) else {
                continue;
            };
            let last = self.locator.page_of(&range.end, first).unwrap_or(first);
            near = first;
            let index = self.links.len();
            self.add(&range, &link, first, last.max(first));
            self.keep(&range, index);
            end = Some(range.end);
        }
    }

    /// The links of the headers and the footers, which are on many pages.
    fn add_edges(&mut self) {
        let mut pages: Vec<usize> = self.written.keys().copied().collect();
        pages.sort_unstable();
        let mut known: FxHashMap<StoryId, Rc<Vec<(TextRange, Hyperlink)>>> = FxHashMap::default();
        for page in pages {
            for footer in [false, true] {
                let Some(story) = self.locator.header(page, footer) else {
                    continue;
                };
                let links = known.entry(story).or_insert_with(|| {
                    let stories = self.document.with_boxes(story).into_iter();
                    Rc::new(stories.flat_map(|own| self.document.links(own)).collect())
                });
                for (range, link) in Rc::clone(links).iter() {
                    self.add(range, link, page, page);
                }
            }
        }
    }

    /// The references to notes lead to the notes.
    fn add_notes(&mut self, notes: &[(Position, StoryId)]) {
        for (at, story) in notes {
            let end = at.with_offset(at.offset as usize + 1);
            let range = TextRange {
                start: at.clone(),
                end,
            };
            let Some(page) = self.locator.page_of(&range.start, 0) else {
                continue;
            };
            let note = self.document.start_of(*story);
            let Some(place) = self.place(&note, page) else {
                continue;
            };
            let Some(index) = self.written.get(&page).copied() else {
                continue;
            };
            let areas = self.locator.selection(page, &range);
            let first = self.links.len();
            self.links.extend(areas.iter().map(|area| PdfLink {
                page: index,
                area: area.bounds(),
                target: PdfTarget::Place(place),
                description: Some("Note".to_owned()),
            }));
            self.keep(&range, first);
        }
    }

    fn outline(&self, headings: &[Heading]) -> Vec<PdfBookmark> {
        headings
            .iter()
            .filter_map(|heading| {
                // A bullet says nothing in an outline.
                let is_numbered = heading.number.chars().any(char::is_alphanumeric);
                let title = match is_numbered {
                    true => format!("{} {}", heading.number, heading.text),
                    false => heading.text.clone(),
                };
                Some(PdfBookmark {
                    title,
                    level: heading.level,
                    place: self.place(&heading.range.start, 0)?,
                })
            })
            .collect()
    }
}

/// What the editor knows of a document for its outline and its links.
struct Read {
    headings: Vec<Heading>,
    /// Where each note is referred to.
    notes: Vec<(Position, StoryId)>,
}

impl WordPages {
    fn navigation(&self, document: &Document, read: &Read) -> PdfNavigation {
        let written = self.pages.borrow();
        let written = written
            .iter()
            .enumerate()
            .map(|(index, page)| (*page, index));
        let bookmarks = document.bookmarks().into_iter();
        let bookmarks = bookmarks.map(|mark| (mark.name.to_lowercase(), mark.range.start));
        self.layout(|layout, painter| {
            let mut places = Places {
                document,
                locator: layout.locator(painter),
                written: written.collect(),
                // The first one of a name is the one that is meant.
                bookmarks: bookmarks.rev().collect(),
                links: Vec::new(),
                linked: ParagraphLinks::default(),
            };
            let notes = document.footnotes.iter().chain(document.endnotes.iter());
            let notes = notes.filter(|note| note.separator.is_none());
            let stories = [StoryId::BODY]
                .into_iter()
                .chain(notes.map(|note| note.story));
            for story in stories.flat_map(|story| document.with_boxes(story)) {
                places.add_story(story);
            }
            places.add_edges();
            places.add_notes(&read.notes);
            let headings = read.headings.iter();
            let headings = headings.map(|own| (own.range.start.path.clone(), own.level));
            let linked = std::mem::take(&mut places.linked);
            let (locator, written) = (places.locator, &places.written);
            let tags = Tags::new(document, locator, written, headings.collect(), linked);
            PdfNavigation {
                bookmarks: places.outline(&read.headings),
                structure: Some(tags.structure()),
                links: places.links,
            }
        })
    }
}

/// The title of a document: the one that it was given, the name of its file, or its first line.
/// Screen readers say it first.
fn title(session: &WordSession, document: &Document) -> String {
    let path = session.path();
    let stem = path.as_ref().and_then(|path| path.file_stem());
    let name = || stem.map(|stem| stem.to_string_lossy().into_owned());
    let line = || given(&Some(crate::files::first_line(document)));
    let title = given(&document.core.title).or_else(name).or_else(line);
    title.unwrap_or_else(|| "Document".to_owned())
}

fn given(text: &Option<String>) -> Option<String> {
    text.clone().filter(|text| !text.trim().is_empty())
}

impl WordSession {
    /// The document as a PDF document. Text stays text, and every page has its own size. Links
    /// can be followed, the headings are the outline of the document, and programs that read it
    /// aloud know its paragraphs, lists, tables and pictures.
    pub fn pdf(self: &Rc<Self>, options: &WordPrintOptions) -> Result<Vec<u8>, PrintError> {
        let is_archival = options.is_archival;
        let options = WordPrintOptions {
            fit: PaperFit::PageSize,
            ..options.clone()
        };
        let mut ticket = options.ticket(self);
        ticket.page_resolution = PDF_RESOLUTION;
        let document = self.document();
        let read = self.ask(|editor| Read {
            headings: editor.headings(),
            notes: [false, true]
                .into_iter()
                .flat_map(|endnotes| editor.note_references(endnotes))
                .collect(),
        });
        let language = &document.styles.run_defaults.language;
        let core = &document.core;
        let options_of_file = PdfOptions {
            title: Some(title(self, &document)),
            author: given(&core.creator),
            subject: given(&core.subject),
            keywords: given(&core.keywords),
            language: Some(language.as_deref().unwrap_or("en-US").to_owned()),
            is_archival,
            ..PdfOptions::default()
        };
        let pages = self.word_pages(options);
        let source = Rc::clone(&pages);
        print_to_pdf_with(source, &ticket, options_of_file, || {
            pages.navigation(&document, &read)
        })
    }
}
