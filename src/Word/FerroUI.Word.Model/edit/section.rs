//! Sections: their breaks, the page, the columns, and headers and footers.

use super::fields::field_piece;
use super::{Action, Editor, Selection};
use crate::content::*;
use crate::props::*;
use crate::{Document, Position, TextRange};
use ferroui_openxml::units::EMU_PER_TWIP;
use ferroui_openxml::{Element, Ns};
use std::ops::Range;
use std::sync::Arc;

/// Which part of a document page settings are for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SectionScope {
    /// The sections the selection touches.
    #[default]
    Selected,
    /// What follows the caret, which becomes a section of its own.
    FromHere,
    Document,
}

/// Where the number of the page goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PageNumberPlace {
    Header(Justification),
    Footer(Justification),
    Caret,
}

const KINDS: [PageKind; 3] = [PageKind::Default, PageKind::First, PageKind::Even];

/// Whether a block is one that [`Editor::insert_page_number`] made.
fn is_page_number(block: &Arc<Block>) -> bool {
    Wrap::control(block.wrap()).is_some_and(|(_, control)| {
        matches!(&control.kind, ControlKind::Gallery { gallery: Some(name), .. }
            if name.starts_with("Page Numbers"))
    })
}

impl Document {
    /// The index of the section a top-level block of the body is in.
    pub fn section_index(&self, block: usize) -> usize {
        self.body().blocks[..block.min(self.body().blocks.len())]
            .iter()
            .filter(|block| {
                block
                    .paragraph()
                    .is_some_and(|paragraph| paragraph.section.is_some())
            })
            .count()
    }

    /// The header or footer a section shows: its own, or the one of the section before.
    pub fn header_of(&self, section: usize, footer: bool, kind: PageKind) -> Option<StoryId> {
        self.sections()[..]
            .iter()
            .take(section + 1)
            .rev()
            .find_map(|(_, props)| props.header(footer, kind))
    }

    /// The sections and the kind of page a header or footer is for.
    pub fn header_place(&self, story: StoryId) -> Option<(usize, HeaderRef)> {
        self.sections()
            .iter()
            .enumerate()
            .find_map(|(index, (_, props))| {
                let headers = props.headers.as_ref()?;
                let header = headers.iter().find(|header| header.story == story)?;
                Some((index, *header))
            })
    }
}

impl SectionProps {
    /// The same page lying on its side, or standing again. The margins turn with it.
    pub fn turned(&self, landscape: bool) -> Self {
        let size = self.size();
        if (size.width > size.height) == landscape {
            return Self {
                page_size: Some(PageSize { landscape, ..size }),
                ..Self::default()
            };
        }
        let margins = self.page_margins();
        let (top, bottom) = (margins.top.abs(), margins.bottom.abs());
        let turned = if landscape {
            // The left side comes up.
            PageMargins {
                top: margins.left,
                right: top,
                bottom: margins.right,
                left: bottom,
                ..margins
            }
        } else {
            PageMargins {
                top: margins.right,
                right: bottom,
                bottom: margins.left,
                left: top,
                ..margins
            }
        };
        Self {
            page_size: Some(PageSize {
                width: size.height,
                height: size.width,
                landscape,
                code: size.code,
            }),
            margins: Some(turned),
            ..Self::default()
        }
    }

    fn set_header(&mut self, footer: bool, kind: PageKind, story: Option<StoryId>) {
        let headers = self.headers.get_or_insert_default();
        headers.retain(|header| header.footer != footer || header.kind != kind);
        headers.extend(story.map(|story| HeaderRef {
            footer,
            kind,
            story,
        }));
        if headers.is_empty() {
            self.headers = None;
        }
    }
}

/// Makes the shape of a watermark for a section, with a number for its name.
type MakeWatermark<'a> = &'a dyn Fn(&SectionProps, usize) -> Element;

