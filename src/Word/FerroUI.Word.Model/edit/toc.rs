//! Tables of contents, lists of figures, and the index.

use super::fields::field_piece;
use super::refs::heading_level;
use super::update::{shown_text, FieldSource, FieldUpdate, Value};
use super::{Action, Editor, Field, Selection};
use crate::content::*;
use crate::props::*;
use crate::resolve::ListCounters;
use crate::{FieldCode, Path, Position, Str, TextRange};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// The gallery that the content control around a table of contents names.
const CONTENTS: &str = "Table of Contents";

/// How a new table of contents looks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentsOptions {
    /// The heading over it.
    pub title: Option<String>,
    /// How many levels of headings it has.
    pub levels: u8,
    /// It is for the captions of a label, not for headings.
    pub caption: Option<String>,
    pub page_numbers: bool,
    pub links: bool,
    /// What fills the room before the page numbers.
    pub leader: TabLeader,
}

impl Default for ContentsOptions {
    fn default() -> Self {
        Self {
            title: Some("Contents".into()),
            levels: 3,
            caption: None,
            page_numbers: true,
            links: true,
            leader: TabLeader::Dot,
        }
    }
}

/// How a new index looks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexOptions {
    /// The columns of the part of the page that the index is in.
    pub columns: u8,
    /// Entries of lower levels follow their main entry on its line.
    pub run_in: bool,
    /// What is between entries with different first letters; an `A` in it is the letter.
    pub between: Option<String>,
    /// The numbers of the pages stand at the right edge.
    pub right_aligned: bool,
    /// What fills the room before them there.
    pub leader: TabLeader,
}

impl Default for IndexOptions {
    fn default() -> Self {
        Self {
            columns: 2,
            run_in: false,
            between: None,
            right_aligned: false,
            leader: TabLeader::Dot,
        }
    }
}

/// An entry of a table of contents.
struct Entry {
    level: u8,
    number: String,
    text: Paragraph,
    range: TextRange,
}

/// A section that goes on below the one before it, with the same headers and numbers.
fn continue_section(section: &mut SectionProps) {
    section.start = Some(SectionStart::Continuous);
    section.headers = None;
    if let Some(numbers) = &mut section.page_numbers {
        numbers.start = None;
    }
}

/// A range of levels such as `1-3`.
fn level_range(text: Option<&str>) -> (u8, u8) {
    let Some(text) = text else { return (1, 9) };
    let (first, last) = text.split_once('-').unwrap_or((text, text));
    let number = |text: &str, usual| text.trim().parse().unwrap_or(usual);
    (number(first, 1), number(last, 9))
}

/// An entry of an index while the pages for it are collected.
#[derive(Default)]
struct IndexEntry {
    /// The page numbers as text, with whether each is bold or italic.
    pages: Vec<(String, bool, bool)>,
    /// A text in the place of page numbers.
    text: Option<String>,
}

/// The text of an entry as it is listed: on one line, with the formatting that carries meaning.
fn entry_text(paragraph: &Paragraph, from: usize, tabs: bool) -> Paragraph {
    let shown = shown_text(&paragraph.slice(from..paragraph.len()));
    let mut text = Paragraph::default();
    for (start, run) in shown.spans() {
        if run.content.object().is_some() {
            continue;
        }
        let props = Arc::new(RunProps {
            italic: run.props.italic,
            vertical: run.props.vertical,
            ..RunProps::default()
        });
        let units = &shown.text[start..start + run.length as usize];
        let units: Vec<u16> = units
            .iter()
            .map(|unit| match unit {
                0x09 if tabs => 0x09,
                0x09..=0x0E => 0x20,
                unit => *unit,
            })
            .filter(|unit| *unit != crate::chars::SOFT_HYPHEN)
            .collect();
        text.text.extend_from_slice(&units);
        text.push_run(units.len(), &props, Content::Text, None);
    }
    let blank = |unit: &u16| *unit == 0x20 || *unit == 0xA0;
    let end = text.text.iter().rposition(|unit| !blank(unit));
    let end = end.map_or(0, |end| end + 1);
    text.remove(end..text.len());
    let start = text.text.iter().take_while(|unit| blank(unit)).count();
    text.remove(0..start);
    text
}

