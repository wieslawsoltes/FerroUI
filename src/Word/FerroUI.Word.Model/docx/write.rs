//! The content of a story as markup.

use super::drawing::{drawing_attribute, DIAGRAM_DRAWING};
use super::props_write::revision_name;
use super::W;
use crate::chars;
use crate::content::*;
use crate::props::*;
use crate::resources::Resource;
use crate::{Document, Str};
use ferroui_openxml::xml::{Node, Writer};
use ferroui_openxml::{rel, relative_target, Element, Ns, Relationships};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::sync::Arc;

/// The names things get in the file.
#[derive(Default)]
pub struct Names {
    /// The parts of the headers and footers.
    pub headers: FxHashMap<StoryId, String>,
    /// The numbers of the notes.
    pub notes: FxHashMap<StoryId, i32>,
    /// The identifiers of the last paragraphs of comments that have none of their own.
    pub comments: FxHashMap<StoryId, u32>,
    /// The number of the last annotation.
    pub annotation: i64,
    /// The data of diagrams, with the relationship each has to name for its shapes.
    pub diagrams: Vec<(Str, Str)>,
}

/// Writes one part of a file.
pub struct PartWriter<'d> {
    pub out: Writer,
    pub document: &'d Document,
    pub names: &'d mut Names,
    /// The name of the part and its relationships.
    pub part: String,
    pub relationships: Relationships,
}

/// The namespaces a part of the word processor declares at its root.
pub const DECLARATIONS: [(&str, Ns); 17] = [
    ("w", Ns::W),
    ("r", Ns::R),
    ("m", Ns::M),
    ("mc", Ns::MC),
    ("wp", Ns::WP),
    ("a", Ns::A),
    ("pic", Ns::PIC),
    ("v", Ns::V),
    ("o", Ns::O),
    ("w10", Ns::W10),
    ("w14", Ns::W14),
    ("w15", Ns::W15),
    ("wp14", Ns::WP14),
    ("wps", Ns::WPS),
    ("wpg", Ns::WPG),
    ("wpc", Ns::WPC),
    ("w16cid", Ns::W16CID),
];

/// The prefixes of them that older programs may skip.
const IGNORABLE: &str = "w14 w15 wp14 w16cid";

impl<'d> PartWriter<'d> {
    pub fn new(
        document: &'d Document,
        names: &'d mut Names,
        part: &str,
        relationships: Relationships,
    ) -> Self {
        Self {
            out: Writer::part(),
            document,
            names,
            part: part.to_owned(),
            relationships,
        }
    }

    /// Starts the root element of a part.
    pub fn root(&mut self, local: &str) {
        let declarations = DECLARATIONS.map(|(prefix, ns)| (Str::from(prefix), ns));
        self.out
            .start_with(W, local, &declarations)
            .attr_ns(Ns::MC, "Ignorable", IGNORABLE);
    }

    pub fn next_annotation(&mut self) -> i64 {
        self.names.annotation += 1;
        self.names.annotation
    }

    fn relationship(&mut self, resource: &Resource) -> Str {
        let target = if resource.external {
            resource.target.to_string()
        } else {
            relative_target(&self.part, &resource.target)
        };
        self.relationships
            .get_or_add(&resource.relationship, &target, resource.external)
    }

    pub fn header_relationship(&mut self, header: &HeaderRef) -> Option<Str> {
        let uri = self.names.headers.get(&header.story)?;
        let target = relative_target(&self.part, uri);
        let kind = if header.footer {
            rel::FOOTER
        } else {
            rel::HEADER
        };
        Some(self.relationships.get_or_add(kind, &target, false))
    }

