//! What the parts of a PDF document are, in the order in which they are read (tagged PDF, ISO 32000-1 sections 14.7 and
//! 14.8). Programs that read a document aloud, take its text or show it on a small screen follow this structure.
//!
//! A part says where its content is on the pages. What a page draws there becomes the content of the part, and
//! everything else is decoration, which such programs leave out.

use super::navigation::Page;
use super::{num, text_string, Objects, POINTS_PER_DIP};
use crate::page_recording::{PageCommand, PageGlyph, PageGlyphRun};
use ferroui_base::media::{GeometryPath, GeometryPathSegment};
use ferroui_base::{Matrix, Point, Rect};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// What a part of a PDF document is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfRole {
    /// Parts that belong together, such as the text of a box.
    Section,
    /// A heading. 1 is the highest level, and 6 the lowest one that PDF has.
    Heading(u8),
    Paragraph,
    /// Some text of a paragraph, for a language of its own.
    Span,
    /// Text that leads to another place, with the links of it.
    Link,
    /// A list of [`PdfRole::ListItem`] parts, with numbers or with signs.
    List { is_numbered: bool },
    ListItem,
    /// The number or the sign of an item.
    Label,
    /// What an item has beside its label, such as a list below it.
    ListBody,
    /// A table of contents.
    Contents,
    /// A line of a table of contents.
    ContentsItem,
    /// A table of [`PdfRole::TableRow`] parts.
    Table,
    TableRow,
    /// A cell that says what is in the column below it.
    TableHeader { columns: u32, rows: u32 },
    /// A cell that is as wide as `columns` columns and as high as `rows` rows.
    TableCell { columns: u32, rows: u32 },
    /// A picture, a chart or a drawing. Everything that is drawn in its area belongs to it.
    Figure,
    /// An equation. Everything that is drawn in its area belongs to it.
    Formula,
    /// A footnote or an endnote.
    Note,
}

impl PdfRole {
    fn name(self) -> &'static str {
        match self {
            Self::Section => "Sect",
            Self::Heading(level) => ["H1", "H2", "H3", "H4", "H5", "H6"][usize::from(level.clamp(1, 6)) - 1],
            Self::Paragraph => "P",
            Self::Span => "Span",
            Self::Link => "Link",
            Self::List { .. } => "L",
            Self::ListItem => "LI",
            Self::Label => "Lbl",
            Self::ListBody => "LBody",
            Self::Contents => "TOC",
            Self::ContentsItem => "TOCI",
            Self::Table => "Table",
            Self::TableRow => "TR",
            Self::TableHeader { .. } => "TH",
            Self::TableCell { .. } => "TD",
            Self::Figure => "Figure",
            Self::Formula => "Formula",
            Self::Note => "Note",
        }
    }

    /// The part has all drawings of its area, and not only the text.
    fn has_drawings(self) -> bool {
        matches!(self, Self::Figure | Self::Formula)
    }

    fn attributes(self) -> String {
        let (Self::TableHeader { columns, rows } | Self::TableCell { columns, rows }) = self else {
            return match self {
                Self::List { is_numbered: true } => "/O /List /ListNumbering /Decimal".to_owned(),
                Self::List { is_numbered: false } => "/O /List /ListNumbering /Disc".to_owned(),
                _ => String::new(),
            };
        };
        let mut out = String::new();
        if matches!(self, Self::TableHeader { .. }) {
            out.push_str(" /Scope /Column");
        }
        for (name, count) in [("ColSpan", columns), ("RowSpan", rows)] {
            if count > 1 {
                let _ = write!(out, " /{name} {count}");
            }
        }
        match out.is_empty() {
            true => out,
            false => format!("/O /Table{out}"),
        }
    }
}

/// An area of a page with content of a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfArea {
    /// The index of the page among those that were written.
    pub page: usize,
    /// The area in device-independent pixels from the top left corner of the page.
    pub area: Rect,
}

/// A part of a PDF document.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfElement {
    pub role: PdfRole,
    /// What is read instead of the content, for a picture or an equation.
    pub description: Option<String>,
    /// The language of the text, as in `en-US`, when it is another one than that of the part around it.
    pub language: Option<String>,
    /// The links that belong to the part: their indices in [`PdfNavigation::links`](super::navigation::PdfNavigation).
    pub links: Vec<usize>,
    pub children: Vec<PdfNode>,
}

