//! The table of authorities: the laws, the cases and the books that a legal text names.

use super::update::FieldSource;
use super::{Action, Editor, Field, Search, Selection};
use crate::content::*;
use crate::props::*;
use crate::{FieldCode, Position, StoryId, TextRange};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The headings of the kinds of authorities. They are numbered from 1.
pub const AUTHORITIES: [&str; 7] = [
    "Cases",
    "Statutes",
    "Other Authorities",
    "Rules",
    "Treatises",
    "Regulations",
    "Constitutional Provisions",
];

/// An authority on this many pages is said to be everywhere.
const EVERYWHERE: usize = 5;

/// How a new table of authorities looks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorityOptions {
    /// The kinds, from 1. Each has a table of its own.
    pub categories: Vec<u8>,
    /// `passim` in the place of five and more pages.
    pub passim: bool,
    /// The names look as they do where they were marked.
    pub keep_looks: bool,
    pub leader: TabLeader,
}

impl Default for AuthorityOptions {
    fn default() -> Self {
        Self {
            categories: Vec::new(),
            passim: true,
            keep_looks: true,
            leader: TabLeader::Dot,
        }
    }
}

fn quoted(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

#[derive(Default)]
struct Authority {
    name: Paragraph,
    /// The pages with the numbers they are shown with.
    pages: Vec<(i32, String)>,
}

/// The name of an authority with the looks that it has in its field.
fn name_in(paragraph: &Paragraph, field: &Field, name: &str) -> Option<Paragraph> {
    let (start, end) = (field.begin.offset as usize, field.end.offset as usize);
    let code = paragraph.text.get(start..end)?;
    let wanted: Vec<u16> = quoted(name).encode_utf16().collect();
    let at = code
        .windows(wanted.len().max(1))
        .position(|part| part == wanted)?;
    // Signs that stand for a quotation mark inside would be shown.
    if name.contains(['"', '\\']) {
        return None;
    }
    let mut piece = paragraph.slice(start + at..start + at + wanted.len());
    for run in &mut piece.runs {
        run.content = Content::Text;
        run.wrap = None;
        let props = Arc::make_mut(&mut run.props);
        props.vanish = None;
    }
    piece.points.clear();
    piece.props = Arc::default();
    piece.mark = Arc::default();
    piece.section = None;
    piece.wrap = None;
    piece.normalize();
    Some(piece)
}

impl Editor {
    /// Marks the selected text as an authority. `long` is its name in the table and `short` the
    /// one by which the text names it later. With `all` every place with the short name is marked.
    /// Returns the number of marks.
    pub fn mark_authority(&mut self, long: &str, short: &str, category: u8, all: bool) -> usize {
        let range = self.selection.range();
        let (long, short) = (long.trim(), short.trim());
        if long.is_empty() || short.is_empty() || !self.can_edit_selection() {
            return 0;
        }
        let others = if all {
            let search = Search {
                match_case: true,
                ..Search::new(crate::escape_search(short, false))
            };
            let found = self.matches(&search, StoryId::BODY);
            let is_first = |place: &TextRange| {
                place.start.story == range.start.story
                    && place.start <= range.end
                    && place.end >= range.start
            };
            let found = found.unwrap_or_else(|_| Arc::new([]));
            let others = found.iter().filter(|place| !is_first(place));
            others.cloned().collect()
        } else {
            Vec::new()
        };
        let code = format!(
            " TA \\l \"{}\" \\s \"{}\" \\c {category} ",
            quoted(long),
            quoted(short)
        );
        let count = others.len() + 1;
        self.change(Action::InsertField, |editor| {
            let mut places: Vec<(Position, &str)> = vec![(range.end.clone(), &code)];
            let later = format!(" TA \\s \"{}\" ", quoted(short));
            places.extend(others.iter().map(|place| (place.end.clone(), &*later)));
            places.sort_by(|one, two| one.0.cmp(&two.0));
            for (place, code) in places.iter().rev() {
                let end = editor.put_hidden_field(place, code);
                if *place == range.end {
                    editor.selection = Selection::at(end);
                }
            }
        });
        count
    }

    /// Puts a field that shows nothing at a place and returns the one behind it.
    pub(super) fn put_hidden_field(&mut self, at: &Position, code: &str) -> Position {
        let props = Arc::new(RunProps {
            vanish: Some(true),
            ..(*self.props_at(at)).clone()
        });
        let wrap = self.wrap_at(at);
        let mut piece = Paragraph::default();
        piece.push_object(
            Object::FieldBegin(FieldMark::default()),
            &props,
            wrap.clone(),
        );
        piece.push_units(code, &props, Content::Code, wrap.clone());
        piece.push_object(Object::FieldEnd, &props, wrap);
        self.put_piece(at, &piece)
    }

    /// The kinds of the authorities that are marked in the text.
    pub fn marked_authorities(&self) -> Vec<u8> {
        let body = self.document.body();
        let mut kinds: Vec<u8> = body
            .fields(StoryId::BODY)
            .iter()
            .map(|field| body.parsed_code(field))
            .filter(|code| code.name == "TA" && code.switch("l").is_some())
            .map(|code| category_of(&code))
            .collect();
        kinds.sort_unstable();
        kinds.dedup();
        kinds
    }

    /// Puts a table of authorities before the paragraph with the caret.
    pub fn insert_authorities(
        &mut self,
        options: &AuthorityOptions,
        source: &dyn FieldSource,
    ) -> bool {
        let place = self.selection.range().start;
        if !self.can_edit(&TextRange::at(place.clone())) || options.categories.is_empty() {
            return false;
        }
        self.change(Action::InsertField, |editor| {
            for category in &options.categories {
                let mut code = format!(" TOA \\h \\c \"{category}\"");
                if options.passim {
                    code.push_str(" \\p");
                }
                if !options.keep_looks {
                    code.push_str(" \\f");
                }
                code.push(' ');
                let mut list = super::fields::field_piece(&code, "", &Arc::default(), None);
                let place = editor.selection.range().start;
                let width = editor.text_width(&place);
                Arc::make_mut(&mut list.props).tabs = Some(vec![Tab {
                    position: width,
                    kind: TabKind::End,
                    leader: options.leader,
                }]);
                editor.put_list(&place, vec![Arc::new(Block::Paragraph(list))], source);
            }
        });
        true
    }

    /// The paragraphs of a table of authorities.
    pub(super) fn authorities(
        &mut self,
        field: &Field,
        code: &FieldCode,
        source: &dyn FieldSource,
    ) -> Vec<Arc<Block>> {
        let document = self.document.clone();
        let wanted = code.switch("c").and_then(|kind| kind.parse::<u8>().ok());
        let within = code.switch("b").and_then(|name| document.bookmark(name));
        let keeps_looks = !code.has("f");
        let body = document.body();
        // The long names by the short ones, and the marks in their order.
        let mut names: Vec<(String, String)> = Vec::new();
        let mut entries: BTreeMap<String, Authority> = BTreeMap::new();
        for mark in body.fields(StoryId::BODY) {
            let own = body.parsed_code(&mark);
            let fits = own.name == "TA"
                && within.as_ref().is_none_or(|bookmark| {
                    mark.begin >= bookmark.range.start && mark.begin <= bookmark.range.end
                });
            if !fits {
                continue;
            }
            let short = own.switch("s").unwrap_or_default().to_owned();
            let key = match own.switch("l") {
                Some(long) => {
                    if wanted.is_some_and(|wanted| wanted != category_of(&own)) {
                        continue;
                    }
                    let key = long.to_lowercase();
                    names.push((short, key.clone()));
                    let entry = entries.entry(key.clone()).or_default();
                    if entry.name.is_empty() {
                        let looks = body
                            .paragraph(&mark.begin.path)
                            .filter(|_| keeps_looks)
                            .and_then(|paragraph| name_in(paragraph, &mark, long));
                        entry.name = looks.unwrap_or_else(|| {
                            let mut plain = Paragraph::default();
                            plain.push_text(long, &Arc::default());
                            plain
                        });
                    }
                    key
                }
                None => match names.iter().find(|(known, _)| *known == short) {
                    Some((_, key)) => key.clone(),
                    None => continue,
                },
            };
            let (number, format) = source
                .page(&mark.begin)
                .unwrap_or((1, NumberFormat::Decimal));
            let shown = crate::numbers::format(number, format, None, None);
            if let Some(entry) = entries.get_mut(&key) {
                if !entry.pages.iter().any(|(_, known)| *known == shown) {
                    entry.pages.push((number, shown));
                }
            }
        }
        let plain: Arc<RunProps> = Arc::default();
        if entries.is_empty() {
            let mut paragraph = Paragraph::default();
            let props = RunProps {
                bold: Some(true),
                ..RunProps::default()
            };
            paragraph.push_text("No table of authorities entries found.", &Arc::new(props));
            return vec![Arc::new(Block::Paragraph(paragraph))];
        }
        let mut blocks: Vec<Arc<Block>> = Vec::new();
        if code.has("h") {
            let number = wanted.unwrap_or(1);
            let title = AUTHORITIES.get(usize::from(number).wrapping_sub(1));
            let mut heading = Paragraph {
                props: Arc::new(ParagraphProps {
                    style: self.need_style("toa heading"),
                    keep_next: Some(true),
                    ..ParagraphProps::default()
                }),
                ..Paragraph::default()
            };
            let number = number.to_string();
            heading.push_text(title.copied().unwrap_or(&number), &plain);
            blocks.push(Arc::new(Block::Paragraph(heading)));
        }
        // The line before the numbers stays as it was.
        let leader = document
            .paragraph(&field.begin)
            .and_then(|paragraph| paragraph.props.tabs.as_ref()?.first().copied())
            .map_or(TabLeader::Dot, |tab| tab.leader);
        let behind = code.switch("e").unwrap_or("\t").to_owned();
        let between = code.switch("l").unwrap_or(", ").to_owned();
        let style = self.need_style("table of authorities");
        let props = Arc::new(ParagraphProps {
            style,
            tabs: (behind == "\t").then(|| {
                vec![Tab {
                    position: self.text_width(&field.begin),
                    kind: TabKind::End,
                    leader,
                }]
            }),
            ..ParagraphProps::default()
        });
        for authority in entries.into_values() {
            let mut paragraph = Paragraph {
                props: props.clone(),
                ..Paragraph::default()
            };
            paragraph.append(authority.name);
            let pages: Vec<String> = authority
                .pages
                .into_iter()
                .map(|(_, shown)| shown)
                .collect();
            paragraph.push_text(&behind, &plain);
            if code.has("p") && pages.len() >= EVERYWHERE {
                let props = RunProps {
                    italic: Some(true),
                    ..RunProps::default()
                };
                paragraph.push_text("passim", &Arc::new(props));
            } else {
                paragraph.push_text(&pages.join(&between), &plain);
            }
            paragraph.props = props.clone();
            blocks.push(Arc::new(Block::Paragraph(paragraph)));
        }
        blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
        blocks
    }
}

fn category_of(code: &FieldCode) -> u8 {
    code.switch("c")
        .and_then(|kind| kind.trim().parse().ok())
        .unwrap_or(1)
}