    /// Writes an element of the document: its resources become relationships, its stories text.
    pub fn element(&mut self, element: &Element) {
        if let Some(story) = element_story(element) {
            if let Some(story) = self.document.story(story).cloned() {
                self.blocks(&story.blocks);
            }
            return;
        }
        let mut shell = Element {
            ns: element.ns,
            local: element.local.clone(),
            declarations: element.declarations.clone(),
            attributes: element.attributes.clone(),
            children: Vec::new(),
        };
        if shell.is(Ns::DGM, "relIds") {
            self.diagram(&mut shell);
        }
        for attribute in &mut shell.attributes {
            let refers =
                attribute.ns == Ns::R || (attribute.ns == Ns::O && &*attribute.local == "relid");
            let resource = refers
                .then(|| self.document.resources.of_attribute(&attribute.value))
                .flatten();
            if let Some(resource) = resource.cloned() {
                attribute.value = self.relationship(&resource);
            }
        }
        self.out.open(&shell);
        for node in &element.children {
            match node {
                Node::Element(child) => self.element(child),
                Node::Text(text) => {
                    self.out.text(text);
                }
            }
        }
        self.out.end();
    }

    /// The part with the shapes of a diagram has a relationship, and the data names it.
    fn diagram(&mut self, ids: &mut Element) {
        let resources = &self.document.resources;
        let resource = |name: &str| resources.of_attribute(ids.attr_ns(Ns::R, name)?).cloned();
        let (data, drawing) = (resource("dm"), resource(DIAGRAM_DRAWING));
        ids.attributes
            .retain(|attribute| !drawing_attribute(attribute));
        if let (Some(data), Some(drawing)) = (data, drawing) {
            let id = self.relationship(&drawing);
            self.names.diagrams.push((data.target, id));
        }
    }

    /// Ends and starts elements so that those around the next content are `wrap` and its
    /// parents. `between` is written where both have the same elements around them.
    fn wraps(
        &mut self,
        open: &mut SmallVec<[Arc<Wrap>; 4]>,
        wrap: Option<&Arc<Wrap>>,
        between: impl FnOnce(&mut Self),
    ) {
        let chain = Wrap::outside_in(wrap);
        let shared = open
            .iter()
            .zip(&chain)
            .take_while(|(one, other)| Arc::ptr_eq(one, other))
            .count();
        while open.len() > shared {
            if let Some(closed) = open.pop() {
                self.end_wrap(&closed);
            }
        }
        between(self);
        for wrap in &chain[shared..] {
            self.start_wrap(wrap);
            open.push(Arc::clone(wrap));
        }
    }

    fn start_wrap(&mut self, wrap: &Wrap) {
        match &wrap.kind {
            WrapKind::Hyperlink(link) => {
                let id = link
                    .target
                    .as_ref()
                    .map(|target| self.relationships.get_or_add(rel::HYPERLINK, target, true));
                self.out.start(W, "hyperlink");
                if let Some(id) = id {
                    self.out.attr_ns(Ns::R, "id", &id);
                }
                for (name, value) in [
                    ("tgtFrame", &link.frame),
                    ("tooltip", &link.tooltip),
                    ("docLocation", &link.location),
                    ("anchor", &link.anchor),
                ] {
                    if let Some(value) = value {
                        self.out.attr_ns(W, name, value);
                    }
                }
                if let Some(history) = link.history {
                    self.out
                        .attr_ns(W, "history", if history { "1" } else { "0" });
                }
            }
            WrapKind::Revision(revision) => {
                self.start_author(revision_name(revision.kind), &revision.author)
            }
            WrapKind::Control(control) => {
                self.out.start(W, "sdt");
                self.control_props(control);
                if let Some(end) = &control.end_props {
                    self.element(end);
                }
                self.out.start(W, "sdtContent");
            }
            WrapKind::Element(element) => {
                self.out.open(element);
                for child in element.elements() {
                    self.element(child);
                }
            }
        }
    }

    fn end_wrap(&mut self, wrap: &Wrap) {
        self.out.end();
        if matches!(wrap.kind, WrapKind::Control(_)) {
            self.out.end();
        }
    }