impl Editor {
    /// The sections the selection is in.
    pub fn selected_sections(&self) -> Range<usize> {
        let range = self.selection.range();
        if range.start.story == StoryId::BODY {
            let first = self.document.section_index(range.start.path.block as usize);
            let last = self.document.section_index(range.end.path.block as usize);
            return first..last + 1;
        }
        let section = self
            .document
            .header_place(range.start.story)
            .map_or(0, |(section, _)| section);
        section..section + 1
    }

    /// The properties the selected sections have in common.
    pub fn section_format(&self) -> SectionProps {
        let sections = self.document.sections();
        let mut own = self
            .selected_sections()
            .filter_map(|index| sections.get(index))
            .map(|(_, props)| &**props);
        let first = own.next().cloned().unwrap_or_default();
        own.fold(first, |common, props| common.common(props))
    }

    /// Changes the properties of sections.
    pub(crate) fn change_sections(
        &mut self,
        sections: Range<usize>,
        change: &mut dyn FnMut(&mut SectionProps),
    ) {
        let all = self.document.sections();
        let last = all.len() - 1;
        let tracks = self.tracks_changes();
        let author = self.now();
        for index in sections {
            let Some((end, props)) = all.get(index) else {
                break;
            };
            let mut new = (**props).clone();
            change(&mut new);
            if new == **props {
                continue;
            }
            if tracks && new.change.is_none() && new.headers == props.headers {
                let old = SectionProps {
                    headers: None,
                    ..(**props).clone()
                };
                new.change = Some(Arc::new(PropertyChange {
                    author: author.clone(),
                    old: Arc::new(old),
                }));
            }
            let new = Arc::new(new);
            if index == last {
                self.document.section = new;
            } else {
                let path = crate::Path::top(*end);
                self.update_paragraph(StoryId::BODY, &path, |paragraph| {
                    paragraph.section = Some(new);
                });
            }
        }
    }

    /// Gives sections properties: paper, margins, columns, borders, line numbers.
    pub fn format_sections(&mut self, over: &SectionProps, scope: SectionScope) -> bool {
        self.change_page(scope, &mut |props| props.apply(over))
    }

    /// Changes the pages of a part of the document.
    pub fn change_page(
        &mut self,
        scope: SectionScope,
        change: &mut dyn FnMut(&mut SectionProps),
    ) -> bool {
        let range = self.selection.range();
        if !self.can_format(&range) {
            return false;
        }
        self.change(Action::Section, |editor| {
            let sections = match scope {
                SectionScope::Document => 0..editor.document.sections().len(),
                SectionScope::Selected => editor.selected_sections(),
                SectionScope::FromHere => {
                    if range.start.story == StoryId::BODY && range.start != editor.start() {
                        editor.break_section(SectionStart::NextPage);
                    }
                    let first = editor.selected_sections().start;
                    first..editor.document.sections().len()
                }
            };
            editor.change_sections(sections, change);
        });
        true
    }

    fn start(&self) -> Position {
        self.document.start_of(StoryId::BODY)
    }

    /// Ends the section at the caret. What follows starts as `start` says.
    pub fn insert_section_break(&mut self, start: SectionStart) -> bool {
        let range = self.selection.range();
        let fits = range.start.story == StoryId::BODY
            && range.start.path.table().is_none()
            && range.end.path.table().is_none();
        if !fits || !self.can_edit_selection() {
            return false;
        }
        self.change(Action::Break, |editor| {
            editor.delete_selected();
            editor.break_section(start);
        });
        true
    }