impl Editor {
    /// The entries of a table of contents.
    fn contents_entries(&mut self, field: &Field, code: &FieldCode) -> Vec<Entry> {
        let document = self.document.clone();
        let body = document.body();
        let within = code.switch("b").and_then(|name| document.bookmark(name));
        let (first, last) = level_range(code.switch("o"));
        let by_heading = code.has("o");
        let by_outline = code.has("u");
        let caption = code.switch("c").or(code.switch("a")).map(str::to_owned);
        let styles: Vec<(Str, u8)> = code
            .switch("t")
            .map(|text| {
                let mut parts = text.split([',', ';']);
                let mut styles = Vec::new();
                while let (Some(name), Some(level)) = (parts.next(), parts.next()) {
                    if let (Some(style), Ok(level)) =
                        (document.styles.by_name(name.trim()), level.trim().parse())
                    {
                        styles.push((style.id.clone(), level));
                    }
                }
                styles
            })
            .unwrap_or_default();
        let marked = code.has("f");
        let mark_name = code.switch("f").unwrap_or("C").to_owned();
        let mark_levels = level_range(code.switch("l"));
        let fields = if caption.is_some() || marked {
            body.fields(StoryId::BODY)
        } else {
            Vec::new()
        };
        let inside = |path: &Path| {
            field.begin.story == StoryId::BODY
                && *path >= field.begin.path
                && *path <= field.end.path
        };
        let resolver = self.resolver();
        let mut counters = ListCounters::default();
        let mut entries = Vec::new();
        for (path, paragraph) in body.paragraphs(&body.first(), &body.last()) {
            let format = resolver.paragraph_in(body, &path);
            let number = format
                .list
                .and_then(|(list, level)| counters.label(resolver, list, level));
            let place = |offset: usize| Position::new(StoryId::BODY, path.clone(), offset);
            let outside = within.as_ref().is_some_and(|bookmark| {
                place(paragraph.len()) < bookmark.range.start || place(0) > bookmark.range.end
            });
            if inside(&path) || outside || paragraph.is_empty() {
                continue;
            }
            let here = fields.iter().filter(|field| field.begin.path == path);
            if let Some(caption) = &caption {
                let found = here
                    .map(|field| (field, body.parsed_code(field)))
                    .find(|(_, code)| {
                        code.name == "SEQ"
                            && code.argument(0).is_some_and(|name| {
                                name.eq_ignore_ascii_case(caption)
                                    || name.replace('_', " ").eq_ignore_ascii_case(caption)
                            })
                    });
                if let Some((field, _)) = found {
                    let from = if code.has("a") {
                        let behind = field.end.offset as usize + 1;
                        let skip = paragraph.text[behind..]
                            .iter()
                            .take_while(|unit| matches!(**unit, 0x20 | 0x2E | 0x3A | 0xA0))
                            .count();
                        behind + skip
                    } else {
                        0
                    };
                    entries.push(Entry {
                        level: 0,
                        number: String::new(),
                        text: entry_text(paragraph, from, code.has("w")),
                        range: TextRange {
                            start: place(0),
                            end: place(paragraph.len()),
                        },
                    });
                }
                continue;
            }
            if marked {
                for field in here {
                    let mark = body.parsed_code(field);
                    let level: u8 = mark
                        .switch("l")
                        .and_then(|level| level.parse().ok())
                        .unwrap_or(1);
                    if mark.name == "TC"
                        && mark
                            .switch("f")
                            .unwrap_or("C")
                            .eq_ignore_ascii_case(&mark_name)
                        && (mark_levels.0..=mark_levels.1).contains(&level)
                    {
                        entries.push(Entry {
                            level,
                            number: String::new(),
                            text: Paragraph::new(mark.argument(0).unwrap_or_default()),
                            range: field.range(),
                        });
                    }
                }
            }
            let style = resolver.paragraph_style(&paragraph.props);
            let level = styles
                .iter()
                .find(|(id, _)| id == style)
                .map(|(_, level)| *level)
                .or_else(|| {
                    let level = by_heading
                        .then(|| heading_level(resolver, paragraph))
                        .flatten();
                    let outline = by_outline
                        .then_some(format.props.outline_level)
                        .flatten()
                        .filter(|level| *level < 9)
                        .map(|level| level + 1);
                    level
                        .or(outline)
                        .filter(|level| (first..=last).contains(level))
                });
            let Some(level) = level else { continue };
            let text = entry_text(paragraph, 0, code.has("w"));
            if !text.is_empty() {
                entries.push(Entry {
                    level,
                    number: number.unwrap_or_default(),
                    text,
                    range: TextRange {
                        start: place(0),
                        end: place(paragraph.len()),
                    },
                });
            }
        }
        entries
    }