    fn control_props(&mut self, control: &Control) {
        let text = |writer: &mut Self, local: &str, value: &Option<Str>| {
            if let Some(value) = value {
                writer.out.val(W, local, value);
            }
        };
        self.out.start(W, "sdtPr");
        if let Some(props) = &control.props {
            self.run_props_element(props, &[]);
        }
        text(self, "alias", &control.title);
        text(self, "tag", &control.tag);
        if let Some(id) = control.id {
            self.out.start(W, "id").attr_int(W, "val", id.into()).end();
        }
        if let Some(lock) = control.lock {
            self.out.val(W, "lock", lock.name());
        }
        if let Some(placeholder) = &control.placeholder {
            self.out
                .start(W, "placeholder")
                .val(W, "docPart", placeholder)
                .end();
        }
        if control.shows_placeholder {
            self.out.empty(W, "showingPlcHdr");
        }
        let data_binding = |element: &&Arc<Element>| &*element.local == "dataBinding";
        for element in control.extra.iter().filter(data_binding) {
            self.element(element);
        }
        if let Some(color) = &control.color {
            self.color_element(Ns::W15, color);
        }
        if let Some(appearance) = control.appearance {
            self.out.val(Ns::W15, "appearance", appearance.name());
        }
        if control.temporary {
            self.out.empty(W, "temporary");
        }
        for element in control
            .extra
            .iter()
            .filter(|element| !data_binding(element))
        {
            self.element(element);
        }
        match &control.kind {
            ControlKind::Any => {}
            ControlKind::RichText => {
                self.out.empty(W, "richText");
            }
            ControlKind::Text { multi_line } => {
                self.out.start(W, "text");
                if *multi_line {
                    self.out.attr_ns(W, "multiLine", "1");
                }
                self.out.end();
            }
            ControlKind::ComboBox(list) | ControlKind::DropDown(list) => {
                let combo = matches!(control.kind, ControlKind::ComboBox(_));
                self.out
                    .start(W, if combo { "comboBox" } else { "dropDownList" });
                if let Some(value) = &list.last_value {
                    self.out.attr_ns(W, "lastValue", value);
                }
                for (shown, value) in &list.items {
                    self.out
                        .start(W, "listItem")
                        .attr_ns(W, "displayText", shown)
                        .attr_ns(W, "value", value)
                        .end();
                }
                self.out.end();
            }
            ControlKind::Date(date) => {
                self.out.start(W, "date");
                if let Some(value) = &date.value {
                    self.out.attr_ns(W, "fullDate", value);
                }
                text(self, "dateFormat", &date.format);
                text(self, "lid", &date.language);
                text(self, "storeMappedDataAs", &date.store_as);
                text(self, "calendar", &date.calendar);
                self.out.end();
            }
            ControlKind::CheckBox(check) => {
                let ns = Ns::W14;
                self.out.start(ns, "checkbox").val(
                    ns,
                    "checked",
                    if check.checked { "1" } else { "0" },
                );
                for (name, (font, unit)) in [
                    ("checkedState", &check.checked_symbol),
                    ("uncheckedState", &check.unchecked_symbol),
                ] {
                    self.out
                        .start(ns, name)
                        .attr_ns(ns, "val", &format!("{unit:04X}"))
                        .attr_ns(ns, "font", font)
                        .end();
                }
                self.out.end();
            }
            ControlKind::Picture => {
                self.out.empty(W, "picture");
            }
            ControlKind::Equation => {
                self.out.empty(W, "equation");
            }
            ControlKind::Group => {
                self.out.empty(W, "group");
            }
            ControlKind::Citation => {
                self.out.empty(W, "citation");
            }
            ControlKind::Bibliography => {
                self.out.empty(W, "bibliography");
            }
            ControlKind::Gallery {
                list,
                gallery,
                category,
                unique,
            } => {
                self.out
                    .start(W, if *list { "docPartList" } else { "docPartObj" });
                text(self, "docPartGallery", gallery);
                text(self, "docPartCategory", category);
                if *unique {
                    self.out.empty(W, "docPartUnique");
                }
                self.out.end();
            }
            ControlKind::RepeatingSection(Some(element)) => self.element(element),
            ControlKind::RepeatingSection(None) => {
                self.out.empty(Ns::W15, "repeatingSection");
            }
            ControlKind::RepeatingItem => {
                self.out.empty(Ns::W15, "repeatingSectionItem");
            }
        }
        self.out.end();
    }

