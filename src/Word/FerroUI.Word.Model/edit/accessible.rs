//! What makes a document hard to use for those who do not see it, or not well, and how it is put
//! right.

use super::{Action, Editor, PageFill, Selection};
use crate::content::*;
use crate::props::*;
use crate::resolve::Resolver;
use crate::{Document, Path, Position, TextRange};
use std::sync::Arc;

/// How much something is in the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IssueLevel {
    /// Someone cannot use it at all.
    Error,
    /// Someone finds it hard.
    Warning,
    /// It works, and could be better.
    Tip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IssueKind {
    /// A picture, a chart or a drawing that no text describes.
    NoDescription,
    /// A table whose first row is not marked as the names of its columns.
    NoHeaderRow,
    /// Text whose color is close to the one behind it.
    LowContrast,
    /// A table with cells over more than one row or column, or with a table in it.
    ComplexTable,
    /// An object that is not in a line of the text. It is read somewhere else than it is seen.
    Floating,
    /// A link whose text does not say where it leads.
    UnclearLink,
    /// A heading that is more than one level under the one before it.
    SkippedLevel,
    /// A long text that no headings divide.
    NoHeadings,
    /// Empty paragraphs that only make room.
    EmptyParagraphs,
    /// The properties of the document have no title.
    NoTitle,
}

/// What can be done about an issue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mend {
    /// Describes the object with a text.
    Describe,
    /// Says that the object only decorates the page.
    Decorative,
    HeaderRow,
    /// Puts the object into the line.
    InLine,
    /// Gives the text the color that can be read on what is behind it.
    AutomaticColor,
    /// Gives the link another text.
    LinkText,
    /// Puts the heading one level under the one before it.
    Level,
    /// Leaves one of the empty paragraphs.
    RemoveEmpty,
    /// Gives the document a title.
    Title,
}

impl Mend {
    /// Whether somebody has to write a text for it.
    pub fn takes_text(self) -> bool {
        matches!(self, Self::Describe | Self::LinkText | Self::Title)
    }
}

impl IssueKind {
    pub fn level(self) -> IssueLevel {
        match self {
            Self::NoDescription | Self::NoHeaderRow => IssueLevel::Error,
            Self::LowContrast | Self::ComplexTable | Self::Floating | Self::UnclearLink => {
                IssueLevel::Warning
            }
            _ => IssueLevel::Tip,
        }
    }

    /// What can be done about it, the best first.
    pub fn mends(self) -> &'static [Mend] {
        match self {
            Self::NoDescription => &[Mend::Describe, Mend::Decorative],
            Self::NoHeaderRow => &[Mend::HeaderRow],
            Self::LowContrast => &[Mend::AutomaticColor],
            Self::Floating => &[Mend::InLine],
            Self::UnclearLink => &[Mend::LinkText],
            Self::SkippedLevel => &[Mend::Level],
            Self::EmptyParagraphs => &[Mend::RemoveEmpty],
            Self::NoTitle => &[Mend::Title],
            Self::ComplexTable | Self::NoHeadings => &[],
        }
    }
}

/// Something that [`Editor::accessibility_issues`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessibilityIssue {
    pub kind: IssueKind,
    /// What it is about; nothing for the document as a whole.
    pub range: Option<TextRange>,
    /// The name of the object, or the beginning of the text.
    pub name: String,
}

/// The contrast that text needs, and the one that is enough for large text (WCAG 2.1, 1.4.3).
const CONTRAST: f64 = 4.5;
const CONTRAST_LARGE: f64 = 3.0;
/// From which size on text is large, in half-points, and bold text.
const LARGE: i32 = 36;
const LARGE_BOLD: i32 = 28;
/// So many paragraphs with text need headings.
const LONG: usize = 20;
/// So many empty paragraphs in a row make room that a style should make.
const EMPTY: usize = 3;
/// The most letters of a text that say what an issue is about.
const NAME: usize = 60;
/// An address of this length is no text that somebody wants to hear.
const ADDRESS: usize = 50;
/// The texts of links that say nothing about where they lead.
const UNCLEAR: [&str; 12] = [
    "here",
    "click here",
    "click",
    "link",
    "this",
    "this link",
    "this page",
    "more",
    "read more",
    "learn more",
    "details",
    "go",
];