    /// The names of the bookmarks around entries, which are made where there are none.
    fn entry_bookmarks(&mut self, entries: &[Entry]) -> Vec<Str> {
        let mut known: FxHashMap<Path, Str> = FxHashMap::default();
        let mut number = 0_u64;
        for bookmark in self.document.bookmarks_in(StoryId::BODY) {
            if let Some(own) = bookmark.name.strip_prefix("_Toc") {
                number = number.max(own.parse().unwrap_or(0));
                known.insert(bookmark.range.start.path.clone(), bookmark.name);
            }
        }
        if number == 0 {
            number = 100_000_000 + self.version.wrapping_mul(7919) % 99_000_000;
        }
        let mut id = None;
        entries
            .iter()
            .map(|entry| {
                if let Some(name) = known.get(&entry.range.start.path) {
                    return name.clone();
                }
                number += 1;
                let name: Str = format!("_Toc{number}").into();
                let own = match id {
                    Some(id) => id,
                    None => self.free_mark(),
                };
                id = Some(own + 1);
                self.mark_bookmark_as(&entry.range, &name, own);
                known.insert(entry.range.start.path.clone(), name.clone());
                name
            })
            .collect()
    }

    /// The paragraphs of a table of contents. The last one is empty and goes on with the end of
    /// the field.
    pub(super) fn contents(
        &mut self,
        field: &Field,
        code: &FieldCode,
        source: &dyn FieldSource,
    ) -> Vec<Arc<Block>> {
        let entries = self.contents_entries(field, code);
        let figures = code.has("c") || code.has("a");
        if entries.is_empty() {
            let text = if figures {
                "No table of figures entries found."
            } else {
                "No table of contents entries found."
            };
            let mut paragraph = Paragraph::default();
            let props = RunProps {
                bold: Some(true),
                ..RunProps::default()
            };
            paragraph.push_text(text, &Arc::new(props));
            return vec![Arc::new(Block::Paragraph(paragraph))];
        }
        let names = self.entry_bookmarks(&entries);
        let links = code.has("h");
        let without_pages = code.has("n").then(|| level_range(code.switch("n")));
        let width = self.text_width(&field.begin);
        // The leader of a list that is there stays.
        let leader = self
            .paragraph_at(&field.begin)
            .and_then(|paragraph| {
                let tabs = paragraph.props.tabs.as_ref()?;
                Some(tabs.iter().find(|tab| tab.kind == TabKind::End)?.leader)
            })
            .unwrap_or(TabLeader::Dot);
        let hidden = Arc::new(RunProps {
            no_proof: Some(true),
            web_hidden: Some(true),
            ..RunProps::default()
        });
        let plain = Arc::new(RunProps {
            no_proof: Some(true),
            ..RunProps::default()
        });
        let mut props: FxHashMap<(u8, bool), Arc<ParagraphProps>> = FxHashMap::default();
        let mut blocks = Vec::with_capacity(entries.len() + 1);
        for (entry, name) in entries.iter().zip(names) {
            let numbered = !entry.number.trim().is_empty();
            let key = (entry.level, numbered);
            let props = match props.get(&key) {
                Some(props) => props.clone(),
                None => {
                    let style = if figures {
                        self.need_style("table of figures")
                    } else {
                        self.level_style("toc", entry.level.clamp(1, 9))
                    };
                    let mut new = ParagraphProps {
                        style,
                        ..ParagraphProps::default()
                    };
                    let styled = self.resolver().paragraph(&Arc::new(new.clone()), None);
                    let has_right = styled
                        .props
                        .tabs
                        .as_ref()
                        .is_some_and(|tabs| tabs.iter().any(|tab| tab.kind == TabKind::End));
                    let mut tabs = Vec::new();
                    if numbered {
                        let indent = styled.props.indent_start.unwrap_or(0);
                        let room = (440 * i32::from(entry.level.clamp(1, 4))).min(1320);
                        tabs.push(Tab {
                            position: indent + room.max(440) - indent.min(room - 440).max(0),
                            kind: TabKind::Start,
                            leader: TabLeader::None,
                        });
                    }
                    if !has_right {
                        tabs.push(Tab {
                            position: width,
                            kind: TabKind::End,
                            leader,
                        });
                    }
                    new.tabs = (!tabs.is_empty()).then_some(tabs);
                    let new = Arc::new(new);
                    props.insert(key, new.clone());
                    new
                }
            };
            let mut paragraph = Paragraph {
                props,
                ..Paragraph::default()
            };
            let wrap = links.then(|| {
                let link = Hyperlink {
                    anchor: Some(name.clone()),
                    history: Some(true),
                    ..Hyperlink::default()
                };
                Wrap::new(None, WrapKind::Hyperlink(link))
            });
            if numbered {
                let number = format!("{}\t", entry.number.trim());
                paragraph.push_units(&number, &plain, Content::Text, wrap.clone());
            }
            let mut text = entry.text.clone();
            for run in &mut text.runs {
                run.wrap.clone_from(&wrap);
                Arc::make_mut(&mut run.props).no_proof = Some(true);
            }
            paragraph.append(text);
            let shows_page = !without_pages
                .is_some_and(|(first, last)| (first..=last).contains(&entry.level.max(1)));
            if shows_page {
                let separator = code.switch("p").unwrap_or("\t").to_owned();
                paragraph.push_units(&separator, &hidden, Content::Text, wrap.clone());
                let (number, format) = source
                    .page(&entry.range.start)
                    .unwrap_or((1, NumberFormat::Decimal));
                let page = crate::numbers::format(number, format, None, None);
                let code = format!(" PAGEREF {name} \\h ");
                paragraph.append(field_piece(&code, &page, &hidden, wrap));
            }
            blocks.push(Arc::new(Block::Paragraph(paragraph)));
        }
        blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
        blocks
    }

