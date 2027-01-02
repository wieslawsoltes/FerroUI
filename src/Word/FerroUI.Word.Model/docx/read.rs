//! The content of a story from the markup.

use super::drawing::{drawing_attribute, DIAGRAM_DRAWING};
use super::props_read::{author, color_value, revision_kind, Ends};
use super::W;
use crate::chars;
use crate::content::*;
use crate::props::*;
use crate::resources::{Resource, Resources, TEXT_FOLDER};
use crate::Str;
use ferroui_openxml::units::{half_points, on_off};
use ferroui_openxml::xml::{decode, Node, Reader, Start};
use ferroui_openxml::{rel, Element, Ns, Package, Result};
use rustc_hash::FxHashMap;

use std::borrow::Cow;
use std::hash::Hash;
use std::sync::Arc;

/// Whether the model understands a namespace that alternate content asks for.
pub fn understands(ns: Ns) -> bool {
    ns == Ns::WPS
        || ns == Ns::WPG
        || ns == Ns::WPC
        || ns == Ns::WP14
        || ns == Ns::W14
        || ns == Ns::W15
        || ns == Ns::A14
        || ns == Ns::AM3D
        || ns == ferroui_openxml::ink::requirement()
        || ferroui_openxml::compatibility::is_chart_requirement(ns)
}

/// Reads the content of an element with the elements around it.
type ReadContent<'r, 'p> =
    &'r mut dyn FnMut(&mut Context<'p>, &mut Reader<'_>, &Option<Arc<Wrap>>) -> Result<()>;

/// Gives equal values one address.
pub struct Interner<T>(FxHashMap<Arc<T>, ()>);

impl<T> Default for Interner<T> {
    fn default() -> Self {
        Self(FxHashMap::default())
    }
}

impl<T: Eq + Hash> Interner<T> {
    pub fn get(&mut self, value: T) -> Arc<T> {
        if let Some((known, ())) = self.0.get_key_value(&value) {
            return known.clone();
        }
        let value = Arc::new(value);
        self.0.insert(value.clone(), ());
        value
    }
}

/// What is known while a file is read.
pub struct Context<'p> {
    pub package: &'p Package,
    /// The part being read.
    pub part: String,
    pub stories: Vec<Arc<Story>>,
    /// The part each story is in.
    pub story_parts: Vec<String>,
    pub resources: Resources,
    pub headers: FxHashMap<String, StoryId>,
    pub notes: FxHashMap<(bool, i32), StoryId>,
    /// The properties after the last paragraph of the body.
    pub final_section: Option<SectionProps>,
    /// A content control is bound to data.
    pub has_bindings: bool,
    runs: Interner<RunProps>,
    paragraphs: Interner<ParagraphProps>,
    cells: Interner<CellProps>,
    rows: Interner<RowProps>,
    /// The properties of the cells the reader is in.
    open_cells: Vec<CellProps>,
    /// Names of the content of text boxes, so the content a file repeats for older programs
    /// becomes one story.
    boxes: FxHashMap<(String, String), StoryId>,
}

impl<'p> Context<'p> {
    pub fn new(package: &'p Package) -> Self {
        Self {
            package,
            part: String::new(),
            stories: vec![Arc::new(Story::empty(StoryKind::Body))],
            story_parts: vec![String::new()],
            resources: Resources::default(),
            headers: FxHashMap::default(),
            notes: FxHashMap::default(),
            final_section: None,
            has_bindings: false,
            runs: Interner::default(),
            paragraphs: Interner::default(),
            cells: Interner::default(),
            rows: Interner::default(),
            open_cells: Vec::new(),
            boxes: FxHashMap::default(),
        }
    }

    /// Makes room for a story, which can refer to others while it is read.
    pub fn add_story(&mut self, kind: StoryKind) -> StoryId {
        self.stories.push(Arc::new(Story {
            kind,
            blocks: Vec::new(),
        }));
        self.story_parts.push(self.part.clone());
        StoryId(self.stories.len() as u32 - 1)
    }

    /// Reads the content of the element the reader is in as a story.
    pub fn story(&mut self, reader: &mut Reader<'_>, id: StoryId, kind: StoryKind) -> Result<()> {
        let blocks = self.blocks_of(reader)?;
        self.stories[id.0 as usize] = Arc::new(Story { kind, blocks });
        self.story_parts[id.0 as usize].clone_from(&self.part);
        Ok(())
    }

    /// The blocks in the element the reader is in. There is always a paragraph at the end.
    fn blocks_of(&mut self, reader: &mut Reader<'_>) -> Result<Vec<Arc<Block>>> {
        let mut blocks = Vec::new();
        let mut points = Vec::new();
        self.blocks(reader, &mut blocks, &None, &mut points)?;
        if !matches!(
            blocks.last().map(|block| &**block),
            Some(Block::Paragraph(_))
        ) {
            blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
        }
        if !points.is_empty() {
            if let Some(Block::Paragraph(last)) = blocks.last_mut().map(Arc::make_mut) {
                let offset = last.len() as u32;
                last.points
                    .extend(points.into_iter().map(|kind| Point { offset, kind }));
            }
        }
        Ok(blocks)
    }