    pub fn blocks(&mut self, blocks: &[Arc<Block>]) {
        let mut open = SmallVec::new();
        for block in blocks {
            self.wraps(&mut open, block.wrap(), |_| {});
            match &**block {
                Block::Paragraph(paragraph) => self.paragraph(paragraph),
                Block::Table(table) => self.table(table),
                Block::Other(other) => self.element(&other.element),
            }
        }
        self.wraps(&mut open, None, |_| {});
    }

    fn paragraph(&mut self, paragraph: &Paragraph) {
        self.out.start(W, "p");
        if let Some(id) = paragraph.id {
            self.out.attr_ns(Ns::W14, "paraId", &format!("{id:08X}"));
            self.out.attr_ns(Ns::W14, "textId", "77777777");
        }
        self.paragraph_props(
            &paragraph.props,
            &paragraph.mark,
            &paragraph.mark_revisions,
            paragraph.section.as_deref(),
        );
        let mut open = SmallVec::new();
        let mut points = paragraph.points.iter().peekable();
        for (start, run) in paragraph.spans() {
            let end = start + run.length as usize;
            let mut at = start;
            while at < end {
                self.wraps(&mut open, run.wrap.as_ref(), |writer| {
                    while let Some(point) = points.next_if(|point| point.offset as usize <= at) {
                        writer.point(&point.kind);
                    }
                });
                // A point inside of the run divides it, and is written inside of its elements.
                while let Some(point) = points.next_if(|point| point.offset as usize <= at) {
                    self.point(&point.kind);
                }
                let next = points
                    .peek()
                    .map_or(end, |point| (point.offset as usize).min(end));
                self.run(&paragraph.text[at..next], run);
                at = next;
            }
        }
        self.wraps(&mut open, None, |_| {});
        for point in points {
            self.point(&point.kind);
        }
        self.out.end();
    }

    fn point(&mut self, point: &PointKind) {
        let columns = |writer: &mut Self, columns: &Option<(u16, u16)>| {
            if let Some((first, last)) = columns {
                writer
                    .out
                    .attr_int(W, "colFirst", (*first).into())
                    .attr_int(W, "colLast", (*last).into());
            }
        };
        match point {
            PointKind::BookmarkStart {
                id,
                name,
                columns: range,
            } => {
                self.out
                    .start(W, "bookmarkStart")
                    .attr_int(W, "id", (*id).into());
                columns(self, range);
                self.out.attr_ns(W, "name", name).end();
            }
            PointKind::BookmarkEnd { id } => self.id_element("bookmarkEnd", *id),
            PointKind::CommentStart { id } => self.id_element("commentRangeStart", *id),
            PointKind::CommentEnd { id } => self.id_element("commentRangeEnd", *id),
            PointKind::PermissionStart {
                id,
                editor,
                group,
                columns: range,
            } => {
                self.out.start(W, "permStart").attr_ns(W, "id", id);
                if let Some(group) = group {
                    self.out.attr_ns(W, "edGrp", group);
                }
                if let Some(editor) = editor {
                    self.out.attr_ns(W, "ed", editor);
                }
                columns(self, range);
                self.out.end();
            }
            PointKind::PermissionEnd { id } => {
                self.out.start(W, "permEnd").attr_ns(W, "id", id).end();
            }
            PointKind::MoveStart {
                from,
                id,
                name,
                author,
            } => {
                let local = if *from {
                    "moveFromRangeStart"
                } else {
                    "moveToRangeStart"
                };
                self.out.start(W, local).attr_int(W, "id", (*id).into());
                self.out.attr_ns(W, "author", &author.name);
                if let Some(date) = &author.date {
                    self.out.attr_ns(W, "date", date);
                }
                self.out.attr_ns(W, "name", name).end();
            }
            PointKind::MoveEnd { from, id } => {
                self.id_element(
                    if *from {
                        "moveFromRangeEnd"
                    } else {
                        "moveToRangeEnd"
                    },
                    *id,
                );
            }
            PointKind::Other(element) => self.element(element),
        }
    }

