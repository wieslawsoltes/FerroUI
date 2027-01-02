//! The drawing part of a worksheet: pictures, charts and shapes, and where they are.

use crate::controls::WrittenControl;
use crate::embedded::EmbeddedObject;
use crate::names::Named;
use crate::text::{encode_text, Attributes, Build};
use ferroui_openxml::compatibility::{alternate, select};
use ferroui_openxml::xml::Node;
use ferroui_openxml::{ct, rel, Element, Ns, Package, Relationship, SmallStr};
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior, Drawing, DrawingContent, DrawingPayload, Marker, Picture};
use ferroui_spreadsheet_core::formula::{parse_formula, SheetPrefix};
use ferroui_spreadsheet_core::{CellRef, Expression, StructureChange, MAX_COLUMNS, MAX_ROWS};
use rustc_hash::FxHashMap;
use std::any::Any;
use std::sync::Arc;

/// Parts that belong to each other deeper than this are not followed: a chart has a drawing, which
/// has a picture.
const MAX_DEPTH: usize = 8;

/// What a relationship of a drawing leads to.
#[derive(Clone, Debug)]
pub enum RelatedTarget {
    /// An address outside of the file.
    External(Arc<str>),
    Part(Arc<EmbeddedPart>),
}

/// A relationship of a drawing, or of a part that belongs to one.
#[derive(Clone, Debug)]
pub struct RelatedPart {
    pub id: SmallStr,
    pub rel_type: SmallStr,
    pub target: RelatedTarget,
}

impl RelatedPart {
    /// An image.
    pub fn image(id: SmallStr, data: &Arc<[u8]>, content_type: &str) -> Self {
        let part = EmbeddedPart {
            uri: format!("/xl/media/image1.{}", extension_of(content_type)).into(),
            content_type: content_type.into(),
            content: PartContent::Data(data.clone()),
            related: Vec::new(),
        };
        Self { id, rel_type: rel::IMAGE.into(), target: RelatedTarget::Part(Arc::new(part)) }
    }
}

/// The content of a part: markup that is looked into, or data.
#[derive(Clone, Debug)]
pub enum PartContent {
    Data(Arc<[u8]>),
    Markup(Arc<Element>),
}

/// A part that belongs to a drawing: a chart, a picture, the workbook in a chart.
#[derive(Clone, Debug)]
pub struct EmbeddedPart {
    /// The name it had in the file; it gets another one where that is taken.
    pub uri: Arc<str>,
    pub content_type: Arc<str>,
    pub content: PartContent,
    pub related: Vec<RelatedPart>,
}

impl EmbeddedPart {
    pub fn markup(&self) -> Option<&Arc<Element>> {
        match &self.content {
            PartContent::Markup(element) => Some(element),
            PartContent::Data(_) => None,
        }
    }

    fn to_bytes(&self) -> Arc<[u8]> {
        match &self.content {
            PartContent::Data(data) => data.clone(),
            PartContent::Markup(element) => element.to_part().into(),
        }
    }
}

/// A drawing as its markup: a shape, a connector, a group, a chart or a picture with effects. It is
/// the payload of a [`Drawing`] of the model.
#[derive(Clone, Debug)]
pub struct DrawingObject {
    /// `xdr:sp`, `xdr:cxnSp`, `xdr:grpSp`, `xdr:graphicFrame`, `xdr:pic` or an
    /// `mc:AlternateContent` of them.
    pub element: Arc<Element>,
    /// The parts that the markup refers to.
    pub related: Arc<Vec<RelatedPart>>,
    /// An `mc:AlternateContent` that was around the whole anchor: the namespace its choice
    /// requires, and its fallback.
    pub alternate: Option<(Ns, Option<Arc<Element>>)>,
    /// The object of another program that it is the picture of.
    pub embedded: Option<Arc<EmbeddedObject>>,
}

impl DrawingObject {
    pub fn new(element: Element, related: Vec<RelatedPart>) -> Self {
        Self { element: Arc::new(element), related: Arc::new(related), alternate: None, embedded: None }
    }

    /// The markup itself, or what an `mc:AlternateContent` has for newer versions.
    pub fn content(&self) -> &Element {
        if self.element.is(Ns::MC, "AlternateContent") {
            select(&self.element, |_| true).and_then(|choice| choice.elements().next()).unwrap_or(&self.element)
        } else {
            &self.element
        }
    }