    /// Takes the table of contents away with its title: the one with the caret, or the first one.
    pub fn remove_contents(&mut self) -> bool {
        let story = StoryId::BODY;
        let is_one = |block: &Arc<Block>| {
            Wrap::control(block.wrap()).is_some_and(|(_, control)| {
                matches!(&control.kind, ControlKind::Gallery { gallery: Some(name), .. }
                    if &**name == CONTENTS)
            })
        };
        let blocks = &self.document.body().blocks;
        let focus = &self.selection.focus;
        let here = (focus.story == story).then_some(focus.path.block as usize);
        let here = here.filter(|index| blocks.get(*index).is_some_and(is_one));
        let Some(within) = here.or_else(|| blocks.iter().position(is_one)) else {
            return false;
        };
        let before = blocks[..within]
            .iter()
            .rev()
            .take_while(|block| is_one(block));
        let first = within - before.count();
        let count = blocks[first..]
            .iter()
            .take_while(|block| is_one(block))
            .count();
        let range = TextRange {
            start: Position::new(story, Path::top(first), 0),
            end: Position::new(story, Path::top(first + count - 1), 0),
        };
        if self.read_only || !self.can_edit(&range) {
            return false;
        }
        let is_all = count == blocks.len();
        self.change(Action::Delete, |editor| {
            let with = if is_all {
                vec![Arc::new(Block::Paragraph(Paragraph::default()))]
            } else {
                Vec::new()
            };
            editor.replace_blocks(story, &Path::top(first), count, with);
            let at = first.min(editor.document.body().blocks.len() - 1);
            editor.selection = Selection::at(editor.document.start_of(story));
            let place = Position::new(story, Path::top(at), 0);
            if editor.document.paragraph(&place).is_some() {
                editor.selection = Selection::at(place);
            }
        });
        true
    }