    fn break_section(&mut self, start: SectionStart) {
        let mut at = self.selection.focus.clone();
        if let Some((table, ..)) = at.path.table() {
            // The break goes before the table.
            at = Position::new(at.story, table.at_depth(0), 0);
        }
        let block = at.path.block as usize;
        let index = self.document.section_index(block);
        let old = self.document.section_at(block);
        let mark = self.props_at(&at);
        let end = if self.paragraph_at(&at).is_some() {
            self.split_paragraph(&at, &mark).path.with_index(block)
        } else {
            let empty = Arc::new(Block::Paragraph(Paragraph::default()));
            self.replace_blocks(at.story, &at.path, 0, vec![empty]);
            at.path.clone()
        };
        self.update_paragraph(StoryId::BODY, &end, |paragraph| {
            if paragraph.is_empty() {
                Arc::make_mut(&mut paragraph.props).list = None;
            }
            paragraph.section = Some(old);
        });
        self.change_sections(index + 1..index + 2, &mut |props| {
            props.start = Some(start);
            // It shows those of the section before.
            props.headers = None;
            if let Some(numbers) = &mut props.page_numbers {
                numbers.start = None;
            }
        });
        let path = self
            .document
            .body()
            .nearest(&end.with_index(end.index() + 1));
        self.selection = Selection::at(Position::new(StoryId::BODY, path, 0));
    }

    /// Gives the section at a block the headers it took from sections that are taken away.
    pub(super) fn keep_headers(&mut self, block: usize, gone: &[Arc<SectionProps>]) {
        let index = self.document.section_index(block);
        let mut found: Vec<HeaderRef> = Vec::new();
        for header in gone
            .iter()
            .rev()
            .filter_map(|section| section.headers.as_ref())
            .flatten()
        {
            if !found
                .iter()
                .any(|known| known.footer == header.footer && known.kind == header.kind)
            {
                found.push(*header);
            }
        }
        if found.is_empty() {
            return;
        }
        self.change_sections(index..index + 1, &mut |props| {
            for header in &found {
                if props.header(header.footer, header.kind).is_none() {
                    props.set_header(header.footer, header.kind, Some(header.story));
                }
            }
        });
    }

    // ----- Headers and footers -----

    /// The header or footer of a section, to go into it. One that no section has yet is made.
    pub fn open_header(&mut self, section: usize, footer: bool, kind: PageKind) -> Option<StoryId> {
        if let Some(story) = self.document.header_of(section, footer, kind) {
            return Some(story);
        }
        if self.read_only {
            return None;
        }
        self.change(Action::Header, |editor| {
            let story = editor.new_header(footer, None);
            editor.change_sections(0..1, &mut |props| {
                props.set_header(footer, kind, Some(story));
            });
            Some(story)
        })
    }

    /// The style for the text of headers or footers.
    pub fn header_style(&mut self, footer: bool) -> Option<crate::Str> {
        self.need_style(if footer { "footer" } else { "header" })
    }

    /// A header with the text of another one, or an empty one.
    fn new_header(&mut self, footer: bool, like: Option<StoryId>) -> StoryId {
        let kind = if footer {
            StoryKind::Footer
        } else {
            StoryKind::Header
        };
        let style = self.header_style(footer);
        let blocks = like
            .and_then(|like| self.document.story(like))
            .map(|story| story.blocks.clone());
        let blocks = blocks.unwrap_or_else(|| {
            let props = ParagraphProps {
                style,
                ..ParagraphProps::default()
            };
            vec![Arc::new(Block::Paragraph(Paragraph {
                props: Arc::new(props),
                ..Paragraph::default()
            }))]
        });
        self.document.add_story(Story { kind, blocks })
    }

    /// Makes a header or footer the one of the section before, or one of its own with the same
    /// text.
    pub fn link_header(
        &mut self,
        section: usize,
        footer: bool,
        kind: PageKind,
        linked: bool,
    ) -> bool {
        let sections = self.document.sections();
        let Some((_, props)) = sections.get(section) else {
            return false;
        };
        let is_linked = props.header(footer, kind).is_none();
        if section == 0 || is_linked == linked || self.read_only {
            return false;
        }
        self.change(Action::Header, |editor| {
            let story = (!linked).then(|| {
                let like = editor.document.header_of(section, footer, kind);
                editor.new_header(footer, like)
            });
            editor.change_sections(section..section + 1, &mut |props| {
                props.set_header(footer, kind, story);
            });
            let place = match story {
                Some(story) => Some(story),
                None => editor.document.header_of(section, footer, kind),
            };
            if let Some(story) = place {
                editor.selection = Selection::at(editor.document.start_of(story));
            }
        });
        true
    }