    /// The header or footer a relationship leads to.
    pub fn header_story(&mut self, id: &str, footer: bool) -> Result<Option<StoryId>> {
        let Some(uri) = self.package.resolve(&self.part, id) else {
            return Ok(None);
        };
        if let Some(&story) = self.headers.get(&uri) {
            return Ok(Some(story));
        }
        let Some(part) = self.package.part(&uri) else {
            return Ok(None);
        };
        let data = part.data()?;
        let text = decode(&data)?;
        let mut reader = Reader::new(&text);
        reader.root()?;
        let kind = if footer {
            StoryKind::Footer
        } else {
            StoryKind::Header
        };
        let story = self.add_story(kind);
        self.headers.insert(uri.clone(), story);
        let outer = std::mem::replace(&mut self.part, uri);
        let read = self.story(&mut reader, story, kind);
        self.part = outer;
        read.map(|()| Some(story))
    }

    /// An element, with the relationships of the part replaced by resources of the document.
    pub fn read_element(&mut self, reader: &mut Reader<'_>) -> Result<Element> {
        let mut element = reader.read_element()?;
        self.localize(&mut element);
        Ok(element)
    }

    fn localize(&mut self, element: &mut Element) {
        let relationships = self.package.rels(&self.part);
        if relationships.is_empty() {
            return;
        }
        let drawing = element
            .is(Ns::DGM, "relIds")
            .then(|| self.diagram_drawing(element))
            .flatten();
        if let Some(target) = drawing {
            let index = self.resources.add(Resource {
                relationship: rel::DIAGRAM_PERSIST_LAYOUT.into(),
                target: target.into(),
                external: false,
            });
            element.set_attr(Ns::R, DIAGRAM_DRAWING, index.to_string());
        }
        for attribute in &mut element.attributes {
            if drawing_attribute(attribute) {
                continue;
            }
            if attribute.ns != Ns::R && !(attribute.ns == Ns::O && &*attribute.local == "relid") {
                continue;
            }
            if let Some(relationship) = relationships.get(&attribute.value) {
                let target = if relationship.external {
                    relationship.target.clone()
                } else if relationship.target.starts_with('#') {
                    // A place in the document, which is no part.
                    format!("{TEXT_FOLDER}{}", relationship.target).into()
                } else {
                    ferroui_openxml::resolve_target(&self.part, &relationship.target).into()
                };
                let index = self.resources.add(Resource {
                    relationship: relationship.rel_type.clone(),
                    target,
                    external: relationship.external,
                });
                attribute.value = index.to_string().into();
            }
        }
        for node in &mut element.children {
            if let Node::Element(child) = node {
                self.localize(child);
            }
        }
    }

    /// The part with the shapes a diagram was saved with. It is the data of the diagram that
    /// names the relationship of it, which is one of the part with the text.
    fn diagram_drawing(&self, ids: &Element) -> Option<String> {
        let relationships = self.package.rels(&self.part);
        let target = |id: &str| {
            let relationship = relationships.get(id)?;
            let target = ferroui_openxml::resolve_target(&self.part, &relationship.target);
            Some(target).filter(|target| self.package.part(target).is_some())
        };
        let data = self.package.part(&target(ids.attr_ns(Ns::R, "dm")?)?)?;
        let data = data.element().ok()?;
        data.descendant(Ns::DSP, "dataModelExt")
            .and_then(|extension| target(extension.attr("relId")?))
            .or_else(|| {
                // Files that do not name it can have only one.
                let mut all = relationships
                    .iter()
                    .filter(|one| *one.rel_type == *rel::DIAGRAM_PERSIST_LAYOUT);
                let only = all.next().filter(|_| all.next().is_none())?;
                target(&only.id)
            })
    }

    /// Reads blocks until the end of the element the reader is in.
    fn blocks(
        &mut self,
        reader: &mut Reader<'_>,
        blocks: &mut Vec<Arc<Block>>,
        wrap: &Option<Arc<Wrap>>,
        points: &mut Vec<PointKind>,
    ) -> Result<()> {
        while let Some(start) = reader.next_child()? {
            if start.ns == W {
                match start.local {
                    "p" => {
                        let mut paragraph = self.paragraph(reader, points)?;
                        paragraph.wrap.clone_from(wrap);
                        blocks.push(Arc::new(Block::Paragraph(paragraph)));
                        continue;
                    }
                    "tbl" => {
                        let mut table = self.table(reader, points)?;
                        // A table without cells has nothing to hold on to.
                        if table.rows.iter().any(|row| !row.cells.is_empty()) {
                            table.wrap.clone_from(wrap);
                            blocks.push(Arc::new(Block::Table(table)));
                        }
                        continue;
                    }
                    "sdt" => {
                        let count = blocks.len();
                        self.control(reader, wrap, &mut |context, reader, wrap| {
                            context.blocks(reader, blocks, wrap, points)
                        })?;
                        if blocks.len() == count {
                            let mut paragraph = Paragraph::default();
                            paragraph.wrap.clone_from(wrap);
                            blocks.push(Arc::new(Block::Paragraph(paragraph)));
                        }
                        continue;
                    }
                    "customXml" | "smartTag" => {
                        let wrap = Some(shell(reader, start, wrap)?);
                        self.blocks(reader, blocks, &wrap, points)?;
                        continue;
                    }
                    "sectPr" => {
                        self.final_section = Some(self.section_props(reader)?);
                        continue;
                    }
                    "tcPr" => {
                        let props = self.cell_props(reader)?;
                        if let Some(cell) = self.open_cells.last_mut() {
                            *cell = props;
                        }
                        continue;
                    }
                    "proofErr" | "customXmlPr" | "smartTagPr" => {
                        reader.skip_element()?;
                        continue;
                    }
                    "ins" | "del" | "moveFrom" | "moveTo" => {
                        self.blocks(reader, blocks, wrap, points)?;
                        continue;
                    }
                    _ => {
                        if let Some(point) = point(reader, start) {
                            points.push(point);
                            reader.skip_element()?;
                            continue;
                        }
                    }
                }
            } else if start.is(Ns::MC, "AlternateContent") {
                self.alternate(reader, &mut |context, reader| {
                    context.blocks(reader, blocks, wrap, points)
                })?;
                continue;
            }
            let element = Arc::new(self.read_element(reader)?);
            blocks.push(Arc::new(Block::Other(Other {
                element,
                wrap: wrap.clone(),
            })));
        }
        Ok(())
    }