/// How much light a color gives (WCAG 2.1, relative luminance).
fn luminance(color: [u8; 3]) -> f64 {
    let [red, green, blue] = color.map(|part| match f64::from(part) / 255.0 {
        part if part <= 0.039_28 => part / 12.92,
        part => ((part + 0.055) / 1.055).powf(2.4),
    });
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

/// The contrast of two colors, from 1 for the same one to 21 for black on white.
pub fn contrast(one: [u8; 3], other: [u8; 3]) -> f64 {
    let (one, other) = (luminance(one), luminance(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// The beginning of a text in one line. Signs alone, and names that only programs gave, say
/// nothing.
fn beginning(text: &str) -> String {
    if text.starts_with("_x0000_") || !text.contains(char::is_alphanumeric) {
        return String::new();
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(NAME) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text,
    }
}

impl Document {
    fn has_text(&self, stories: &[StoryId]) -> bool {
        let text = |story: &StoryId| self.story(*story).map(|story| story.plain_text());
        stories
            .iter()
            .filter_map(text)
            .any(|text| !text.trim().is_empty())
    }

    /// Whether a drawing says nothing to those who do not see it.
    fn lacks_description(&self, drawing: &Drawing) -> bool {
        let is_known = |text: &str| !text.trim().is_empty();
        let title = drawing.place().and_then(|place| {
            let names = place.child(ferroui_openxml::Ns::WP, "docPr")?;
            names.attr("title")
        });
        if drawing.hidden
            || is_known(&drawing.description)
            || title.is_some_and(is_known)
            || drawing.is_decorative()
            || drawing.is_line()
        {
            return false;
        }
        let members = drawing.members();
        if members.is_empty() {
            return !self.has_text(&drawing.stories);
        }
        // A group is described as a whole, or by its parts.
        members
            .iter()
            .any(|member| !is_known(&member.description) && !self.has_text(&member.stories))
    }
}

/// Collects the issues of a document.
struct Check<'a> {
    document: &'a Document,
    resolver: &'a Resolver,
    /// The color of the pages, where it is one.
    page: Option<[u8; 3]>,
    found: Vec<AccessibilityIssue>,
}

impl Check<'_> {
    fn add(&mut self, kind: IssueKind, range: TextRange, name: &str) {
        self.found.push(AccessibilityIssue {
            kind,
            range: Some(range),
            name: beginning(name),
        });
    }

    fn story(&mut self, id: StoryId) {
        let document = self.document;
        let Some(story) = document.story(id) else {
            return;
        };
        self.blocks(id, &story.blocks, &|index| Path::top(index));
        for (at, object) in document.drawings(id) {
            let Object::Drawing(drawing) = &*object else {
                continue;
            };
            let end = at.with_offset(at.offset as usize + 1);
            let range = TextRange { start: at, end };
            if document.lacks_description(drawing) {
                self.add(IssueKind::NoDescription, range.clone(), &drawing.name);
            }
            if drawing.anchor.is_some() && !drawing.hidden && !drawing.is_decorative() {
                self.add(IssueKind::Floating, range, &drawing.name);
            }
        }
        for (range, _) in document.links(id) {
            // The text that describes a picture says where it leads.
            if document.drawing_at(&range.start).is_some() {
                continue;
            }
            let text = document.text_of(&range);
            let text = text.trim();
            let is_address = text.contains("://") && text.chars().count() > ADDRESS;
            let word = text.trim_end_matches(['.', '!', ':', '>', '»', '…']);
            let word = word.trim_end().to_lowercase();
            if is_address || word.is_empty() || UNCLEAR.contains(&&*word) {
                self.add(IssueKind::UnclearLink, range, text);
            }
        }
    }

    fn blocks(&mut self, story: StoryId, blocks: &[Arc<Block>], at: &dyn Fn(usize) -> Path) {
        let mut empty: Option<usize> = None;
        for (index, block) in blocks.iter().enumerate() {
            let is_empty = block
                .paragraph()
                .is_some_and(|it| it.is_empty() && it.section.is_none());
            if is_empty {
                empty.get_or_insert(index);
            } else {
                self.empty(story, empty.take(), index, at);
            }
            match &**block {
                Block::Paragraph(paragraph) => self.paragraph(story, &at(index), paragraph),
                Block::Table(table) => self.table(story, &at(index), table),
                Block::Other(_) => {}
            }
        }
        // Those at the end are not between two texts.
    }

    /// The empty paragraphs before a block, from the first one.
    fn empty(
        &mut self,
        story: StoryId,
        first: Option<usize>,
        end: usize,
        at: &dyn Fn(usize) -> Path,
    ) {
        if let Some(first) = first.filter(|first| end - first >= EMPTY) {
            let range = TextRange {
                start: Position::new(story, at(first), 0),
                end: Position::new(story, at(end - 1), 0),
            };
            let count = format!("{} empty paragraphs", end - first);
            self.add(IssueKind::EmptyParagraphs, range, &count);
        }
    }

    fn table(&mut self, story: StoryId, path: &Path, table: &Table) {
        let first = Position::new(story, path.inside(0, 0, 0), 0);
        let name = table.props.description.as_deref().unwrap_or_default();
        let name = match name.trim() {
            "" => {
                let cells = table.rows.first().into_iter().flat_map(|row| &row.cells);
                let texts: Vec<String> = cells.map(|cell| super::cell_text(cell)).collect();
                texts.join(" | ")
            }
            name => name.to_owned(),
        };
        let range = || TextRange::at(first.clone());
        let has_header = table.props.look.unwrap_or_default().first_row
            || table
                .rows
                .first()
                .is_some_and(|row| row.props.header == Some(true));
        if table.rows.len() > 1 && !has_header {
            self.add(IssueKind::NoHeaderRow, range(), &name);
        }
        let spans = table.spans();
        let is_merged = spans
            .iter()
            .flatten()
            .any(|span| !span.is_covered && (span.columns > 1 || span.rows > 1));
        let mut cells = table.rows.iter().flat_map(|row| &row.cells);
        let has_table = cells.any(|cell| cell.blocks.iter().any(|block| block.table().is_some()));
        if is_merged || has_table {
            self.add(IssueKind::ComplexTable, range(), &name);
        }
        for (row, own) in table.rows.iter().enumerate() {
            for (cell, own) in own.cells.iter().enumerate() {
                self.blocks(story, &own.blocks, &|block| path.inside(row, cell, block));
            }
        }
    }

    /// The color behind a paragraph: that of the innermost thing that has one.
    fn ground(&self, story: &Story, path: &Path, own: Option<&Shading>) -> Option<[u8; 3]> {
        let resolver = self.resolver;
        if let Some(color) = own.and_then(|own| resolver.shade(own)) {
            return Some(color);
        }
        let mut inside = path.table();
        while let Some((at, row, cell)) = inside {
            let table = story.table(&at)?;
            let style = resolver.cell_of(table, &resolver.table(&table.props), row, cell);
            let own = table.rows.get(row)?.cells.get(cell)?;
            let shading = own.props.shading.as_ref().or(style.cell.shading.as_ref());
            if let Some(color) = shading.and_then(|shading| resolver.shade(shading)) {
                return Some(color);
            }
            inside = at.table();
        }
        match story.kind {
            // What a shape has behind its text may be anything.
            StoryKind::TextBox => None,
            _ => self.page,
        }
    }

    fn paragraph(&mut self, id: StoryId, path: &Path, paragraph: &Paragraph) {
        let Some(story) = self.document.story(id) else {
            return;
        };
        if paragraph.is_empty() {
            return;
        }
        let resolver = self.resolver;
        let format = resolver.paragraph_in(story, path);
        let mut behind = None;
        let mut pale: Option<(usize, usize)> = None;
        for (start, run) in paragraph.spans() {
            let end = start + run.length as usize;
            let is_seen = matches!(run.content, Content::Text)
                && paragraph.text[start..end].iter().any(|unit| *unit > 0x20)
                && !Wrap::revisions(run.wrap.as_ref()).any(|change| change.kind.removes());
            if !is_seen {
                continue;
            }
            let props = resolver.run(&run.props, &format);
            let color = props.color.as_ref().and_then(|color| resolver.rgb(color));
            let (Some(color), false) = (color, props.vanish == Some(true)) else {
                // The automatic color goes with what is behind it.
                continue;
            };
            let own = props.highlight.and_then(Highlight::rgb).or_else(|| {
                let shading = props.shading.as_ref()?;
                resolver.shade(shading)
            });
            let ground = own.or_else(|| {
                *behind
                    .get_or_insert_with(|| self.ground(story, path, format.props.shading.as_ref()))
            });
            let Some(ground) = ground else { continue };
            let least = match props.bold == Some(true) {
                true => LARGE_BOLD,
                false => LARGE,
            };
            let needed = match props.size.unwrap_or(20) >= least {
                true => CONTRAST_LARGE,
                false => CONTRAST,
            };
            if contrast(color, ground) < needed {
                pale = Some((pale.map_or(start, |(first, _)| first), end));
            }
        }
        if let Some((start, end)) = pale {
            let range = TextRange {
                start: Position::new(id, path.clone(), start),
                end: Position::new(id, path.clone(), end),
            };
            let text = self.document.text_of(&range);
            self.add(IssueKind::LowContrast, range, &text);
        }
    }
}

impl Editor {
    /// Everything in the document that is hard to use for someone, in the order of the text.
    /// Headers and footers are not looked at, as nobody is told about them.
    pub fn accessibility_issues(&mut self) -> Vec<AccessibilityIssue> {
        let document = self.document.clone();
        let headings = self.headings();
        let is_shown = document.settings.flag("displayBackgroundShape");
        let page = match document.page_fill().filter(|_| is_shown) {
            None => Some([0xFF; 3]),
            Some(PageFill::Color(color)) => Some(color),
            Some(_) => None,
        };
        let mut check = Check {
            document: &document,
            resolver: self.resolver(),
            page,
            found: Vec::new(),
        };
        let notes = [&document.footnotes, &document.endnotes];
        let notes = notes.into_iter().flat_map(|notes| notes.iter());
        let notes = notes.filter(|note| note.separator.is_none());
        let stories = std::iter::once(StoryId::BODY).chain(notes.map(|note| note.story));
        for story in stories.flat_map(|story| document.with_boxes(story)) {
            check.story(story);
        }
        for pair in headings.windows(2) {
            if pair[1].level > pair[0].level + 1 {
                let heading = &pair[1];
                check.add(
                    IssueKind::SkippedLevel,
                    heading.range.clone(),
                    &heading.text,
                );
            }
        }
        let mut found = check.found;
        let mut whole = |kind| {
            found.push(AccessibilityIssue {
                kind,
                range: None,
                name: String::new(),
            });
        };
        if headings.is_empty() {
            let mut count = 0;
            document.body().visit_paragraphs(&mut |paragraph| {
                count += usize::from(!paragraph.plain_text().trim().is_empty());
            });
            if count >= LONG {
                whole(IssueKind::NoHeadings);
            }
        }
        let title = document.core.title.as_deref().unwrap_or_default();
        if title.trim().is_empty() {
            whole(IssueKind::NoTitle);
        }
        found
    }

    /// Selects what an issue is about.
    pub fn show_issue(&mut self, issue: &AccessibilityIssue) {
        let Some(range) = issue.range.clone() else {
            return;
        };
        let block = range.start.path.block as usize;
        if range.start.story == StoryId::BODY {
            self.unfold_around(block);
        }
        self.select_range(range);
    }

    /// Does something about an issue. `text` is for what takes one.
    pub fn mend(&mut self, issue: &AccessibilityIssue, mend: Mend, text: &str) -> bool {
        let text = text.trim();
        if self.read_only || (mend.takes_text() && text.is_empty()) {
            return false;
        }
        if mend == Mend::Title {
            let title = Some(text.to_owned());
            return self.change_document(Action::Properties, |document| {
                document.core.title = title;
            });
        }
        let Some(range) = issue.range.clone() else {
            return false;
        };
        self.show_issue(issue);
        let at = &range.start;
        match mend {
            Mend::Describe => self.describe_object(at, text),
            Mend::Decorative => self.change_drawing(at, |drawing| {
                drawing.set_decorative(true);
            }),
            Mend::HeaderRow => self.change(Action::Table, |editor| {
                let is_done = editor.change_table(|props| {
                    let mut look = props.look.unwrap_or_default();
                    look.first_row = true;
                    props.look = Some(look);
                });
                is_done && editor.change_rows(|row| row.header = Some(true))
            }),
            Mend::InLine => self.set_object_wrap(at, None),
            Mend::AutomaticColor => {
                let over = RunProps {
                    color: Some(Color::Auto),
                    ..RunProps::default()
                };
                self.format_range(&range, &over)
            }
            Mend::LinkText => {
                let link = self.document.link_at(at).map(|(_, link)| link);
                link.is_some_and(|link| self.set_link(&link, Some(text)))
            }
            Mend::Level => self.change(Action::Style, |editor| {
                let mut is_done = false;
                // Each turn takes the heading one level up, with those under it.
                for _ in 0..9 {
                    let headings = editor.headings();
                    let own = headings
                        .iter()
                        .position(|heading| heading.range.start == range.start);
                    let Some(index) = own.filter(|index| *index > 0) else {
                        break;
                    };
                    let fits = headings[index].level <= headings[index - 1].level + 1;
                    if fits || !editor.change_heading(&headings, index, false) {
                        break;
                    }
                    is_done = true;
                }
                is_done
            }),
            Mend::RemoveEmpty => {
                // The last one stays.
                self.selection = Selection::new(range.start.clone(), range.end.clone());
                self.delete_forward(None)
            }
            Mend::Title => false,
        }
    }
}