    /// Takes the headers or footers of a section away.
    pub fn remove_header(&mut self, section: usize, footer: bool) -> bool {
        if self.read_only || section >= self.document.sections().len() {
            return false;
        }
        self.change(Action::Header, |editor| {
            for kind in KINDS {
                let shown = editor.document.header_of(section, footer, kind);
                if shown.is_none() {
                    continue;
                }
                let empty = (section > 0).then(|| editor.new_header(footer, None));
                editor.change_sections(section..section + 1, &mut |props| {
                    props.set_header(footer, kind, empty);
                });
            }
        });
        true
    }

    /// Whether the first page of the selected sections has headers of its own.
    pub fn set_title_page(&mut self, on: bool) -> bool {
        self.change_page(SectionScope::Selected, &mut |props| {
            props.title_page = on.then_some(true);
        })
    }

    /// Whether even pages have headers of their own.
    pub fn set_even_headers(&mut self, on: bool) -> bool {
        self.change_settings(|settings| settings.set_flag("evenAndOddHeaders", on))
    }

    /// Changes the settings of the document.
    pub fn change_settings(&mut self, change: impl FnOnce(&mut crate::Settings)) -> bool {
        if self.read_only {
            return false;
        }
        self.change(Action::Settings, |editor| {
            change(Arc::make_mut(&mut editor.document.settings));
        });
        true
    }

    /// Changes what the document says about itself.
    pub fn change_document(&mut self, action: Action, change: impl FnOnce(&mut Document)) -> bool {
        if self.read_only {
            return false;
        }
        self.change(action, |editor| change(&mut editor.document));
        true
    }

    /// Puts the number of the page into the headers or footers of the selected sections, or at
    /// the caret. With `total` the number of all pages follows, as in "Page 1 of 9".
    pub fn insert_page_number(&mut self, place: PageNumberPlace, total: Option<[&str; 2]>) -> bool {
        let (footer, align) = match place {
            PageNumberPlace::Caret => {
                let inserted = match total {
                    None => self.insert_field("PAGE", "1"),
                    Some([page, of]) => self.change(Action::InsertField, |editor| {
                        editor.insert_text(page)
                            && editor.insert_field("PAGE", "1")
                            && editor.insert_text(of)
                            && editor.insert_field("NUMPAGES", "1")
                    }),
                };
                return inserted;
            }
            PageNumberPlace::Header(align) => (false, align),
            PageNumberPlace::Footer(align) => (true, align),
        };
        if self.read_only {
            return false;
        }
        let sections = self.selected_sections();
        self.change(Action::InsertField, |editor| {
            let mut done: Vec<StoryId> = Vec::new();
            for section in sections {
                for kind in KINDS {
                    let shown = match kind {
                        PageKind::Default => true,
                        PageKind::First => {
                            editor.document.sections()[section].1.title_page == Some(true)
                        }
                        PageKind::Even => editor.document.settings.flag("evenAndOddHeaders"),
                    };
                    let Some(story) = shown
                        .then(|| editor.open_header(section, footer, kind))
                        .flatten()
                    else {
                        continue;
                    };
                    if done.contains(&story) {
                        continue;
                    }
                    done.push(story);
                    editor.put_page_number(story, align, total);
                }
            }
        });
        true
    }