    /// The macro that a click runs. In a group it is the first one that a member has.
    pub fn macro_name(&self) -> Option<&str> {
        fn find(element: &Element) -> Option<&str> {
            let own = element.attr("macro").filter(|name| !name.is_empty());
            own.or_else(|| element.elements().filter(|own| element.local == "grpSp" && own.ns == element.ns).find_map(find))
        }
        find(self.content())
    }

    /// The same drawing with another macro, or with none for an empty name.
    #[must_use]
    pub fn with_macro(&self, name: &str) -> Self {
        self.with_changes(|element| {
            if element.local == "grpSp" {
                element.elements_mut().filter(|own| own.attr("macro").is_some()).for_each(|own| {
                    own.set_attr(Ns::NONE, "macro", name);
                });
            } else {
                element.set_attr(Ns::NONE, "macro", name);
            }
        })
    }

    pub fn part(&self, id: &str) -> Option<&Arc<EmbeddedPart>> {
        self.related.iter().find(|related| related.id == id).and_then(|related| match &related.target {
            RelatedTarget::Part(part) => Some(part),
            RelatedTarget::External(_) => None,
        })
    }

    /// The part of the chart that the drawing shows.
    pub fn chart(&self) -> Option<&Arc<EmbeddedPart>> {
        self.related.iter().filter(|related| is_chart(&related.rel_type)).find_map(|related| match &related.target {
            RelatedTarget::Part(part) => Some(part),
            RelatedTarget::External(_) => None,
        })
    }

    /// The same drawing with every formula in it changed for which `map` has another.
    fn map_formulas(&self, map: &dyn Fn(&Expression) -> Option<Expression>) -> Option<Arc<dyn DrawingPayload>> {
        let element = map_element(&self.element, map);
        let related = map_related(&self.related, map);
        (element.is_some() || related.is_some()).then(|| {
            Arc::new(Self {
                element: element.map_or_else(|| self.element.clone(), Arc::new),
                related: related.map_or_else(|| self.related.clone(), Arc::new),
                alternate: self.alternate.clone(),
                embedded: self.embedded.clone(),
            }) as Arc<dyn DrawingPayload>
        })
    }
}

/// The text of a formula after `map`, where that changes it. Several ranges are in parentheses.
fn map_text(text: &str, map: &dyn Fn(&Expression) -> Option<Expression>) -> Option<String> {
    let expression = parse_formula(text.trim().strip_prefix('=').unwrap_or(text.trim())).ok()?;
    map(&expression).map(|changed| changed.to_file_text())
}

fn map_element(element: &Element, map: &dyn Fn(&Expression) -> Option<Expression>) -> Option<Element> {
    let mut changed: Option<Element> = None;
    if element.local == "f" && matches!(element.ns, Ns::C | Ns::CX | Ns::C15) {
        let text = map_text(&element.text(), map)?;
        let mut element = element.clone();
        element.children = vec![Node::Text(encode_text(&text).into())];
        return Some(element);
    }
    if let Some(text) = element.attr_ns(Ns::NONE, "textlink").filter(|text| !text.is_empty()).and_then(|text| map_text(text, map))
    {
        changed.get_or_insert_with(|| element.clone()).set("textlink", text);
    }
    for (index, child) in element.children.iter().enumerate() {
        if let Node::Element(child) = child {
            if let Some(child) = map_element(child, map) {
                changed.get_or_insert_with(|| element.clone()).children[index] = Node::Element(child);
            }
        }
    }
    changed
}

fn map_related(related: &[RelatedPart], map: &dyn Fn(&Expression) -> Option<Expression>) -> Option<Vec<RelatedPart>> {
    let mut changed: Option<Vec<RelatedPart>> = None;
    for (index, item) in related.iter().enumerate() {
        let RelatedTarget::Part(part) = &item.target else { continue };
        let Some(element) = part.markup().and_then(|element| map_element(element, map)) else { continue };
        let part = EmbeddedPart { content: PartContent::Markup(Arc::new(element)), ..EmbeddedPart::clone(part) };
        changed.get_or_insert_with(|| related.to_vec())[index].target = RelatedTarget::Part(Arc::new(part));
    }
    changed
}

fn is_named(sheet: &SheetPrefix, name: &str) -> bool {
    sheet.workbook.is_none() && sheet.first.to_lowercase() == name.to_lowercase()
}