impl PdfElement {
    /// A part with nothing in it yet.
    pub fn new(role: PdfRole) -> Self {
        Self { role, description: None, language: None, links: Vec::new(), children: Vec::new() }
    }
}

/// Something in a part of a PDF document.
#[derive(Clone, Debug, PartialEq)]
pub enum PdfNode {
    Element(PdfElement),
    /// What is drawn in the areas.
    Content(Vec<PdfArea>),
}

/// The parts of a PDF document in the order in which they are read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdfStructure {
    pub parts: Vec<PdfElement>,
    /// The areas of headers, footers and the numbers of pages, which are not read with the text.
    pub edges: Vec<PdfArea>,
}

/// How far text may be from the areas of the parts and still belong to the nearest one. A hyphen at the end of a line
/// and letters that hang over the margin are beside the area of their line.
const REACH: f64 = 12.0;

/// What something that is drawn belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    /// The content with this index.
    Content(usize),
    /// A header or a footer.
    Edge,
    Decoration,
}

/// An area of a page with what it belongs to.
struct Target {
    area: Rect,
    owner: Owner,
    has_drawings: bool,
}

enum Kid {
    Element(usize),
    Content(usize),
}

/// A part that is written at the end, when its content is known.
struct Part {
    id: u32,
    above: Option<usize>,
    name: &'static str,
    attributes: String,
    description: Option<String>,
    language: Option<String>,
    links: Vec<usize>,
    kids: Vec<Kid>,
    /// Where a drawing is.
    bounds: Option<PdfArea>,
}

/// Some content of a part: the marks that it got, as the index of the page and the number there.
struct Marked {
    part: usize,
    marks: Vec<(usize, usize)>,
}

/// The parts while the pages are written. The first one is the whole document, and each one comes before those in it.
pub(super) struct Structure {
    parts: Vec<Part>,
    contents: Vec<Marked>,
    targets: Vec<Vec<Target>>,
    /// The part of each link that belongs to one.
    links: BTreeMap<usize, usize>,
    /// The part of each mark of each page.
    marks: Vec<Vec<usize>>,
}

impl Structure {
    pub fn new(structure: PdfStructure, objects: &mut Objects) -> Self {
        let mut this = Self {
            parts: Vec::new(),
            contents: Vec::new(),
            targets: Vec::new(),
            links: BTreeMap::new(),
            marks: Vec::new(),
        };
        for edge in structure.edges {
            this.add_target(edge, Owner::Edge, false);
        }
        this.parts.push(Part {
            id: objects.reserve(),
            above: None,
            name: "Document",
            attributes: String::new(),
            description: None,
            language: None,
            links: Vec::new(),
            kids: Vec::new(),
            bounds: None,
        });
        for part in structure.parts {
            this.add_part(part, 0, objects);
        }
        this
    }

    fn add_target(&mut self, place: PdfArea, owner: Owner, has_drawings: bool) {
        if self.targets.len() <= place.page {
            self.targets.resize_with(place.page + 1, Vec::new);
        }
        self.targets[place.page].push(Target { area: place.area, owner, has_drawings });
    }

    fn add_part(&mut self, element: PdfElement, above: usize, objects: &mut Objects) {
        let index = self.parts.len();
        let has_drawings = element.role.has_drawings();
        self.parts[above].kids.push(Kid::Element(index));
        self.links.extend(element.links.iter().map(|link| (*link, index)));
        self.parts.push(Part {
            id: objects.reserve(),
            above: Some(above),
            name: element.role.name(),
            attributes: element.role.attributes(),
            description: element.description,
            language: element.language,
            links: element.links,
            kids: Vec::new(),
            bounds: None,
        });
        for child in element.children {
            match child {
                PdfNode::Element(child) => self.add_part(child, index, objects),
                PdfNode::Content(areas) => {
                    let content = self.contents.len();
                    self.contents.push(Marked { part: index, marks: Vec::new() });
                    self.parts[index].kids.push(Kid::Content(content));
                    for area in areas {
                        if has_drawings {
                            let bounds = self.parts[index].bounds.get_or_insert(area);
                            if bounds.page == area.page {
                                bounds.area = bounds.area.union(area.area);
                            }
                        }
                        self.add_target(area, Owner::Content(content), has_drawings);
                    }
                }
            }
        }
    }