    fn put_page_number(&mut self, story: StoryId, align: Justification, total: Option<[&str; 2]>) {
        let style = self.document.story(story).and_then(|content| {
            let first = content.blocks.iter().find_map(|block| block.paragraph())?;
            first.props.style.clone()
        });
        let plain = Arc::default();
        let mut line = Paragraph {
            props: Arc::new(ParagraphProps {
                style,
                justification: Some(align),
                ..ParagraphProps::default()
            }),
            ..Paragraph::default()
        };
        if let Some([page, _]) = total {
            line.push_text(page, &plain);
        }
        line.append(field_piece(" PAGE ", "1", &plain, None));
        if let Some([_, of]) = total {
            line.push_text(of, &plain);
            line.append(field_piece(" NUMPAGES ", "1", &plain, None));
        }
        let gallery = WrapKind::Control(Control {
            kind: ControlKind::Gallery {
                list: false,
                gallery: Some("Page Numbers".into()),
                category: None,
                unique: true,
            },
            ..Control::default()
        });
        line.wrap = Some(Wrap::new(None, gallery));
        let Some(content) = self.document.story(story) else {
            return;
        };
        // A number that is there already is replaced, and an empty header is filled.
        let known = content.blocks.iter().position(is_page_number);
        let (at, count) = match known {
            Some(at) => (at, 1),
            None => (0, 0),
        };
        let path = crate::Path::top(at);
        self.replace_blocks(story, &path, count, vec![Arc::new(Block::Paragraph(line))]);
    }

    /// Takes the numbers of the pages out of the headers and footers of the selected sections.
    pub fn remove_page_numbers(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let mut stories: Vec<StoryId> = Vec::new();
        for section in self.selected_sections() {
            for (footer, kind) in [false, true]
                .into_iter()
                .flat_map(|footer| KINDS.map(|kind| (footer, kind)))
            {
                let story = self.document.header_of(section, footer, kind);
                stories.extend(story.filter(|story| !stories.contains(story)));
            }
        }
        let numbers = |editor: &Self, story: StoryId| {
            let content = editor.document.story(story)?;
            let fields = content.fields(story);
            fields
                .into_iter()
                .find(|field| content.parsed_code(field).name == "PAGE")
        };
        let has_one = stories.iter().any(|story| {
            let blocks = self.document.story(*story).map(|content| &content.blocks);
            let is_block = blocks.is_some_and(|blocks| blocks.iter().any(is_page_number));
            is_block || numbers(self, *story).is_some()
        });
        if !has_one {
            return false;
        }
        let before = self.selection.clone();
        self.change(Action::Header, |editor| {
            for story in stories {
                while let Some(content) = editor.document.story(story) {
                    let Some(at) = content.blocks.iter().position(is_page_number) else {
                        break;
                    };
                    let with = if content.blocks.len() == 1 {
                        vec![Arc::new(Block::Paragraph(Paragraph::default()))]
                    } else {
                        Vec::new()
                    };
                    editor.replace_blocks(story, &crate::Path::top(at), 1, with);
                }
                while let Some(field) = numbers(editor, story) {
                    let range = field.range();
                    editor.selection = Selection::new(range.start, range.end);
                    editor.delete_selected();
                }
            }
            editor.selection = before.valid(&editor.document);
        });
        true
    }

    // ----- Behind the text -----

    /// Puts a text across the pages behind everything else, or takes it away.
    pub fn set_watermark(&mut self, text: Option<&Watermark>) -> bool {
        match text {
            Some(text) => {
                self.put_watermark(Some(&|section, number| text.element(section, number)))
            }
            None => self.put_watermark(None),
        }
    }

    /// Puts a picture in the middle of the pages behind everything else.
    pub fn set_picture_watermark(&mut self, picture: &PictureWatermark) -> bool {
        self.put_watermark(Some(&|section, number| picture.element(section, number)))
    }