    /// Reads the content of the first choice the model understands.
    fn alternate(
        &mut self,
        reader: &mut Reader<'_>,
        read: &mut dyn FnMut(&mut Self, &mut Reader<'_>) -> Result<()>,
    ) -> Result<()> {
        let mut taken = false;
        while let Some(start) = reader.next_child()? {
            let take = match start.local {
                "Choice" => reader.raw_attr("Requires").is_some_and(|requires| {
                    requires
                        .split_ascii_whitespace()
                        .all(|prefix| reader.namespace(prefix).is_some_and(understands))
                }),
                "Fallback" => true,
                _ => false,
            };
            if take && !taken {
                taken = true;
                read(self, reader)?;
            } else {
                reader.skip_element()?;
            }
        }
        Ok(())
    }

    /// Reads a content control, and its content with the control around it.
    fn control(
        &mut self,
        reader: &mut Reader<'_>,
        outer: &Option<Arc<Wrap>>,
        content: ReadContent<'_, 'p>,
    ) -> Result<()> {
        let mut control = Control::default();
        while let Some(start) = reader.next_child()? {
            match start.local {
                "sdtPr" => self.control_props(reader, &mut control)?,
                "sdtEndPr" => control.end_props = Some(Arc::new(reader.read_element()?)),
                "sdtContent" => {
                    let wrap = Wrap::new(
                        outer.clone(),
                        WrapKind::Control(std::mem::take(&mut control)),
                    );
                    content(self, reader, &Some(wrap))?;
                }
                _ => reader.skip_element()?,
            }
        }
        Ok(())
    }

    fn control_props(&mut self, reader: &mut Reader<'_>, control: &mut Control) -> Result<()> {
        let text = |reader: &Reader<'_>| reader.attr("val").map(Str::from);
        while let Some(start) = reader.next_child()? {
            let on = || on_off(reader.raw_attr("val"));
            match (start.ns, start.local) {
                (W, "rPr") => {
                    control.props = Some(Arc::new(self.run_props(reader)?));
                    continue;
                }
                (W, "alias") => control.title = text(reader),
                (W, "tag") => control.tag = text(reader),
                (W, "id") => {
                    control.id = reader.raw_attr("val").and_then(|value| value.parse().ok())
                }
                (W, "lock") => control.lock = reader.raw_attr("val").and_then(ControlLock::parse),
                (W, "placeholder") => {
                    while let Some(start) = reader.next_child()? {
                        if start.is(W, "docPart") {
                            control.placeholder = text(reader);
                        }
                        reader.skip_element()?;
                    }
                    continue;
                }
                (W, "showingPlcHdr") => control.shows_placeholder = on(),
                (W, "temporary") => control.temporary = on(),
                (Ns::W15, "color") => control.color = color_value(reader),
                (Ns::W15, "appearance") => {
                    control.appearance = reader.raw_attr("val").and_then(ControlAppearance::parse);
                }
                (W, "richText") => control.kind = ControlKind::RichText,
                (W, "text") => {
                    let multi_line = reader
                        .raw_attr("multiLine")
                        .is_some_and(|value| on_off(Some(value)));
                    control.kind = ControlKind::Text { multi_line };
                }
                (W, "comboBox" | "dropDownList") => {
                    let mut list = ControlList {
                        items: Vec::new(),
                        last_value: reader.attr("lastValue").map(Str::from),
                    };
                    while let Some(start) = reader.next_child()? {
                        if start.is(W, "listItem") {
                            let value = reader.attr("value").map(Str::from);
                            let shown = reader.attr("displayText").map(Str::from);
                            let shown = shown.or_else(|| value.clone()).unwrap_or_default();
                            list.items.push((shown.clone(), value.unwrap_or(shown)));
                        }
                        reader.skip_element()?;
                    }
                    control.kind = match start.local {
                        "comboBox" => ControlKind::ComboBox(list),
                        _ => ControlKind::DropDown(list),
                    };
                    continue;
                }
                (W, "date") => {
                    let mut date = ControlDate {
                        value: reader.attr("fullDate").map(Str::from),
                        ..ControlDate::default()
                    };
                    while let Some(start) = reader.next_child()? {
                        match start.local {
                            "dateFormat" => date.format = text(reader),
                            "lid" => date.language = text(reader),
                            "storeMappedDataAs" => date.store_as = text(reader),
                            "calendar" => date.calendar = text(reader),
                            _ => {}
                        }
                        reader.skip_element()?;
                    }
                    control.kind = ControlKind::Date(date);
                    continue;
                }
                (Ns::W14, "checkbox") => {
                    let mut check = ControlCheck::default();
                    while let Some(start) = reader.next_child()? {
                        let symbol = || {
                            let font = reader
                                .attr("font")
                                .unwrap_or(Cow::Borrowed("MS Gothic"))
                                .into();
                            let unit = reader
                                .raw_attr("val")
                                .and_then(|value| u16::from_str_radix(value, 16).ok());
                            Some((font, unit?))
                        };
                        match start.local {
                            "checked" => check.checked = on_off(reader.raw_attr("val")),
                            "checkedState" => {
                                check.checked_symbol = symbol().unwrap_or(check.checked_symbol)
                            }
                            "uncheckedState" => {
                                check.unchecked_symbol = symbol().unwrap_or(check.unchecked_symbol)
                            }
                            _ => {}
                        }
                        reader.skip_element()?;
                    }
                    control.kind = ControlKind::CheckBox(check);
                    continue;
                }
                (W, "picture") => control.kind = ControlKind::Picture,
                (W, "equation") => control.kind = ControlKind::Equation,
                (W, "group") => control.kind = ControlKind::Group,
                (W, "citation") => control.kind = ControlKind::Citation,
                (W, "bibliography") => control.kind = ControlKind::Bibliography,
                (W, "docPartObj" | "docPartList") => {
                    let (mut gallery, mut category, mut unique) = (None, None, false);
                    while let Some(start) = reader.next_child()? {
                        match start.local {
                            "docPartGallery" => gallery = text(reader),
                            "docPartCategory" => category = text(reader),
                            "docPartUnique" => unique = on_off(reader.raw_attr("val")),
                            _ => {}
                        }
                        reader.skip_element()?;
                    }
                    let list = start.local == "docPartList";
                    control.kind = ControlKind::Gallery {
                        list,
                        gallery,
                        category,
                        unique,
                    };
                    continue;
                }
                (Ns::W15, "repeatingSection") => {
                    let element = reader.read_element()?;
                    let element = (!element.children.is_empty()).then(|| Arc::new(element));
                    control.kind = ControlKind::RepeatingSection(element);
                    continue;
                }
                (Ns::W15, "repeatingSectionItem") => control.kind = ControlKind::RepeatingItem,
                _ => {
                    self.has_bindings |= start.local == "dataBinding";
                    control.extra.push(Arc::new(self.read_element(reader)?));
                    continue;
                }
            }
            reader.skip_element()?;
        }
        Ok(())
    }

    fn paragraph(
        &mut self,
        reader: &mut Reader<'_>,
        before: &mut Vec<PointKind>,
    ) -> Result<Paragraph> {
        let mut paragraph = Paragraph {
            id: reader
                .raw_attr("paraId")
                .and_then(|id| u32::from_str_radix(id, 16).ok()),
            points: before
                .drain(..)
                .map(|kind| Point { offset: 0, kind })
                .collect(),
            ..Paragraph::default()
        };
        self.inline(reader, &mut paragraph, &None)?;
        paragraph.text.shrink_to_fit();
        paragraph.runs.shrink_to_fit();
        Ok(paragraph)
    }

    /// Reads the content of a paragraph until the end of the element the reader is in.
    fn inline(
        &mut self,
        reader: &mut Reader<'_>,
        paragraph: &mut Paragraph,
        wrap: &Option<Arc<Wrap>>,
    ) -> Result<()> {
        while let Some(start) = reader.next_child()? {
            if start.ns == W {
                match start.local {
                    "r" => {
                        self.run(reader, paragraph, wrap)?;
                        continue;
                    }
                    "pPr" => {
                        let mut ends = Ends::default();
                        let props = self.paragraph_props(reader, &mut ends)?;
                        paragraph.props = self.paragraphs.get(props);
                        paragraph.mark = self.runs.get(ends.mark);
                        paragraph.mark_revisions = ends.revisions;
                        paragraph.section = ends.section.map(Arc::new);
                        continue;
                    }
                    "hyperlink" => {
                        let text = |name: &str| reader.attr(name).map(Str::from);
                        let target = reader.attr_ns(Ns::R, "id").and_then(|id| {
                            let relationship = self.package.rels(&self.part).get(&id)?;
                            Some(relationship.target.clone())
                        });
                        let link = Hyperlink {
                            target,
                            anchor: text("anchor"),
                            tooltip: text("tooltip"),
                            frame: text("tgtFrame"),
                            location: text("docLocation"),
                            history: reader.raw_attr("history").map(|value| on_off(Some(value))),
                        };
                        let wrap = Some(Wrap::new(wrap.clone(), WrapKind::Hyperlink(link)));
                        self.inline(reader, paragraph, &wrap)?;
                        continue;
                    }
                    "sdt" | "smartTag" | "customXml" | "dir" | "bdo" => {
                        let ahead = reader.clone();
                        let before = (paragraph.text.len(), paragraph.points.len());
                        if start.local == "sdt" {
                            self.control(reader, wrap, &mut |context, reader, wrap| {
                                context.inline(reader, paragraph, wrap)
                            })?;
                        } else {
                            let wrap = Some(shell(reader, start, wrap)?);
                            self.inline(reader, paragraph, &wrap)?;
                        }
                        // One without content has no text to hold on to, and is kept as a point.
                        if before == (paragraph.text.len(), paragraph.points.len()) {
                            let element = Arc::new(self.read_element(&mut { ahead })?);
                            let kind = PointKind::Other(element);
                            paragraph.points.push(Point {
                                offset: paragraph.len() as u32,
                                kind,
                            });
                        }
                        continue;
                    }
                    "fldSimple" => {
                        self.simple_field(reader, paragraph, wrap)?;
                        continue;
                    }
                    "proofErr" | "customXmlPr" | "smartTagPr" => {
                        reader.skip_element()?;
                        continue;
                    }
                    local => {
                        if let Some(kind) = revision_kind(local) {
                            let revision = Revision {
                                kind,
                                author: author(reader),
                            };
                            let wrap = Some(Wrap::new(wrap.clone(), WrapKind::Revision(revision)));
                            self.inline(reader, paragraph, &wrap)?;
                            continue;
                        }
                        if let Some(kind) = point(reader, start) {
                            paragraph.points.push(Point {
                                offset: paragraph.len() as u32,
                                kind,
                            });
                            reader.skip_element()?;
                            continue;
                        }
                    }
                }
            } else if start.is(Ns::MC, "AlternateContent") {
                self.alternate(reader, &mut |context, reader| {
                    context.inline(reader, paragraph, wrap)
                })?;
                continue;
            } else if start.ns == Ns::M && matches!(start.local, "oMath" | "oMathPara") {
                let element = Arc::new(self.read_element(reader)?);
                paragraph.push_object(
                    Object::Equation(Equation { element }),
                    &Arc::default(),
                    wrap.clone(),
                );
                continue;
            } else if start.ns == Ns::M && matches!(start.local, "r" | "ctrlPr") {
                reader.skip_element()?;
                continue;
            }
            let element = Arc::new(self.read_element(reader)?);
            if element.children.is_empty() {
                let kind = PointKind::Other(element);
                paragraph.points.push(Point {
                    offset: paragraph.len() as u32,
                    kind,
                });
            } else {
                paragraph.push_object(Object::Other(element), &Arc::default(), wrap.clone());
            }
        }
        Ok(())
    }

    /// A field whose code is an attribute becomes one with marks.
    fn simple_field(
        &mut self,
        reader: &mut Reader<'_>,
        paragraph: &mut Paragraph,
        wrap: &Option<Arc<Wrap>>,
    ) -> Result<()> {
        let on = |name: &str| {
            reader
                .raw_attr(name)
                .is_some_and(|value| on_off(Some(value)))
        };
        let mark = FieldMark {
            dirty: on("dirty"),
            locked: on("fldLock"),
            data: Vec::new(),
        };
        let code = reader.attr("instr").unwrap_or_default();
        let props = Arc::default();
        paragraph.push_object(Object::FieldBegin(mark), &props, wrap.clone());
        paragraph.push_units(&code, &props, Content::Code, wrap.clone());
        paragraph.push_object(Object::FieldSeparator, &props, wrap.clone());
        let result = paragraph.runs.len();
        self.inline(reader, paragraph, wrap)?;
        // The marks look as the result does.
        if let Some(props) = paragraph.runs.get(result).map(|run| run.props.clone()) {
            for run in &mut paragraph.runs[..result][result.saturating_sub(3)..] {
                run.props = props.clone();
            }
            paragraph.push_object(Object::FieldEnd, &props, wrap.clone());
        } else {
            paragraph.push_object(Object::FieldEnd, &props, wrap.clone());
        }
        Ok(())
    }

    fn run(
        &mut self,
        reader: &mut Reader<'_>,
        paragraph: &mut Paragraph,
        wrap: &Option<Arc<Wrap>>,
    ) -> Result<()> {
        let mut props = Arc::default();
        self.run_content(reader, paragraph, wrap, &mut props)
    }

    fn run_content(
        &mut self,
        reader: &mut Reader<'_>,
        paragraph: &mut Paragraph,
        wrap: &Option<Arc<Wrap>>,
        props: &mut Arc<RunProps>,
    ) -> Result<()> {
        // Characters that are not pushed to a run yet.
        let mut length = 0;
        macro_rules! flush {
            () => {
                if length > 0 {
                    paragraph.push_run(
                        std::mem::take(&mut length),
                        props,
                        Content::Text,
                        wrap.clone(),
                    );
                }
            };
        }
        macro_rules! object {
            ($object:expr) => {{
                let object = $object;
                flush!();
                paragraph.push_object(object, props, wrap.clone());
            }};
        }
        while let Some(start) = reader.next_child()? {
            if start.ns != W {
                if start.is(Ns::MC, "AlternateContent") {
                    flush!();
                    let element = self.read_element(reader)?;
                    self.alternate_run(element, paragraph, wrap, props)?;
                    continue;
                }
                flush!();
                let element = Arc::new(self.read_element(reader)?);
                paragraph.push_object(Object::Other(element), props, wrap.clone());
                continue;
            }
            match start.local {
                "t" | "delText" => {
                    let keep = reader.raw_attr("space") == Some("preserve");
                    let text = reader.text_content()?;
                    length += push_text(&mut paragraph.text, &text, keep);
                    continue;
                }
                "rPr" => {
                    let read = self.run_props(reader)?;
                    *props = self.runs.get(read);
                    continue;
                }
                "tab" => push_unit(paragraph, &mut length, chars::TAB),
                "br" => {
                    let clear = reader
                        .raw_attr("clear")
                        .and_then(BreakClear::parse)
                        .unwrap_or(BreakClear::None);
                    match reader.raw_attr("type") {
                        Some("page") => push_unit(paragraph, &mut length, chars::PAGE_BREAK),
                        Some("column") => push_unit(paragraph, &mut length, chars::COLUMN_BREAK),
                        _ if clear != BreakClear::None => object!(Object::Break(clear)),
                        _ => push_unit(paragraph, &mut length, chars::LINE_BREAK),
                    }
                }
                "cr" => push_unit(paragraph, &mut length, chars::RETURN),
                "noBreakHyphen" => push_unit(paragraph, &mut length, chars::NO_BREAK_HYPHEN),
                "softHyphen" => push_unit(paragraph, &mut length, chars::SOFT_HYPHEN),
                "instrText" | "delInstrText" => {
                    flush!();
                    let keep = reader.raw_attr("space") == Some("preserve");
                    let text = reader.text_content()?;
                    let count = push_text(&mut paragraph.text, &text, keep);
                    paragraph.push_run(count, props, Content::Code, wrap.clone());
                    continue;
                }
                "fldChar" => {
                    let on = |name: &str| {
                        reader
                            .raw_attr(name)
                            .is_some_and(|value| on_off(Some(value)))
                    };
                    match reader.raw_attr("fldCharType") {
                        Some("begin") => {
                            let mark = FieldMark {
                                dirty: on("dirty"),
                                locked: on("fldLock"),
                                data: self
                                    .read_element(reader)?
                                    .elements()
                                    .cloned()
                                    .map(Arc::new)
                                    .collect(),
                            };
                            object!(Object::FieldBegin(mark));
                            continue;
                        }
                        Some("separate") => object!(Object::FieldSeparator),
                        Some("end") => object!(Object::FieldEnd),
                        _ => {}
                    }
                }
                "sym" => {
                    let unit = reader
                        .raw_attr("char")
                        .and_then(|unit| u16::from_str_radix(unit, 16).ok());
                    if let Some(unit) = unit {
                        object!(Object::Symbol {
                            font: reader.attr("font").unwrap_or_default().into(),
                            unit
                        });
                    }
                }
                "ptab" => object!(Object::Tab {
                    alignment: reader
                        .raw_attr("alignment")
                        .and_then(TabAlignment::parse)
                        .unwrap_or(TabAlignment::Left),
                    base: reader
                        .raw_attr("relativeTo")
                        .and_then(TabBase::parse)
                        .unwrap_or(TabBase::Margin),
                    leader: reader
                        .raw_attr("leader")
                        .and_then(TabLeader::parse)
                        .unwrap_or(TabLeader::None),
                }),
                "footnoteReference" | "endnoteReference" => {
                    let endnote = start.local == "endnoteReference";
                    let id = reader.raw_attr("id").and_then(|id| id.parse().ok());
                    let story = id.and_then(|id| self.notes.get(&(endnote, id))).copied();
                    if let Some(story) = story {
                        let custom_mark = reader
                            .raw_attr("customMarkFollows")
                            .is_some_and(|on| on_off(Some(on)));
                        object!(Object::Note {
                            endnote,
                            story,
                            custom_mark
                        });
                    }
                }
                "footnoteRef" => object!(Object::NoteNumber { endnote: false }),
                "endnoteRef" => object!(Object::NoteNumber { endnote: true }),
                "commentReference" => {
                    if let Some(id) = reader.raw_attr("id").and_then(|id| id.parse().ok()) {
                        object!(Object::Comment { id });
                    }
                }
                "annotationRef" => object!(Object::CommentNumber),
                "separator" => object!(Object::Separator),
                "continuationSeparator" => object!(Object::ContinuationSeparator),
                "lastRenderedPageBreak" => {}
                "drawing" | "pict" | "object" => {
                    let element = self.read_element(reader)?;
                    object!(self.drawing(element)?);
                    continue;
                }
                "ruby" => {
                    let element = self.read_element(reader)?;
                    object!(Object::Ruby(self.ruby(element)?));
                    continue;
                }
                local => match ValueKind::parse(local) {
                    Some(kind) => object!(Object::Value(kind)),
                    None => {
                        let element = Arc::new(self.read_element(reader)?);
                        object!(Object::Other(element));
                        continue;
                    }
                },
            }
            reader.skip_element()?;
        }
        flush!();
        Ok(())
    }

    /// Alternate content in a run: one object where it is about a drawing, or the content of the
    /// choice the model understands.
    fn alternate_run(
        &mut self,
        element: Element,
        paragraph: &mut Paragraph,
        wrap: &Option<Arc<Wrap>>,
        props: &mut Arc<RunProps>,
    ) -> Result<()> {
        let Some(chosen) = ferroui_openxml::compatibility::select(&element, understands) else {
            return Ok(());
        };
        let is_drawing = |child: &Element| {
            child.ns == W && matches!(&*child.local, "drawing" | "pict" | "object")
        };
        if chosen.elements().any(is_drawing) {
            let object = self.drawing(element)?;
            paragraph.push_object(object, props, wrap.clone());
            return Ok(());
        }
        // The relationships are resources already; the text goes through the reader once more.
        let text = chosen.to_xml();
        let mut reader = Reader::new(&text);
        reader.root()?;
        let outer = std::mem::take(&mut self.part);
        let read = self.run_content(&mut reader, paragraph, wrap, props);
        self.part = outer;
        read
    }

    /// Makes a drawing of an element whose relationships are resources already.
    fn drawing(&mut self, mut element: Element) -> Result<Object> {
        let mut stories = Vec::new();
        self.text_boxes(&mut element, &mut stories)?;
        Ok(Object::Drawing(Drawing::from_element(element, stories)))
    }

    /// Takes the content of text boxes out of a drawing.
    fn text_boxes(&mut self, element: &mut Element, stories: &mut Vec<StoryId>) -> Result<()> {
        for child in element.elements_mut() {
            if child.is(W, "txbxContent") {
                let text = child.to_xml();
                let key = (self.part.clone(), text);
                let story = match self.boxes.get(&key) {
                    // The same content twice in one drawing is the form for older programs.
                    Some(&story) if stories.contains(&story) => story,
                    _ => {
                        let story = self.add_story(StoryKind::TextBox);
                        let mut reader = Reader::new(&key.1);
                        reader.root()?;
                        let home = std::mem::take(&mut self.part);
                        let read = self.story(&mut reader, story, StoryKind::TextBox);
                        self.part = home;
                        self.story_parts[story.0 as usize].clone_from(&self.part);
                        read?;
                        self.boxes.insert(key, story);
                        story
                    }
                };
                if !stories.contains(&story) {
                    stories.push(story);
                }
                child.children = vec![Node::Element(story_element(story))];
            } else {
                self.text_boxes(child, stories)?;
            }
        }
        Ok(())
    }

    fn ruby(&mut self, element: Element) -> Result<Ruby> {
        let props = element.child(W, "rubyPr");
        let value = |local: &str| props.and_then(|props| props.child_val(W, local));
        let size = value("hps").and_then(half_points).unwrap_or(10);
        let raise = value("hpsRaise").and_then(half_points).unwrap_or(18);
        let alignment = value("rubyAlign").unwrap_or("center").into();
        let mut parts = |local: &str| -> Result<Vec<(Arc<str>, Arc<RunProps>)>> {
            let Some(content) = element.child(W, local) else {
                return Ok(Vec::new());
            };
            let text = content.to_xml();
            let mut reader = Reader::new(&text);
            reader.root()?;
            let mut paragraph = Paragraph::default();
            self.inline(&mut reader, &mut paragraph, &None)?;
            let text = |start: usize, run: &Run| {
                String::from_utf16_lossy(&paragraph.text[start..start + run.length as usize]).into()
            };
            Ok(paragraph
                .spans()
                .filter(|(_, run)| matches!(run.content, Content::Text))
                .map(|(start, run)| (text(start, run), run.props.clone()))
                .collect())
        };
        let base = parts("rubyBase")?;
        let text = parts("rt")?;
        Ok(Ruby {
            base,
            text,
            alignment,
            size,
            raise,
            element: Arc::new(element),
        })
    }

    fn table(&mut self, reader: &mut Reader<'_>, points: &mut Vec<PointKind>) -> Result<Table> {
        let mut table = Table::default();
        self.rows(reader, &mut table, &None, points)?;
        Ok(table)
    }

    fn rows(
        &mut self,
        reader: &mut Reader<'_>,
        table: &mut Table,
        wrap: &Option<Arc<Wrap>>,
        points: &mut Vec<PointKind>,
    ) -> Result<()> {
        while let Some(start) = reader.next_child()? {
            match (start.ns, start.local) {
                (W, "tblPr") => table.props = Arc::new(self.table_props(reader)?),
                (W, "tblGrid") => {
                    while let Some(start) = reader.next_child()? {
                        if start.is(W, "gridCol") {
                            let width =
                                reader.raw_attr("w").and_then(ferroui_openxml::units::twips);
                            table.grid.push(width.unwrap_or(0));
                        }
                        reader.skip_element()?;
                    }
                }
                (W, "tr") => {
                    let row = self.row(reader, wrap, points)?;
                    table.rows.push(Arc::new(row));
                }
                (W, "sdt") => self.control(reader, wrap, &mut |context, reader, wrap| {
                    context.rows(reader, table, wrap, points)
                })?,
                (W, "customXml") => {
                    let wrap = Some(shell(reader, start, wrap)?);
                    self.rows(reader, table, &wrap, points)?;
                }
                (W, "ins" | "del" | "moveFrom" | "moveTo") => {
                    self.rows(reader, table, wrap, points)?
                }
                (Ns::MC, "AlternateContent") => {
                    self.alternate(reader, &mut |context, reader| {
                        context.rows(reader, table, wrap, points)
                    })?;
                }
                _ => {
                    points.extend(point(reader, start));
                    reader.skip_element()?;
                }
            }
        }
        Ok(())
    }

    fn row(
        &mut self,
        reader: &mut Reader<'_>,
        wrap: &Option<Arc<Wrap>>,
        points: &mut Vec<PointKind>,
    ) -> Result<Row> {
        let id = reader
            .raw_attr("paraId")
            .and_then(|id| u32::from_str_radix(id, 16).ok());
        let mut props = RowProps::default();
        let mut cells = Vec::new();
        self.cells(reader, &mut props, &mut cells, &None, points)?;
        Ok(Row {
            props: self.rows.get(props),
            cells,
            wrap: wrap.clone(),
            id,
        })
    }

    fn cells(
        &mut self,
        reader: &mut Reader<'_>,
        props: &mut RowProps,
        cells: &mut Vec<Arc<Cell>>,
        wrap: &Option<Arc<Wrap>>,
        points: &mut Vec<PointKind>,
    ) -> Result<()> {
        while let Some(start) = reader.next_child()? {
            match (start.ns, start.local) {
                (W, "trPr") => {
                    let exceptions = props.exceptions.take();
                    *props = self.row_props(reader)?;
                    props.exceptions = exceptions;
                }
                (W, "tblPrEx") => props.exceptions = Some(Arc::new(self.table_props(reader)?)),
                (W, "tc") => {
                    let cell = self.cell(reader, wrap, points)?;
                    cells.push(Arc::new(cell));
                }
                (W, "sdt") => self.control(reader, wrap, &mut |context, reader, wrap| {
                    context.cells(reader, props, cells, wrap, points)
                })?,
                (W, "customXml") => {
                    let wrap = Some(shell(reader, start, wrap)?);
                    self.cells(reader, props, cells, &wrap, points)?;
                }
                (Ns::MC, "AlternateContent") => {
                    self.alternate(reader, &mut |context, reader| {
                        context.cells(reader, props, cells, wrap, points)
                    })?;
                }
                _ => {
                    points.extend(point(reader, start));
                    reader.skip_element()?;
                }
            }
        }
        Ok(())
    }

    fn cell(
        &mut self,
        reader: &mut Reader<'_>,
        wrap: &Option<Arc<Wrap>>,
        points: &mut Vec<PointKind>,
    ) -> Result<Cell> {
        let mut blocks = Vec::new();
        self.open_cells.push(CellProps::default());
        let read = self.blocks(reader, &mut blocks, &None, points);
        let props = self.open_cells.pop().unwrap_or_default();
        read?;
        if !matches!(
            blocks.last().map(|block| &**block),
            Some(Block::Paragraph(_))
        ) {
            blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
        }
        Ok(Cell {
            props: self.cells.get(props),
            blocks,
            wrap: wrap.clone(),
        })
    }
}

/// Adds the characters of `w:t`, and returns their number. Line ends in the file are spaces.
fn push_text(out: &mut Vec<u16>, text: &str, keep: bool) -> usize {
    let text = if keep {
        text
    } else {
        text.trim_matches([' ', '\n', '\r', '\t'])
    };
    let before = out.len();
    if text.is_ascii() {
        out.extend(text.bytes().filter_map(plain_unit));
    } else {
        out.extend(text.encode_utf16().filter_map(|unit| match unit {
            0..0x80 => plain_unit(unit as u8),
            chars::OBJECT => None,
            unit => Some(unit),
        }));
    }
    out.len() - before
}

fn plain_unit(byte: u8) -> Option<u16> {
    match byte {
        b'\n' | b'\r' => Some(u16::from(b' ')),
        b'\t' => Some(chars::TAB),
        0..0x20 => None,
        byte => Some(byte.into()),
    }
}

fn push_unit(paragraph: &mut Paragraph, length: &mut usize, unit: u16) {
    paragraph.text.push(unit);
    *length += 1;
}

/// An element around content, without the content. Its properties are its first child.
fn shell(reader: &Reader<'_>, start: Start<'_>, outer: &Option<Arc<Wrap>>) -> Result<Arc<Wrap>> {
    let mut element = bare(reader, start);
    let mut ahead = reader.clone();
    if let Some(first) = ahead.next_child()? {
        if matches!(first.local, "customXmlPr" | "smartTagPr") {
            element.push(ahead.read_element()?);
        }
    }
    Ok(Wrap::new(
        outer.clone(),
        WrapKind::Element(Arc::new(element)),
    ))
}

/// The element just started with its attributes only.
fn bare(reader: &Reader<'_>, start: Start<'_>) -> Element {
    let mut element = Element::new(start.ns, start.local);
    for attribute in reader.attributes() {
        let ns = reader
            .namespace(attribute.prefix)
            .filter(|_| !attribute.prefix.is_empty());
        element.set_attr(ns.unwrap_or(Ns::NONE), attribute.local, attribute.value());
    }
    element
}

/// The point an empty element like `w:bookmarkStart` stands for.
fn point(reader: &Reader<'_>, start: Start<'_>) -> Option<PointKind> {
    let id = || {
        reader
            .raw_attr("id")
            .and_then(|id| id.parse::<i64>().ok())
            .map(|id| id as u32)
    };
    let text = |name: &str| reader.attr(name).map(Str::from);
    let columns = || {
        let column = |name: &str| reader.raw_attr(name)?.parse::<u16>().ok();
        Some((column("colFirst")?, column("colLast")?))
    };
    Some(match start.local {
        "bookmarkStart" => PointKind::BookmarkStart {
            id: id()?,
            name: text("name").unwrap_or_default(),
            columns: columns(),
        },
        "bookmarkEnd" => PointKind::BookmarkEnd { id: id()? },
        "commentRangeStart" => PointKind::CommentStart { id: id()? },
        "commentRangeEnd" => PointKind::CommentEnd { id: id()? },
        "permStart" => PointKind::PermissionStart {
            id: text("id")?,
            editor: text("ed"),
            group: text("edGrp"),
            columns: columns(),
        },
        "permEnd" => PointKind::PermissionEnd { id: text("id")? },
        "moveFromRangeStart" | "moveToRangeStart" => PointKind::MoveStart {
            from: start.local == "moveFromRangeStart",
            id: id()?,
            name: text("name").unwrap_or_default(),
            author: author(reader),
        },
        "moveFromRangeEnd" | "moveToRangeEnd" => PointKind::MoveEnd {
            from: start.local == "moveFromRangeEnd",
            id: id()?,
        },
        "customXmlInsRangeStart"
        | "customXmlInsRangeEnd"
        | "customXmlDelRangeStart"
        | "customXmlDelRangeEnd"
        | "customXmlMoveFromRangeStart"
        | "customXmlMoveFromRangeEnd"
        | "customXmlMoveToRangeStart"
        | "customXmlMoveToRangeEnd" => PointKind::Other(Arc::new(bare(reader, start))),
        _ => return None,
    })
}