    /// What is needed to mark the content of a page.
    pub fn marking(&self, page: usize) -> Marking<'_> {
        Marking {
            structure: self,
            targets: self.targets.get(page).map_or(&[], Vec::as_slice),
            matrix: Matrix::IDENTITY,
            open: None,
            marks: Vec::new(),
        }
    }

    /// Takes over the contents that were marked on a page.
    pub fn add_marks(&mut self, page: usize, contents: Vec<usize>) {
        for (number, content) in contents.iter().enumerate() {
            self.contents[*content].marks.push((page, number));
        }
        if self.marks.len() <= page {
            self.marks.resize_with(page + 1, Vec::new);
        }
        self.marks[page] = contents.iter().map(|content| self.contents[*content].part).collect();
    }

    /// Whether a link belongs to a part.
    pub fn has_link(&self, link: usize) -> bool {
        self.links.contains_key(&link)
    }

    /// Writes the parts and returns the entries of the catalog for them. `links` has the object and the page of each
    /// link that was written.
    pub fn write(&self, objects: &mut Objects, pages: &[Page], links: &[Option<(u32, usize)>]) -> String {
        let root = objects.reserve();
        let is_cell = |part: &Part| matches!(part.name, "TH" | "TD");
        let mut is_used: Vec<bool> = self
            .parts
            .iter()
            .map(|part| {
                let has_links = part.links.iter().any(|link| links.get(*link).is_some_and(Option::is_some));
                has_links
                    || part.kids.iter().any(|kid| match kid {
                        Kid::Content(content) => !self.contents[*content].marks.is_empty(),
                        Kid::Element(_) => false,
                    })
            })
            .collect();
        is_used[0] = true;
        for index in (1..self.parts.len()).rev() {
            if let (true, Some(above)) = (is_used[index], self.parts[index].above) {
                is_used[above] = true;
            }
        }
        // A row has all its cells, also the empty ones.
        for index in 1..self.parts.len() {
            if is_cell(&self.parts[index]) {
                is_used[index] = self.parts[index].above.is_some_and(|above| is_used[above]);
            }
        }
        for (part, _) in self.parts.iter().zip(&is_used).filter(|(_, is_used)| **is_used) {
            let above = part.above.map_or(root, |above| self.parts[above].id);
            let mut first_page = None;
            let mut kids = String::new();
            for kid in &part.kids {
                match kid {
                    Kid::Element(child) if is_used[*child] => {
                        let _ = write!(kids, " {} 0 R", self.parts[*child].id);
                    }
                    Kid::Element(_) => {}
                    Kid::Content(content) => {
                        for (page, number) in &self.contents[*content].marks {
                            if *first_page.get_or_insert(*page) == *page {
                                let _ = write!(kids, " {number}");
                            } else {
                                let page = pages[*page].id;
                                let _ = write!(kids, " << /Type /MCR /Pg {page} 0 R /MCID {number} >>");
                            }
                        }
                    }
                }
            }
            for (annotation, page) in part.links.iter().filter_map(|link| *links.get(*link)?) {
                let page = pages[page].id;
                let _ = write!(kids, " << /Type /OBJR /Pg {page} 0 R /Obj {annotation} 0 R >>");
            }
            let mut entry = format!("<< /Type /StructElem /S /{} /P {above} 0 R /K [{}]", part.name, kids.trim_start());
            if let Some(page) = first_page {
                let _ = write!(entry, " /Pg {} 0 R", pages[page].id);
            }
            if let Some(description) = &part.description {
                let _ = write!(entry, " /Alt {}", text_string(description));
            }
            if let Some(language) = &part.language {
                let _ = write!(entry, " /Lang {}", text_string(language));
            }
            if part.name == "Note" {
                let _ = write!(entry, " /ID (note{})", part.id);
            }
            if let Some(bounds) = part.bounds.filter(|bounds| Some(bounds.page) == first_page) {
                let height = pages[bounds.page].height;
                let _ = write!(
                    entry,
                    " /A << /O /Layout /BBox [{} {} {} {}] >>",
                    num(bounds.area.x * POINTS_PER_DIP),
                    num(height - bounds.area.bottom() * POINTS_PER_DIP),
                    num(bounds.area.right() * POINTS_PER_DIP),
                    num(height - bounds.area.y * POINTS_PER_DIP),
                );
            } else if !part.attributes.is_empty() {
                let _ = write!(entry, " /A << {} >>", part.attributes);
            }
            entry.push_str(" >>");
            objects.write(part.id, &entry);
        }

        // From the marks of the pages, and from the links, back to their parts.
        let mut numbers = String::new();
        for (page, marks) in self.marks.iter().enumerate() {
            let parts: Vec<String> = marks.iter().map(|part| format!("{} 0 R", self.parts[*part].id)).collect();
            let _ = write!(numbers, " {page} [{}]", parts.join(" "));
        }
        for (link, part) in &self.links {
            if links.get(*link).is_some_and(Option::is_some) {
                let _ = write!(numbers, " {} {} 0 R", pages.len() + link, self.parts[*part].id);
            }
        }
        let tree = objects.reserve();
        objects.write(tree, &format!("<< /Nums [{}] >>", numbers.trim_start()));
        objects.write(
            root,
            &format!(
                "<< /Type /StructTreeRoot /K {} 0 R /ParentTree {tree} 0 R /ParentTreeNextKey {} >>",
                self.parts[0].id,
                pages.len() + links.len()
            ),
        );
        format!(" /MarkInfo << /Marked true >> /StructTreeRoot {root} 0 R")
    }
}