    /// Puts a table of contents, or a list of figures, before the paragraph with the caret.
    pub fn insert_contents(&mut self, options: &ContentsOptions, source: &dyn FieldSource) -> bool {
        let place = self.selection.range().start;
        if !self.can_edit(&TextRange::at(place.clone())) {
            return false;
        }
        let mut code = match &options.caption {
            Some(caption) => format!(" TOC \\c \"{}\"", caption.replace(' ', "_")),
            None => format!(" TOC \\o \"1-{}\"", options.levels.clamp(1, 9)),
        };
        if !options.page_numbers {
            code.push_str(" \\n");
        }
        if options.links {
            code.push_str(" \\h \\z");
        }
        if options.caption.is_none() {
            code.push_str(" \\u");
        }
        code.push(' ');
        self.change(Action::InsertField, |editor| {
            let gallery = WrapKind::Control(Control {
                kind: ControlKind::Gallery {
                    list: false,
                    gallery: Some(CONTENTS.into()),
                    category: None,
                    unique: true,
                },
                ..Control::default()
            });
            let wrap = options.caption.is_none().then(|| Wrap::new(None, gallery));
            let mut blocks = Vec::new();
            if let Some(title) = &options.title {
                let mut heading = Paragraph {
                    props: Arc::new(ParagraphProps {
                        style: editor.need_style("TOC Heading"),
                        ..ParagraphProps::default()
                    }),
                    wrap: wrap.clone(),
                    ..Paragraph::default()
                };
                heading.push_text(title, &Arc::default());
                blocks.push(Arc::new(Block::Paragraph(heading)));
            }
            let mut list = field_piece(&code, "", &Arc::default(), None);
            list.wrap = wrap;
            if options.leader != TabLeader::Dot {
                let width = editor.text_width(&place);
                Arc::make_mut(&mut list.props).tabs = Some(vec![Tab {
                    position: width,
                    kind: TabKind::End,
                    leader: options.leader,
                }]);
            }
            blocks.push(Arc::new(Block::Paragraph(list)));
            editor.put_list(&place, blocks, source);
        });
        true
    }

    // ----- Index -----

    /// Marks the selected text, or the word at the caret, for the index. Without `entry` the
    /// text itself is the entry; a colon in it divides levels.
    pub fn mark_index_entry(&mut self, entry: Option<&str>, see: Option<&str>) -> bool {
        self.mark_index_entry_as(entry, see, false, false)
    }

    /// The same with the page number in bold or italic.
    pub fn mark_index_entry_as(
        &mut self,
        entry: Option<&str>,
        see: Option<&str>,
        bold: bool,
        italic: bool,
    ) -> bool {
        let range = self.selection.range();
        let word = self.word_at(&range.start);
        let text = match entry {
            Some(entry) => entry.to_owned(),
            None => {
                let range = if range.is_empty() {
                    word.unwrap_or_else(|| range.clone())
                } else {
                    range.clone()
                };
                self.document.text_of(&range).trim().replace('\n', " ")
            }
        };
        if text.is_empty() || !self.can_edit_selection() {
            return false;
        }
        let quoted = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
        let mut code = format!(" XE \"{}\" ", quoted(&text));
        if let Some(see) = see {
            code.push_str(&format!("\\t \"{}\" ", quoted(see)));
        }
        for (on, switch) in [(bold, "\\b "), (italic, "\\i ")] {
            if on {
                code.push_str(switch);
            }
        }
        self.change(Action::InsertField, |editor| {
            let end = editor.put_hidden_field(&range.end, &code);
            editor.selection = Selection::at(end);
        });
        true
    }