    fn put_watermark(&mut self, make: Option<MakeWatermark>) -> bool {
        if self.read_only {
            return false;
        }
        self.change(Action::Header, |editor| {
            editor.remove_watermarks();
            let Some(make) = make else { return };
            let mut done: Vec<StoryId> = Vec::new();
            for section in 0..editor.document.sections().len() {
                let props = editor.document.sections()[section].1.clone();
                for kind in KINDS {
                    let shown = match kind {
                        PageKind::Default => true,
                        PageKind::First => props.title_page == Some(true),
                        PageKind::Even => editor.document.settings.flag("evenAndOddHeaders"),
                    };
                    let story = shown
                        .then(|| editor.open_header(section, false, kind))
                        .flatten()
                        .filter(|story| !done.contains(story));
                    let Some(story) = story else { continue };
                    done.push(story);
                    let element = make(&props, done.len());
                    let drawing = Drawing::from_element(element, Vec::new());
                    let at = editor.document.start_of(story);
                    let at = match editor.paragraph_at(&at) {
                        Some(_) => at,
                        None => continue,
                    };
                    let control = WrapKind::Control(Control {
                        kind: ControlKind::Gallery {
                            list: false,
                            gallery: Some("Watermarks".into()),
                            category: None,
                            unique: true,
                        },
                        ..Control::default()
                    });
                    let props = Arc::new(RunProps {
                        no_proof: Some(true),
                        ..RunProps::default()
                    });
                    let mut piece = Paragraph::default();
                    let wrap = Some(Wrap::new(None, control));
                    piece.push_object(Object::Drawing(drawing), &props, wrap);
                    editor.put_piece(&at, &piece);
                }
            }
        });
        true
    }

    fn remove_watermarks(&mut self) {
        for id in self.document.shown_stories() {
            let Some(story) = self.document.story(id).cloned() else {
                continue;
            };
            if story.kind != StoryKind::Header {
                continue;
            }
            for (path, paragraph) in story.paragraphs(&story.first(), &story.last()) {
                let marks: Vec<usize> = paragraph
                    .spans()
                    .filter(|(_, run)| {
                        run.content
                            .object()
                            .is_some_and(|object| is_watermark(object))
                    })
                    .map(|(start, _)| start)
                    .collect();
                for at in marks.into_iter().rev() {
                    let start = Position::new(id, path.clone(), at);
                    let end = start.with_offset(at + 1);
                    self.cut(&TextRange { start, end });
                }
            }
        }
    }

    /// The text across the pages.
    pub fn watermark(&self) -> Option<String> {
        self.find_watermark(|drawing| {
            let mut text = None;
            drawing.element.visit(&mut |element| {
                if element.is(Ns::V, "textpath") {
                    text = text.take().or(element.attr("string"));
                }
            });
            text.map(str::to_owned)
        })
    }

    /// The picture in the middle of the pages, in the size that it has there.
    pub fn picture_watermark(&self) -> Option<PictureWatermark> {
        self.find_watermark(|drawing| {
            let mut picture = None;
            drawing.element.visit(&mut |element| {
                if element.is(Ns::V, "imagedata") && picture.is_none() {
                    picture = element
                        .attr_ns(Ns::R, "id")
                        .and_then(|index| index.parse().ok())
                        .map(|resource| PictureWatermark {
                            resource,
                            name: element.attr_ns(Ns::O, "title").unwrap_or_default().into(),
                            width: drawing.width,
                            height: drawing.height,
                            scale: Some(1.0),
                            pale: element.attr("gain").is_some(),
                        });
                }
            });
            picture
        })
    }

    fn find_watermark<T>(&self, read: impl Fn(&Drawing) -> Option<T>) -> Option<T> {
        self.document.shown_stories().into_iter().find_map(|id| {
            let story = self.document.story(id)?;
            if story.kind != StoryKind::Header {
                return None;
            }
            story
                .paragraphs(&story.first(), &story.last())
                .find_map(|(_, paragraph)| {
                    paragraph.runs.iter().find_map(|run| {
                        let object = run.content.object()?;
                        match &**object {
                            Object::Drawing(drawing) if is_watermark(object) => read(drawing),
                            _ => None,
                        }
                    })
                })
        })
    }
}

fn is_watermark(object: &Object) -> bool {
    matches!(object, Object::Drawing(drawing)
        if drawing.name.contains("WaterMark") || drawing.name.contains("Watermark"))
}