impl DrawingPayload for DrawingObject {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn after_change(&self, sheet: &str, change: StructureChange) -> Option<Arc<dyn DrawingPayload>> {
        self.map_formulas(&|expression| {
            let changed = expression
                .after_change(change, |reference| reference.sheet.as_ref().is_some_and(|prefix| is_named(prefix, sheet)));
            (changed != *expression).then_some(changed)
        })
    }

    fn after_rename(&self, old: &str, new: &str) -> Option<Arc<dyn DrawingPayload>> {
        self.map_formulas(&|expression| {
            let changed = expression.map_sheets(&mut |sheet| {
                Some(if is_named(sheet, old) { SheetPrefix { first: new.into(), ..sheet.clone() } } else { sheet.clone() })
            });
            (changed != *expression).then_some(changed)
        })
    }
}

pub(crate) fn is_chart(rel_type: &str) -> bool {
    matches!(rel_type, rel::CHART | rel::EXTENDED_CHART)
}

/// The parts that `uri` refers to, with those that they refer to. Only the relationships in `used`
/// count, where it is given.
fn read_related(package: &Package, uri: &str, used: Option<&[SmallStr]>, depth: usize) -> Vec<RelatedPart> {
    let relationships = package.rels(uri).iter().filter(|item| used.is_none_or(|used| used.contains(&item.id)));
    relationships
        .filter_map(|item| {
            let target = if item.external {
                RelatedTarget::External((&*item.target).into())
            } else {
                let uri = package.resolve(uri, &item.id)?;
                let part = package.part(&uri)?;
                let data = part.data().ok()?;
                let markup = is_chart(&item.rel_type).then(|| Element::parse_bytes(&data).ok()).flatten();
                RelatedTarget::Part(Arc::new(EmbeddedPart {
                    content_type: part.content_type().into(),
                    content: markup.map_or(PartContent::Data(data), |element| PartContent::Markup(Arc::new(element))),
                    related: if depth < MAX_DEPTH { read_related(package, &uri, None, depth + 1) } else { Vec::new() },
                    uri: uri.into(),
                }))
            };
            Some(RelatedPart { id: item.id.clone(), rel_type: item.rel_type.clone(), target })
        })
        .collect()
}

pub(crate) fn read_marker(element: &Element) -> Marker {
    let number = |local: &str| element.child_local(local).and_then(|child| child.text().trim().parse::<i64>().ok()).unwrap_or(0);
    let index = |local: &str, limit: u32| number(local).clamp(0, i64::from(limit) - 1) as u32;
    Marker {
        cell: CellRef::new(index("row", MAX_ROWS), index("col", MAX_COLUMNS)),
        column_offset: number("colOff"),
        row_offset: number("rowOff"),
    }
}

fn read_anchor(element: &Element) -> Option<Anchor> {
    let marker = |local: &str| element.child_local(local).map(read_marker);
    let extent = || {
        let extent = element.child_local("ext")?;
        Some((extent.parsed("cx")?, extent.parsed("cy")?))
    };
    Some(match &*element.local {
        "twoCellAnchor" => Anchor::TwoCells {
            from: marker("from")?,
            to: marker("to")?,
            behavior: element.attr("editAs").and_then(AnchorBehavior::from_name).unwrap_or_default(),
        },
        "oneCellAnchor" => {
            let (width, height) = extent()?;
            Anchor::OneCell { from: marker("from")?, width, height }
        }
        "absoluteAnchor" => {
            let (width, height) = extent()?;
            let position = element.child_local("pos")?;
            Anchor::Absolute { x: position.parsed("x")?, y: position.parsed("y")?, width, height }
        }
        _ => return None,
    })
}

/// The identifiers of all relationships that markup uses.
pub(crate) fn used_relationships(element: &Element) -> Vec<SmallStr> {
    let mut used = Vec::new();
    element.visit(&mut |element| {
        used.extend(element.attributes.iter().filter(|attribute| attribute.ns == Ns::R).map(|attribute| attribute.value.clone()));
    });
    used
}