    /// Puts an index at the caret.
    pub fn insert_index(&mut self, options: &IndexOptions, source: &dyn FieldSource) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        let mut code = String::from(" INDEX");
        if options.right_aligned && !options.run_in {
            code.push_str(" \\e \"\t\"");
        }
        if let Some(between) = &options.between {
            code.push_str(&format!(" \\h \"{between}\""));
        }
        if options.run_in {
            code.push_str(" \\r");
        }
        code.push_str(&format!(" \\c \"{}\" ", options.columns.clamp(1, 4)));
        self.change(Action::InsertField, |editor| {
            let start = editor.selection.range().start;
            if !editor.insert_field(&code, "") {
                return false;
            }
            if options.right_aligned && options.leader != TabLeader::Dot {
                // The entries take the leader of the tab that is there.
                let tab = Tab {
                    position: editor.text_width(&start),
                    kind: TabKind::End,
                    leader: options.leader,
                };
                editor.update_paragraph(start.story, &start.path, |paragraph| {
                    Arc::make_mut(&mut paragraph.props).tabs = Some(vec![tab]);
                });
            }
            let end = editor.selection.focus.clone();
            editor.update_fields(Some(&TextRange { start, end }), FieldUpdate::All, source);
            true
        })
    }

    /// The section that an index with columns has for itself, and the one of the text before it.
    fn index_sections(
        &self,
        field: &Field,
        code: &FieldCode,
    ) -> Option<(Arc<SectionProps>, SectionProps)> {
        let count = code.switch("c")?.trim().parse::<u16>().ok()?.clamp(1, 4);
        let in_body = field.begin.story == StoryId::BODY && field.begin.path.table().is_none();
        if count == 1 || !in_body {
            return None;
        }
        let before = self.document.section_at(field.begin.path.block as usize);
        let columns = before.columns.clone().unwrap_or_default();
        if columns.count == count {
            return None;
        }
        let mut own = (*before).clone();
        own.columns = Some(Columns {
            count,
            ..Columns::default()
        });
        continue_section(&mut own);
        Some((before, own))
    }

    /// Lets the field of an index show its entries, between breaks when they stand in columns.
    pub(super) fn put_index(
        &mut self,
        field: &Field,
        code: &FieldCode,
        mut blocks: Vec<Arc<Block>>,
    ) {
        let sections = self.index_sections(field, code);
        let is_new = sections.is_some() && {
            let all = &self.document.body().blocks;
            let inside = field.begin.path.block as usize..field.end.path.block as usize;
            let has_break = |block: &Arc<Block>| {
                let paragraph = block.paragraph();
                paragraph.is_some_and(|paragraph| paragraph.section.is_some())
            };
            !all[inside].iter().any(has_break)
        };
        if let Some((before, own)) = sections {
            let last = |section: Arc<SectionProps>| {
                Arc::new(Block::Paragraph(Paragraph {
                    section: Some(section),
                    ..Paragraph::default()
                }))
            };
            if blocks.len() == 1 {
                blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
            }
            blocks.insert(blocks.len() - 1, last(Arc::new(own)));
            blocks.insert(0, last(before));
        }
        self.set_value(field, code, Value::Blocks(blocks));
        if !is_new {
            return;
        }
        let story = self.document.story(field.begin.story);
        let now = story.and_then(|story| story.field_from(&field.begin));
        if let Some(now) = now {
            let index = self.document.section_index(now.end.path.block as usize);
            self.change_sections(index..index + 1, &mut continue_section);
        }
    }

    /// The paragraphs of an index.
    pub(super) fn index(
        &mut self,
        field: &Field,
        code: &FieldCode,
        source: &dyn FieldSource,
    ) -> Vec<Arc<Block>> {
        let document = self.document.clone();
        let within = code.switch("b").and_then(|name| document.bookmark(name));
        let kind = code.switch("f").unwrap_or("").to_owned();
        let letters = code.switch("p").map(str::to_lowercase);
        let page = |position: &Position| {
            let (number, format) = source.page(position).unwrap_or((1, NumberFormat::Decimal));
            crate::numbers::format(number, format, None, None)
        };
        let mut entries: std::collections::BTreeMap<Vec<(String, String)>, IndexEntry> =
            std::collections::BTreeMap::new();
        let body = document.body();
        for mark in body.fields(StoryId::BODY) {
            let own = body.parsed_code(&mark);
            let fits = own.name == "XE"
                && own.switch("f").unwrap_or("") == kind
                && within.as_ref().is_none_or(|bookmark| {
                    mark.begin >= bookmark.range.start && mark.begin <= bookmark.range.end
                });
            let (Some(text), true) = (own.argument(0), fits) else {
                continue;
            };
            let first = text.chars().next().unwrap_or(' ').to_lowercase().next();
            let in_part = letters.as_ref().is_none_or(|letters| {
                let mut ends = letters.split('-').map(|part| part.chars().next());
                let (from, to) = (ends.next().flatten(), ends.next().flatten());
                first >= from && (to.is_none() || first <= to)
            });
            if !in_part {
                continue;
            }
            let levels: Vec<(String, String)> = text
                .split(':')
                .map(|level| {
                    let level = level.trim();
                    (level.to_lowercase(), level.to_owned())
                })
                .collect();
            for depth in 1..levels.len() {
                entries.entry(levels[..depth].to_vec()).or_default();
            }
            let entry = entries.entry(levels).or_default();
            if let Some(text) = own.switch("t") {
                entry.text = Some(text.to_owned());
                continue;
            }
            let number = match own.switch("r").and_then(|name| document.bookmark(name)) {
                Some(bookmark) => {
                    let (from, to) = (page(&bookmark.range.start), page(&bookmark.range.end));
                    if from == to {
                        from
                    } else {
                        format!("{from}{}{to}", code.switch("g").unwrap_or("\u{2013}"))
                    }
                }
                None => page(&mark.begin),
            };
            if !entry.pages.iter().any(|(known, ..)| *known == number) {
                entry.pages.push((number, own.has("b"), own.has("i")));
            }
        }
        if entries.is_empty() {
            let mut paragraph = Paragraph::default();
            let props = RunProps {
                bold: Some(true),
                ..RunProps::default()
            };
            paragraph.push_text("No index entries found.", &Arc::new(props));
            return vec![Arc::new(Block::Paragraph(paragraph))];
        }
        let behind_entry = code.switch("e").unwrap_or(", ").to_owned();
        let between = code.switch("l").unwrap_or(", ").to_owned();
        let heading = code
            .has("h")
            .then(|| code.switch("h").unwrap_or("A").to_owned());
        let plain: Arc<RunProps> = Arc::default();
        let run_in = code.has("r");
        let mut width = self.text_width(&field.begin);
        if let Some((_, own)) = self.index_sections(field, code) {
            let columns = own.columns.unwrap_or_default();
            let count = i32::from(columns.count.max(1));
            width = (width - columns.space * (count - 1)) / count;
        }
        // The leader of an index that is there stays.
        let leader = document
            .body()
            .paragraphs(&field.begin.path, &field.end.path)
            .find_map(|(_, paragraph)| {
                let tabs = paragraph.props.tabs.as_ref()?;
                Some(tabs.iter().find(|tab| tab.kind == TabKind::End)?.leader)
            })
            .unwrap_or(TabLeader::Dot);
        let mut blocks: Vec<Arc<Block>> = Vec::new();
        let mut letter = None;
        let mut depth_before = 0;
        for (levels, entry) in &entries {
            let depth = levels.len();
            let (key, shown) = &levels[depth - 1];
            let first = key.chars().next().map(|first| {
                if first.is_alphabetic() {
                    first.to_uppercase().collect::<String>()
                } else {
                    "#".into()
                }
            });
            if depth == 1 && first != letter {
                letter = first;
                if let (Some(heading), Some(letter)) = (&heading, &letter) {
                    let text = heading.replace(['A', 'a'], letter);
                    let mut paragraph = Paragraph {
                        props: Arc::new(ParagraphProps {
                            style: self.need_style("index heading"),
                            keep_next: Some(true),
                            ..ParagraphProps::default()
                        }),
                        ..Paragraph::default()
                    };
                    paragraph.push_text(&text, &plain);
                    blocks.push(Arc::new(Block::Paragraph(paragraph)));
                }
            }
            let style = self.level_style("index", depth.min(9) as u8);
            let tabs = (behind_entry == "\t").then(|| {
                vec![Tab {
                    position: width,
                    kind: TabKind::End,
                    leader,
                }]
            });
            // Lower levels can go on with the line of their main entry.
            let main = blocks.pop_if(|_| run_in && depth > 1);
            let main = main.and_then(|block| block.paragraph().cloned());
            let has_main = main.is_some();
            let mut paragraph = main.unwrap_or_else(|| Paragraph {
                props: Arc::new(ParagraphProps {
                    style,
                    tabs,
                    ..ParagraphProps::default()
                }),
                ..Paragraph::default()
            });
            if has_main {
                let sign = if depth > depth_before { ": " } else { "; " };
                paragraph.push_text(sign, &plain);
            }
            depth_before = depth;
            paragraph.push_text(shown, &plain);
            if let Some(text) = &entry.text {
                let props = RunProps {
                    italic: Some(true),
                    ..RunProps::default()
                };
                paragraph.push_text(". ", &plain);
                paragraph.push_text(text, &Arc::new(props));
            }
            for (index, (number, bold, italic)) in entry.pages.iter().enumerate() {
                let separator = if index == 0 { &behind_entry } else { &between };
                paragraph.push_text(separator, &plain);
                let props = RunProps {
                    bold: bold.then_some(true),
                    italic: italic.then_some(true),
                    ..RunProps::default()
                };
                paragraph.push_text(number, &Arc::new(props));
            }
            blocks.push(Arc::new(Block::Paragraph(paragraph)));
        }
        blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
        blocks
    }
}