/// A picture in the middle of the pages.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureWatermark {
    /// The index of its data, from [`Document::add_picture`](crate::Document::add_picture).
    pub resource: u32,
    pub name: String,
    /// The size of the picture in EMU.
    pub width: i64,
    pub height: i64,
    /// How large it is on the page; without one it is as large as the area of the text.
    pub scale: Option<f64>,
    /// With little contrast and much light, so that the text over it can be read.
    pub pale: bool,
}

impl PictureWatermark {
    fn element(&self, section: &SectionProps, number: usize) -> Element {
        let (width, height) = (self.width.max(1) as f64, self.height.max(1) as f64);
        let (size, margins) = (section.size(), section.page_margins());
        let emus = |twips: i32| (i64::from(twips.max(720)) * EMU_PER_TWIP) as f64;
        let room = emus(size.width - margins.left - margins.right) / width;
        let high = emus(size.height - margins.top.abs() - margins.bottom.abs()) / height;
        let scale = self.scale.unwrap_or(room.min(high));
        let points = |length: f64| length * scale / 12_700.0;
        let style = format!(
            "position:absolute;margin-left:0;margin-top:0;width:{:.2}pt;height:{:.2}pt;\
             z-index:-251658240;mso-position-horizontal:center;\
             mso-position-horizontal-relative:margin;mso-position-vertical:center;\
             mso-position-vertical-relative:margin",
            points(width),
            points(height),
        );
        let kind = Element::new(Ns::V, "shapetype")
            .with_attr("id", "_x0000_t75")
            .with_attr("coordsize", "21600,21600")
            .with_attr_ns(Ns::O, "spt", "75")
            .with_attr_ns(Ns::O, "preferrelative", "t")
            .with_attr("path", "m@4@5l@4@11@9@11@9@5xe")
            .with_attr("filled", "f")
            .with_attr("stroked", "f")
            .with_child(Element::new(Ns::V, "stroke").with_attr("joinstyle", "miter"))
            .with_child(
                Element::new(Ns::V, "formulas").with_children(
                    [
                        "if lineDrawn pixelLineWidth 0",
                        "sum @0 1 0",
                        "sum 0 0 @1",
                        "prod @2 1 2",
                        "prod @3 21600 pixelWidth",
                        "prod @3 21600 pixelHeight",
                        "sum @0 0 1",
                        "prod @6 1 2",
                        "prod @7 21600 pixelWidth",
                        "sum @8 21600 0",
                        "prod @7 21600 pixelHeight",
                        "sum @10 21600 0",
                    ]
                    .map(|formula| Element::new(Ns::V, "f").with_attr("eqn", formula)),
                ),
            )
            .with_child(
                Element::new(Ns::V, "path")
                    .with_attr_ns(Ns::O, "extrusionok", "f")
                    .with_attr("gradientshapeok", "t")
                    .with_attr_ns(Ns::O, "connecttype", "rect"),
            )
            .with_child(
                Element::new(Ns::O, "lock")
                    .with_attr_ns(Ns::V, "ext", "edit")
                    .with_attr("aspectratio", "t"),
            );
        let mut data = Element::new(Ns::V, "imagedata")
            .with_attr_ns(Ns::R, "id", self.resource.to_string())
            .with_attr_ns(Ns::O, "title", self.name.as_str());
        if self.pale {
            data = data
                .with_attr("gain", "19661f")
                .with_attr("blacklevel", "22938f");
        }
        let shape = Element::new(Ns::V, "shape")
            .with_attr("id", format!("WordPictureWatermark{number}"))
            .with_attr_ns(Ns::O, "spid", format!("_x0000_s{}", 2048 + number))
            .with_attr("type", "#_x0000_t75")
            .with_attr("style", style)
            .with_attr_ns(Ns::O, "allowincell", "f")
            .with_child(data);
        Element::new(Ns::W, "pict")
            .with_child(kind)
            .with_child(shape)
    }
}

/// A text across the pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Watermark {
    pub text: String,
    pub font: String,
    pub color: [u8; 3],
    pub pale: bool,
    pub diagonal: bool,
}