    fn id_element(&mut self, local: &str, id: u32) {
        // Word writes the numbers as signed integers.
        self.out
            .start(W, local)
            .attr_int(W, "id", i64::from(id as i32))
            .end();
    }

    fn run(&mut self, text: &[u16], run: &Run) {
        if let Content::Object(object) = &run.content {
            match &**object {
                Object::Equation(equation) => return self.element(&equation.element),
                // Elements beside runs, as the reader found them.
                Object::Other(element) if !belongs_in_run(element) => return self.element(element),
                _ => {}
            }
        }
        self.out.start(W, "r");
        self.run_props(&run.props);
        match &run.content {
            Content::Object(object) => self.object(object),
            Content::Text | Content::Code => {
                let deleted = Wrap::revisions(run.wrap.as_ref())
                    .any(|revision| revision.kind == RevisionKind::Deleted);
                let code = matches!(run.content, Content::Code);
                let local = match (code, deleted) {
                    (false, false) => "t",
                    (false, true) => "delText",
                    (true, false) => "instrText",
                    (true, true) => "delInstrText",
                };
                self.text(text, local);
            }
        }
        self.out.end();
    }

    fn text(&mut self, text: &[u16], local: &str) {
        let mut rest = text;
        while !rest.is_empty() {
            let plain = rest
                .iter()
                .position(|unit| *unit < 0x20)
                .unwrap_or(rest.len());
            if plain > 0 {
                let part = String::from_utf16_lossy(&rest[..plain]);
                self.out.start(W, local);
                if part.starts_with(' ') || part.ends_with(' ') || part.contains('\u{A0}') {
                    self.out.attr_ns(Ns::XML, "space", "preserve");
                }
                self.out.text(&part).end();
            }
            if let Some(&unit) = rest.get(plain) {
                let (local, kind) = match unit {
                    chars::TAB => ("tab", None),
                    chars::RETURN => ("cr", None),
                    chars::PAGE_BREAK => ("br", Some("page")),
                    chars::COLUMN_BREAK => ("br", Some("column")),
                    chars::NO_BREAK_HYPHEN => ("noBreakHyphen", None),
                    chars::SOFT_HYPHEN => ("softHyphen", None),
                    _ => ("br", None),
                };
                self.out.start(W, local);
                if let Some(kind) = kind {
                    self.out.attr_ns(W, "type", kind);
                }
                self.out.end();
            }
            rest = &rest[(plain + 1).min(rest.len())..];
        }
    }