/// The data parts of diagrams among `used` name another relationship of the drawing part: that of
/// the shapes they were drawn with.
fn add_diagram_drawings(package: &Package, uri: &str, used: &mut Vec<SmallStr>) {
    let relationships = package.rels(uri);
    let data = used.iter().filter_map(|id| relationships.get(id)).filter(|item| item.rel_type == rel::DIAGRAM_DATA);
    let parts = data.filter_map(|item| package.part(&package.resolve(uri, &item.id)?)?.element().ok());
    let drawings: Vec<SmallStr> = parts.filter_map(|element| diagram_drawing(&element).map(Into::into)).collect();
    used.extend(drawings);
}

fn diagram_drawing(element: &Element) -> Option<&str> {
    find_local(element, "dataModelExt").and_then(|extension| extension.attr("relId"))
}

/// Reads the anchors of a drawing part.
pub(crate) fn read_drawings(package: &Package, uri: &str, root: &Element) -> Vec<Drawing> {
    let mut drawings = Vec::new();
    for child in root.elements() {
        let (anchor, alternate) = if child.is(Ns::MC, "AlternateContent") {
            let Some(choice) = child.child(Ns::MC, "Choice") else { continue };
            let requires = choice.attr("Requires").and_then(|prefix| {
                let declared = choice.declarations.iter().chain(&child.declarations).chain(&root.declarations);
                declared.into_iter().find(|(known, _)| known == prefix).map(|(_, ns)| *ns)
            });
            let fallback = child.child(Ns::MC, "Fallback").filter(|fallback| !fallback.children.is_empty());
            let Some(anchor) = choice.elements().next() else { continue };
            (anchor, requires.map(|requires| (requires, fallback.cloned().map(Arc::new))))
        } else {
            (child, None)
        };
        let (Some(place), Some(content)) = (read_anchor(anchor), content_of(anchor)) else { continue };
        drawings.push(read_drawing(package, uri, anchor, place, content, alternate));
    }
    // Numbers that were given twice would name two drawings.
    let mut next = drawings.iter().map(|drawing| drawing.id).max().unwrap_or(0) + 1;
    let mut known = rustc_hash::FxHashSet::default();
    for drawing in &mut drawings {
        if !known.insert(drawing.id) {
            drawing.id = next;
            known.insert(next);
            next += 1;
        }
    }
    drawings
}

/// What an anchor places.
fn content_of(anchor: &Element) -> Option<&Element> {
    anchor.elements().find(|child| !matches!(&*child.local, "from" | "to" | "ext" | "pos" | "clientData"))
}

fn read_drawing(
    package: &Package,
    uri: &str,
    element: &Element,
    anchor: Anchor,
    content: &Element,
    alternate: Option<(Ns, Option<Arc<Element>>)>,
) -> Drawing {
    let shown = if content.is(Ns::MC, "AlternateContent") {
        select(content, |_| true).and_then(|choice| choice.elements().next()).unwrap_or(content)
    } else {
        content
    };
    let properties = find_local(shown, "cNvPr");
    let text = |name: &str| properties.and_then(|properties| properties.shared(name)).unwrap_or_else(|| "".into());
    let transform = transform_of(shown);
    let client = element.child_local("clientData");
    let mut used = used_relationships(content);
    add_diagram_drawings(package, uri, &mut used);
    let related = read_related(package, uri, Some(&used), 0);
    let picture = alternate.is_none().then(|| read_picture(content, &related)).flatten();
    Drawing {
        id: properties.and_then(|properties| properties.parsed("id")).unwrap_or(0),
        name: text("name"),
        description: text("descr"),
        anchor,
        rotation: transform.and_then(|transform| transform.parsed("rot")).unwrap_or(0),
        flip_horizontal: transform.is_some_and(|transform| transform.flag("flipH", false)),
        flip_vertical: transform.is_some_and(|transform| transform.flag("flipV", false)),
        is_hidden: properties.is_some_and(|properties| properties.flag("hidden", false)),
        is_locked: client.is_none_or(|client| client.flag("fLocksWithSheet", true)),
        is_printed: client.is_none_or(|client| client.flag("fPrintsWithSheet", true)),
        content: match picture {
            Some(picture) => DrawingContent::Picture(picture),
            None => DrawingContent::Other(Arc::new(DrawingObject {
                element: Arc::new(content.clone()),
                related: Arc::new(related),
                alternate,
                embedded: None,
            })),
        },
    }
}

pub(crate) fn find_local<'a>(element: &'a Element, local: &str) -> Option<&'a Element> {
    element.elements().find_map(|child| if child.local == local { Some(child) } else { find_local(child, local) })
}