impl Default for Watermark {
    fn default() -> Self {
        Self {
            text: "DRAFT".into(),
            font: "Calibri".into(),
            color: [0xC0, 0xC0, 0xC0],
            pale: true,
            diagonal: true,
        }
    }
}

impl Watermark {
    /// The shape in the form that all versions of the word processor recognise as a watermark.
    fn element(&self, section: &SectionProps, number: usize) -> Element {
        let (size, margins) = (section.size(), section.page_margins());
        let width = f64::from(size.width - margins.left - margins.right) / 20.0;
        let height = f64::from(size.height - margins.top - margins.bottom) / 20.0;
        // Letters are about half as wide as they are high.
        let share = (self.text.chars().count().max(1) as f64 * 0.5).max(1.5);
        let room = if self.diagonal {
            // The longest turned box that fits.
            width.min(height) * 2_f64.sqrt() / (1.0 + 1.0 / share)
        } else {
            width
        };
        let (long, high) = (room, room / share);
        let [red, green, blue] = self.color;
        let turn = if self.diagonal { "rotation:315;" } else { "" };
        let style = format!(
            "position:absolute;margin-left:0;margin-top:0;width:{long:.2}pt;height:{high:.2}pt;\
             {turn}z-index:-251658240;mso-position-horizontal:center;\
             mso-position-horizontal-relative:margin;mso-position-vertical:center;\
             mso-position-vertical-relative:margin"
        );
        let formulas = [
            "sum #0 0 10800",
            "prod #0 2 1",
            "sum 21600 0 @1",
            "sum 0 0 @2",
            "sum 21600 0 @3",
            "if @0 @3 0",
            "if @0 21600 @1",
            "if @0 0 @2",
            "if @0 @4 21600",
            "mid @5 @6",
            "mid @8 @5",
            "mid @7 @8",
            "mid @6 @7",
            "sum @6 0 @5",
        ];
        let formulas = formulas.map(|formula| Element::new(Ns::V, "f").with_attr("eqn", formula));
        let kind = Element::new(Ns::V, "shapetype")
            .with_attr("id", "_x0000_t136")
            .with_attr("coordsize", "21600,21600")
            .with_attr_ns(Ns::O, "spt", "136")
            .with_attr("adj", "10800")
            .with_attr("path", "m@7,l@8,m@5,21600l@6,21600e")
            .with_child(Element::new(Ns::V, "formulas").with_children(formulas))
            .with_child(
                Element::new(Ns::V, "path")
                    .with_attr("textpathok", "t")
                    .with_attr_ns(Ns::O, "connecttype", "custom")
                    .with_attr_ns(Ns::O, "connectlocs", "@9,0;@10,10800;@11,21600;@12,10800")
                    .with_attr_ns(Ns::O, "connectangles", "270,180,90,0"),
            )
            .with_child(
                Element::new(Ns::V, "textpath")
                    .with_attr("on", "t")
                    .with_attr("fitshape", "t"),
            );
        let mut shape = Element::new(Ns::V, "shape")
            .with_attr("id", format!("PowerPlusWaterMarkObject{number}"))
            .with_attr_ns(Ns::O, "spid", format!("_x0000_s{}", 2048 + number))
            .with_attr("type", "#_x0000_t136")
            .with_attr("style", style)
            .with_attr_ns(Ns::O, "allowincell", "f")
            .with_attr("fillcolor", format!("#{red:02x}{green:02x}{blue:02x}"))
            .with_attr("stroked", "f");
        if self.pale {
            shape.push(Element::new(Ns::V, "fill").with_attr("opacity", ".5"));
        }
        shape.push(
            Element::new(Ns::V, "textpath")
                .with_attr(
                    "style",
                    format!("font-family:\"{}\";font-size:1pt", self.font),
                )
                .with_attr("string", self.text.as_str()),
        );
        Element::new(Ns::W, "pict")
            .with_child(kind)
            .with_child(shape)
    }
}