/// What the parts of a command belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Owned {
    /// The command draws nothing.
    Nothing,
    One(Mark),
    Several,
}

/// What a sequence of a page is marked with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Mark(Owner);

impl Owned {
    fn with(self, other: Self) -> Self {
        match (self, other) {
            (Self::Nothing, one) | (one, Self::Nothing) => one,
            (one, other) if one == other => one,
            _ => Self::Several,
        }
    }
}

/// Marks what is drawn on a page with the part it belongs to.
pub(super) struct Marking<'a> {
    structure: &'a Structure,
    targets: &'a [Target],
    /// From the coordinates of the commands to those of the page.
    pub matrix: Matrix,
    open: Option<Mark>,
    /// The content of each mark.
    marks: Vec<usize>,
}

/// How far a point is from an area, 0 inside of it.
fn distance(area: Rect, point: Point) -> f64 {
    let x = (area.x - point.x).max(point.x - area.right()).max(0.0);
    let y = (area.y - point.y).max(point.y - area.bottom()).max(0.0);
    x.hypot(y)
}

impl Marking<'_> {
    /// The index of the nearest target. Of several around the point it is the smallest.
    fn nearest(&self, point: Point, has_drawings: bool, reach: f64) -> Option<(usize, f64)> {
        let mut best: Option<(usize, f64, f64)> = None;
        for (index, target) in self.targets.iter().enumerate() {
            if target.has_drawings != has_drawings {
                continue;
            }
            let away = distance(target.area, point);
            let size = target.area.width * target.area.height;
            if away <= reach && best.is_none_or(|(_, known, known_size)| (away, size) < (known, known_size)) {
                best = Some((index, away, size));
            }
        }
        best.map(|(index, away, _)| (index, away))
    }

    fn target_of_glyph(&self, run: &PageGlyphRun, glyph: &PageGlyph) -> Option<usize> {
        // A point in the letter and not on the edge between two of them.
        let at = Point::new(run.origin.x + glyph.offset.x + 0.5, run.origin.y + glyph.offset.y - 1.0);
        let point = self.matrix.transform(at);
        let text = self.nearest(point, false, REACH);
        match text {
            Some((index, 0.0)) => Some(index),
            _ => {
                let inside = || self.nearest(point, true, 0.0);
                // The words of a chart can reach over its area too.
                let beside = || self.nearest(point, true, 2.0 * REACH);
                inside().or(text).or_else(beside).map(|(index, _)| index)
            }
        }
    }

    fn mark_of(&self, target: Option<usize>) -> Mark {
        Mark(target.map_or(Owner::Decoration, |index| self.targets[index].owner))
    }

    /// What a glyph of a run belongs to.
    pub fn glyph(&self, run: &PageGlyphRun, glyph: &PageGlyph) -> Mark {
        self.mark_of(self.target_of_glyph(run, glyph))
    }

    /// What a drawing belongs to. A background is not a part of the picture in front of it.
    fn drawing(&self, bounds: Rect, is_image: bool) -> Owned {
        let bounds = bounds.transform_to_aabb(self.matrix);
        let found = self.nearest(bounds.center(), true, 1.0).map(|(index, _)| index).filter(|index| {
            let area = self.targets[*index].area;
            is_image || (bounds.width <= area.width * 1.5 + 16.0 && bounds.height <= area.height * 1.5 + 16.0)
        });
        Owned::One(self.mark_of(found))
    }

    /// What everything in a command belongs to.
    pub fn owned(&mut self, command: &PageCommand) -> Owned {
        match command {
            PageCommand::Group(group) => {
                let around = self.matrix;
                self.matrix = group.transform * around;
                let mut owned = Owned::Nothing;
                let is_layer = group.opacity < 1.0 || group.opacity_mask.is_some();
                let mut first = None;
                for child in &group.children {
                    let child = self.owned(child);
                    if let Owned::One(mark @ Mark(Owner::Content(_))) = child {
                        first = first.or(Some(mark));
                    }
                    owned = owned.with(child);
                    if owned == Owned::Several && (!is_layer || first.is_some()) {
                        break;
                    }
                }
                self.matrix = around;
                match owned {
                    // What is drawn as one layer can have one mark only.
                    Owned::Several if is_layer => Owned::One(first.unwrap_or(Mark(Owner::Decoration))),
                    _ => owned,
                }
            }
            PageCommand::Glyphs(run) => {
                let (Some(first), Some(last)) = (run.glyphs.first(), run.glyphs.last()) else {
                    return Owned::Nothing;
                };
                let target = self.target_of_glyph(run, first);
                // The parts of a line are beside each other, so one with both ends has all between them.
                if target.is_some() && self.target_of_glyph(run, last) == target {
                    return Owned::One(self.mark_of(target));
                }
                let all = run.glyphs.iter().map(|glyph| Owned::One(self.glyph(run, glyph)));
                all.fold(Owned::Nothing, Owned::with)
            }
            PageCommand::Fill { path, .. } | PageCommand::Stroke { path, .. } => {
                path_bounds(path).map_or(Owned::Nothing, |bounds| self.drawing(bounds, false))
            }
            PageCommand::Image { dest_rect, .. } => self.drawing(*dest_rect, true),
        }
    }

    /// Begins the content that has a mark, unless it goes on.
    pub fn begin(&mut self, out: &mut String, mark: Mark) {
        if self.open == Some(mark) {
            return;
        }
        self.end(out);
        self.open = Some(mark);
        match mark.0 {
            Owner::Content(content) => {
                let name = self.structure.parts[self.structure.contents[content].part].name;
                let _ = writeln!(out, "/{name} << /MCID {} >> BDC", self.marks.len());
                self.marks.push(content);
            }
            Owner::Edge => out.push_str("/Artifact << /Type /Pagination >> BDC\n"),
            Owner::Decoration => out.push_str("/Artifact BMC\n"),
        }
    }

    pub fn end(&mut self, out: &mut String) {
        if self.open.take().is_some() {
            out.push_str("EMC\n");
        }
    }

    /// The content of each mark of the page.
    pub fn into_marks(self) -> Vec<usize> {
        self.marks
    }
}

/// The rectangle around the points of a path, `None` without any.
fn path_bounds(path: &GeometryPath) -> Option<Rect> {
    let mut bounds: Option<(Point, Point)> = None;
    let mut add = |point: Point| {
        let (low, high) = bounds.unwrap_or((point, point));
        bounds = Some((
            Point::new(low.x.min(point.x), low.y.min(point.y)),
            Point::new(high.x.max(point.x), high.y.max(point.y)),
        ));
    };
    for segment in &path.segments {
        match *segment {
            GeometryPathSegment::MoveTo(point) | GeometryPathSegment::LineTo(point) => add(point),
            GeometryPathSegment::QuadraticTo { control, point } => [control, point].into_iter().for_each(&mut add),
            GeometryPathSegment::CubicTo { control1, control2, point } => {
                [control1, control2, point].into_iter().for_each(&mut add);
            }
            GeometryPathSegment::Close => {}
        }
    }
    bounds.map(|(low, high)| Rect::new(low.x, low.y, high.x - low.x, high.y - low.y))
}