    fn object(&mut self, object: &Object) {
        let field = |writer: &mut Self, kind: &str| {
            writer
                .out
                .start(W, "fldChar")
                .attr_ns(W, "fldCharType", kind);
        };
        match object {
            Object::Drawing(drawing) => self.drawing(drawing),
            Object::Equation(equation) => self.element(&equation.element),
            Object::FieldBegin(mark) => {
                field(self, "begin");
                if mark.dirty {
                    self.out.attr_ns(W, "dirty", "1");
                }
                if mark.locked {
                    self.out.attr_ns(W, "fldLock", "1");
                }
                for element in &mark.data {
                    self.element(element);
                }
                self.out.end();
            }
            Object::FieldSeparator => {
                field(self, "separate");
                self.out.end();
            }
            Object::FieldEnd => {
                field(self, "end");
                self.out.end();
            }
            Object::Note {
                endnote,
                story,
                custom_mark,
            } => {
                let id = self.names.notes.get(story).copied().unwrap_or(0);
                self.out.start(
                    W,
                    if *endnote {
                        "endnoteReference"
                    } else {
                        "footnoteReference"
                    },
                );
                if *custom_mark {
                    self.out.attr_ns(W, "customMarkFollows", "1");
                }
                self.out.attr_int(W, "id", id.into()).end();
            }
            Object::NoteNumber { endnote } => {
                self.out.empty(
                    W,
                    if *endnote {
                        "endnoteRef"
                    } else {
                        "footnoteRef"
                    },
                );
            }
            Object::Comment { id } => self.id_element("commentReference", *id),
            Object::CommentNumber => {
                self.out.empty(W, "annotationRef");
            }
            Object::Separator => {
                self.out.empty(W, "separator");
            }
            Object::ContinuationSeparator => {
                self.out.empty(W, "continuationSeparator");
            }
            Object::Symbol { font, unit } => {
                self.out
                    .start(W, "sym")
                    .attr_ns(W, "font", font)
                    .attr_ns(W, "char", &format!("{unit:04X}"))
                    .end();
            }
            Object::Tab {
                alignment,
                base,
                leader,
            } => {
                self.out
                    .start(W, "ptab")
                    .attr_ns(W, "relativeTo", base.name())
                    .attr_ns(W, "alignment", alignment.name())
                    .attr_ns(W, "leader", leader.name())
                    .end();
            }
            Object::Break(clear) => {
                self.out
                    .start(W, "br")
                    .attr_ns(W, "type", "textWrapping")
                    .attr_ns(W, "clear", clear.name())
                    .end();
            }
            Object::Ruby(ruby) => self.element(&ruby.element),
            Object::Value(kind) => {
                self.out.empty(W, kind.name());
            }
            Object::Other(element) => self.element(element),
        }
    }

    /// Writes a drawing. Ink gets shapes beside it for the programs that do not know it.
    fn drawing(&mut self, drawing: &Drawing) {
        let has_older = drawing.element.child(Ns::MC, "Fallback").is_some();
        let is_alone = drawing.is_ink() && !has_older;
        let older = is_alone.then(|| self.document.ink_for_older(drawing));
        match older.flatten() {
            Some(older) => {
                let mut element = (*drawing.element).clone();
                element.push(Element::new(Ns::MC, "Fallback").with_child(older));
                self.element(&element);
            }
            None => self.element(&drawing.element),
        }
    }

    fn table(&mut self, table: &Table) {
        self.out.start(W, "tbl");
        self.table_props(&table.props);
        self.out.start(W, "tblGrid");
        for width in &table.grid {
            self.out
                .start(W, "gridCol")
                .attr_int(W, "w", (*width).into())
                .end();
        }
        self.out.end();
        let mut open = SmallVec::new();
        for row in &table.rows {
            self.wraps(&mut open, row.wrap.as_ref(), |_| {});
            self.row(row);
        }
        self.wraps(&mut open, None, |_| {});
        self.out.end();
    }

    fn row(&mut self, row: &Row) {
        self.out.start(W, "tr");
        if let Some(id) = row.id {
            self.out.attr_ns(Ns::W14, "paraId", &format!("{id:08X}"));
            self.out.attr_ns(Ns::W14, "textId", "77777777");
        }
        self.row_props(&row.props);
        let mut open = SmallVec::new();
        for cell in &row.cells {
            self.wraps(&mut open, cell.wrap.as_ref(), |_| {});
            self.out.start(W, "tc");
            self.cell_props(&cell.props);
            self.blocks(&cell.blocks);
            self.out.end();
        }
        self.wraps(&mut open, None, |_| {});
        self.out.end();
    }
}

/// Whether an element the model does not know was inside of a run.
fn belongs_in_run(element: &Element) -> bool {
    !matches!(
        &*element.local,
        "subDoc" | "contentPart" | "sdt" | "hyperlink" | "oMath" | "oMathPara"
    )
}