/// The element with the rotation of a shape, a picture or a group.
pub(crate) fn transform_of(element: &Element) -> Option<&Element> {
    let properties = element.child_local("spPr").or_else(|| element.child_local("grpSpPr"));
    properties.and_then(|properties| properties.child_local("xfrm")).or_else(|| element.child_local("xfrm"))
}

/// A picture with nothing but its data and what is cut off, which the model has a type for.
fn read_picture(element: &Element, related: &[RelatedPart]) -> Option<Picture> {
    let only = |element: &Element, known: &[&str]| element.elements().all(|child| known.contains(&&*child.local));
    let fill = element.child_local("blipFill").filter(|_| element.is(Ns::XDR, "pic") && element.attributes.is_empty())?;
    let blip = fill.child_local("blip")?;
    let shape = element.child_local("spPr")?;
    let is_rectangle = shape.child_local("prstGeom").is_none_or(|geometry| geometry.attr("prst") == Some("rect"));
    let properties = find_local(element, "cNvPr")?;
    let is_plain = only(fill, &["blip", "srcRect", "stretch"])
        && blip.elements().next().is_none_or(|child| child.local == "extLst" && only_local_dpi(child))
        && only(shape, &["xfrm", "prstGeom"])
        && is_rectangle
        && only(properties, &["extLst"])
        && element.child_local("style").is_none();
    if !is_plain {
        return None;
    }
    let id = blip.attr_ns(Ns::R, "embed")?;
    let RelatedTarget::Part(part) = &related.iter().find(|item| item.id == id)?.target else { return None };
    let PartContent::Data(data) = &part.content else { return None };
    let crop = fill.child_local("srcRect");
    let side = |name: &str| crop.and_then(|crop| crop.parsed(name)).unwrap_or(0);
    Some(Picture {
        data: data.clone(),
        content_type: part.content_type.clone(),
        crop: [side("l"), side("t"), side("r"), side("b")],
    })
}

/// Whether the extensions of a picture say no more than how it is scaled for printing.
fn only_local_dpi(list: &Element) -> bool {
    list.elements().all(|ext| ext.elements().all(|child| child.local == "useLocalDpi"))
}

/// The data of a diagram whose shapes have another relationship now.
fn renamed_data(part: &EmbeddedPart, changed: &[(SmallStr, SmallStr)]) -> Option<Arc<[u8]>> {
    let mut element = Element::parse_bytes(&part.to_bytes()).ok()?;
    let old = diagram_drawing(&element)?;
    let (_, new) = changed.iter().find(|(known, _)| known == old)?;
    element.visit_mut(&mut |element| {
        if element.local == "dataModelExt" {
            element.set("relId", new.clone());
        }
    });
    Some(element.to_part().into())
}

/// What the drawings of a package share while it is written.
#[derive(Default)]
pub(crate) struct DrawingWriter {
    /// The pictures that are in the package, by their data.
    pub pictures: FxHashMap<Arc<[u8]>, String>,
    /// The filters of slicers that are of a table.
    pub table_slicers: Vec<Arc<str>>,
}

fn extension_of(content_type: &str) -> &'static str {
    match content_type {
        ct::JPEG => "jpeg",
        ct::GIF => "gif",
        ct::BMP => "bmp",
        ct::TIFF => "tiff",
        ct::SVG => "svg",
        ct::EMF => "emf",
        ct::WMF => "wmf",
        _ => "png",
    }
}

/// A name for a part that is free: `wanted`, or one with another number.
pub(crate) fn free_uri(package: &Package, wanted: &str) -> String {
    if package.part(wanted).is_none() {
        return wanted.to_owned();
    }
    let (stem, extension) = wanted.rsplit_once('.').unwrap_or((wanted, "xml"));
    package.free_uri(stem.trim_end_matches(|character: char| character.is_ascii_digit()), extension)
}

impl DrawingWriter {
    fn add_picture(&mut self, package: &mut Package, data: &Arc<[u8]>, content_type: &str) -> String {
        if let Some(uri) = self.pictures.get(data) {
            return uri.clone();
        }
        let uri = package.free_uri("/xl/media/image", extension_of(content_type));
        package.add_part(&uri, content_type, data.clone());
        self.pictures.insert(data.clone(), uri.clone());
        uri
    }

    /// Adds the parts a source refers to, and gives the relationships with another identifier than
    /// before: the old one and the new one.
    fn add_related(&mut self, package: &mut Package, source: &str, related: &[RelatedPart]) -> Vec<(SmallStr, SmallStr)> {
        let mut changed: Vec<(SmallStr, SmallStr)> = Vec::new();
        // The data of a diagram names its shapes, which have to be there first.
        let (data, others): (Vec<_>, Vec<_>) = related.iter().partition(|item| item.rel_type == rel::DIAGRAM_DATA);
        for item in others.into_iter().chain(data) {
            let (target, external) = match &item.target {
                RelatedTarget::External(target) => (target.to_string(), true),
                RelatedTarget::Part(part) => {
                    let is_picture = &*item.rel_type == rel::IMAGE && part.related.is_empty();
                    let uri = if is_picture {
                        self.add_picture(package, &part.to_bytes(), &part.content_type)
                    } else {
                        let uri = free_uri(package, &part.uri);
                        let data = if item.rel_type == rel::DIAGRAM_DATA { renamed_data(part, &changed) } else { None };
                        package.add_part(&uri, &part.content_type, data.unwrap_or_else(|| part.to_bytes()));
                        self.add_related(package, &uri, &part.related);
                        uri
                    };
                    (ferroui_openxml::relative_target(source, &uri), false)
                }
            };
            let relationships = package.rels_mut(source);
            if relationships.get(&item.id).is_none() {
                let (id, rel_type) = (item.id.clone(), item.rel_type.clone());
                relationships.insert(Relationship { id, rel_type, target: target.into(), external });
            } else {
                changed.push((item.id.clone(), relationships.add(&item.rel_type, &target, external)));
            }
        }
        changed
    }

    /// Writes the drawings of a worksheet as the part `uri`. `objects` are the numbers of the
    /// embedded objects that the worksheet has: others are pictures.
    pub fn write(
        &mut self,
        package: &mut Package,
        uri: &str,
        drawings: &[Drawing],
        objects: &[u32],
        controls: &[WrittenControl],
    ) {
        package.add_part(uri, ct::DRAWINGS, Vec::new());
        let mut root = Element::new(Ns::XDR, "wsDr").with_declaration(Ns::XDR).with_declaration(Ns::A);
        for drawing in drawings {
            let (content, alternative) = match &drawing.content {
                DrawingContent::Picture(picture) => (self.write_picture(package, uri, drawing, picture), None),
                DrawingContent::Slicer(slicer) => {
                    let mut frame = crate::slicers::write_frame(drawing, self.table_slicers.contains(&slicer.cache));
                    update_properties(&mut frame, drawing);
                    (frame, None)
                }
                DrawingContent::Control(_) => {
                    let Some(control) = controls.iter().find(|control| control.id == drawing.id) else { continue };
                    (control.place.clone(), Some((Ns::A14, None)))
                }
                DrawingContent::Other(payload) => {
                    let Some(mut object) = payload.as_any().downcast_ref::<DrawingObject>() else { continue };
                    let embedded =
                        object.embedded.as_deref().filter(|known| known.id == drawing.id && objects.contains(&known.id));
                    if let Some(embedded) = embedded {
                        // The worksheet has the picture. Here is the place only.
                        let Some(place) = &embedded.place else { continue };
                        object = place;
                    }
                    let ids = self.add_related(package, uri, &object.related);
                    let mut element = Element::clone(&object.element);
                    element.visit_mut(&mut |element| {
                        for attribute in element.attributes.iter_mut().filter(|attribute| attribute.ns == Ns::R) {
                            if let Some((_, id)) = ids.iter().find(|(old, _)| *old == attribute.value) {
                                attribute.value = id.clone();
                            }
                        }
                    });
                    if embedded.is_some() {
                        update_properties(&mut element, &Drawing { is_hidden: true, ..drawing.clone() });
                    } else {
                        update_properties(&mut element, drawing);
                    }
                    (element, object.alternate.clone())
                }
            };
            let anchor = write_anchor(drawing, content);
            root.push(match alternative {
                Some((requires, fallback)) => {
                    let mut element = alternate(requires, anchor, None);
                    element.push(fallback.map_or_else(|| Element::new(Ns::MC, "Fallback"), |fallback| (*fallback).clone()));
                    element
                }
                None => anchor,
            });
        }
        if let Some(part) = package.part_mut(uri) {
            part.set_data(root.to_part());
        }
    }

    fn write_picture(&mut self, package: &mut Package, source: &str, drawing: &Drawing, picture: &Picture) -> Element {
        let uri = self.add_picture(package, &picture.data, &picture.content_type);
        let target = ferroui_openxml::relative_target(source, &uri);
        let id = package.rels_mut(source).get_or_add(rel::IMAGE, &target, false);
        let size = match drawing.anchor {
            Anchor::OneCell { width, height, .. } | Anchor::Absolute { width, height, .. } => (width, height),
            // The cells say how large it is.
            Anchor::TwoCells { .. } => (0, 0),
        };
        let mut element = crate::objects::picture_element(id, picture.crop, size);
        update_properties(&mut element, drawing);
        element
    }
}

/// Puts what the model has of a drawing into its markup.
pub(crate) fn update_properties(element: &mut Element, drawing: &Drawing) {
    // The contents of an `mc:AlternateContent` name the same drawing.
    if element.ns == Ns::MC {
        for child in element.elements_mut() {
            update_properties(child, drawing);
        }
        return;
    }
    fn first<'a>(element: &'a mut Element, local: &str) -> Option<&'a mut Element> {
        for child in element.elements_mut() {
            if child.local == local {
                return Some(child);
            }
            if let Some(found) = first(child, local) {
                return Some(found);
            }
        }
        None
    }
    if let Some(properties) = first(element, "cNvPr") {
        properties.set("id", drawing.id.to_string());
        properties.set("name", encode_text(&drawing.name));
        properties.set_text("descr", &drawing.description);
        properties.set_flag("hidden", drawing.is_hidden, false);
    }
    let holder = element.elements_mut().find(|child| matches!(&*child.local, "spPr" | "grpSpPr" | "xfrm"));
    let transform = match holder {
        Some(holder) if holder.local == "xfrm" => Some(holder),
        Some(holder) => holder.child_mut(Ns::A, "xfrm"),
        None => None,
    };
    if let Some(transform) = transform {
        if drawing.rotation == 0 {
            transform.remove_attr(Ns::NONE, "rot");
        } else {
            transform.set("rot", drawing.rotation.to_string());
        }
        transform.set_flag("flipH", drawing.flip_horizontal, false);
        transform.set_flag("flipV", drawing.flip_vertical, false);
    }
}

pub(crate) fn write_marker(local: &str, marker: Marker) -> Element {
    let item = |local: &str, value: String| Element::new(Ns::XDR, local).with_text(value);
    Element::new(Ns::XDR, local)
        .with_child(item("col", marker.cell.column.to_string()))
        .with_child(item("colOff", marker.column_offset.to_string()))
        .with_child(item("row", marker.cell.row.to_string()))
        .with_child(item("rowOff", marker.row_offset.to_string()))
}

fn write_anchor(drawing: &Drawing, content: Element) -> Element {
    let extent = |width: i64, height: i64| {
        Element::new(Ns::XDR, "ext").with_attr("cx", width.to_string()).with_attr("cy", height.to_string())
    };
    let anchor = match drawing.anchor {
        Anchor::TwoCells { from, to, behavior } => {
            let mut anchor = Element::new(Ns::XDR, "twoCellAnchor");
            if behavior != AnchorBehavior::MoveAndSize {
                anchor.set("editAs", behavior.to_name());
            }
            anchor.with_child(write_marker("from", from)).with_child(write_marker("to", to))
        }
        Anchor::OneCell { from, width, height } => {
            Element::new(Ns::XDR, "oneCellAnchor").with_child(write_marker("from", from)).with_child(extent(width, height))
        }
        Anchor::Absolute { x, y, width, height } => {
            let position = Element::new(Ns::XDR, "pos").with_attr("x", x.to_string()).with_attr("y", y.to_string());
            Element::new(Ns::XDR, "absoluteAnchor").with_child(position).with_child(extent(width, height))
        }
    };
    let mut client = Element::new(Ns::XDR, "clientData");
    client.set_flag("fLocksWithSheet", drawing.is_locked, true);
    client.set_flag("fPrintsWithSheet", drawing.is_printed, true);
    anchor.with_child(content).with_child(client)
}
