//! SmartArt on a sheet. The frame of a diagram holds the shapes that its layout makes, as a group
//! holds its own, so that they can be found, selected and changed like other shapes. They are saved
//! with the diagram and not with the sheet.

use super::{Shape, ShapeContent, Sheet};
use ferroui_drawingml::diagram::DiagramShape;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::text::{CharacterProperties, ListStyle, Paragraph, TextBody};
use ferroui_openxml::{
    rel, relative_target, resolve_target, Element, Ns, Package, Relationship, Relationships, SmallStr,
};
use ferroui_openxml_diagram::model::{
    ColorsDefinition, ConnectionKind, DataModel, LayoutDefinition, Point, StyleDefinition,
};
use ferroui_openxml_diagram::{drawing, Diagram};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

/// A diagram in a frame.
#[derive(Clone, Debug)]
pub struct DiagramFrame {
    /// The element with the relationships of its parts (`dgm:relIds`).
    pub ids: Arc<Element>,
    /// From the back to the front. Their places are in the frame.
    pub shapes: Vec<Arc<Shape>>,
    /// The part whose relationships name the pictures in the shapes.
    pub images: Option<Arc<str>>,
    /// What is in the parts, after it was changed.
    pub(crate) diagram: Option<Arc<Diagram>>,
}

impl PartialEq for DiagramFrame {
    fn eq(&self, other: &Self) -> bool {
        self.ids == other.ids && self.shapes == other.shapes
    }
}

/// The attributes of `dgm:relIds`: the data, the layout, the style and the colors.
pub(crate) const PARTS: [&str; 4] = ["dm", "lo", "qs", "cs"];

/// The identifiers of the shapes of diagrams begin here. They are made from the points that the
/// shapes stand for, and are not saved.
const FIRST: u32 = 0x8000_0000;

/// Whether an identifier is one of a shape of a diagram.
pub(crate) fn is_part(id: u32) -> bool {
    id >= FIRST
}

fn part_id(point: &str, taken: &mut FxHashSet<u32>) -> u32 {
    let hash = point.bytes().fold(0x811c_9dc5_u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193));
    let mut id = hash | FIRST;
    while !taken.insert(id) {
        id = id.wrapping_add(1) | FIRST;
    }
    id
}

/// Takes the sizes that a layout gives to characters out of the runs: they belong to the levels of
/// the text. What stays in the runs is what the text of the diagram says itself.
fn with_levels(mut text: TextBody) -> TextBody {
    let mut styles = ListStyle::clone(&text.list_style);
    let mut given: [Option<(Option<i32>, Option<i32>)>; 9] = [None; 9];
    for paragraph in &mut text.paragraphs {
        let level = usize::from(paragraph.properties.level.unwrap_or(0)).min(8);
        let first = paragraph.runs.first().map(|run| &run.properties).or(paragraph.end.as_ref());
        let Some(first) = first else { continue };
        let (size, kerning) = *given[level].get_or_insert((first.size, first.kerning));
        let strip = |characters: &mut Arc<CharacterProperties>| {
            let is_same = |own: Option<i32>, given: Option<i32>| own.is_some() && own == given;
            if is_same(characters.size, size) || is_same(characters.kerning, kerning) {
                let characters = Arc::make_mut(characters);
                characters.size = characters.size.filter(|own| Some(*own) != size);
                characters.kerning = characters.kerning.filter(|own| Some(*own) != kerning);
            }
        };
        let paragraph = Arc::make_mut(paragraph);
        paragraph.runs.iter_mut().for_each(|run| strip(&mut run.properties));
        paragraph.end.iter_mut().for_each(strip);
    }
    for (level, given) in given.into_iter().enumerate() {
        let Some((size, kerning)) = given else { continue };
        let own = styles.level_mut(level);
        let mut characters = own.characters.as_deref().cloned().unwrap_or_default();
        (characters.size, characters.kerning) = (size.or(characters.size), kerning.or(characters.kerning));
        own.characters = Some(Arc::new(characters));
    }
    text.list_style = Arc::new(styles);
    text
}

/// The points whose texts are in the shapes of a diagram, in their order, by the point of the shape.
pub(crate) fn shown_points(data: &DataModel) -> FxHashMap<&str, Vec<&Point>> {
    let index = data.index();
    let of = |id: &str| index.get(id).map(|at| &data.points[*at]);
    let mut orders: FxHashMap<&str, Vec<(u32, &Point)>> = FxHashMap::default();
    for connection in &data.connections {
        if let (ConnectionKind::PresentationOf, Some(point)) = (connection.kind, of(&connection.source)) {
            orders.entry(&connection.destination).or_default().push((connection.destination_order, point));
        }
    }
    let mut shown: FxHashMap<&str, Vec<&Point>> = FxHashMap::default();
    for point in &data.points {
        let mut own = orders.remove(&*point.id).unwrap_or_default();
        own.sort_by_key(|(order, _)| *order);
        let mut own: Vec<&Point> = own.into_iter().map(|(_, point)| point).collect();
        if own.is_empty() {
            // A shape with nothing to show, such as an arrow, stands for a point all the same.
            own.extend(of(point.property("presAssocID").unwrap_or(&point.id)));
        }
        shown.insert(&point.id, own);
    }
    shown
}

/// The shapes of a diagram as those of a sheet. Those of `before` are taken again where they are the
/// same.
pub(crate) fn shapes_of(made: Vec<DiagramShape>, data: &DataModel, before: &[Arc<Shape>]) -> Vec<Arc<Shape>> {
    let shown = shown_points(data);
    // An empty text says in the editor what it is for, but not those of arrows.
    let has_node = |point: &str| shown.get(point).is_none_or(|all| all.iter().any(|point| point.is_node()));
    fn shape_of(
        made: DiagramShape,
        taken: &mut FxHashSet<u32>,
        before: &[Arc<Shape>],
        has_node: &dyn Fn(&str) -> bool,
    ) -> Arc<Shape> {
        let id = part_id(&made.model_id, taken);
        let old = before.iter().find(|shape| shape.id == id);
        let content = if made.children.is_empty() {
            ShapeContent::Shape
        } else {
            let before = old.map_or(&[][..], |old| old.children());
            let children = made.children.into_iter();
            ShapeContent::Group(children.map(|child| shape_of(child, taken, before, has_node)).collect())
        };
        let mut shape = Shape::of_diagram(content, id, &made.model_id);
        shape.name = made.name;
        shape.properties = Arc::new(made.properties);
        shape.style = made.style.map(Arc::new);
        let text = made.text.filter(|text| !text.is_empty() || has_node(&made.model_id));
        shape.text = text.map(with_levels).map(Arc::new);
        shape.text_transform = made.text_transform;
        match old {
            Some(old) if **old == shape => Arc::clone(old),
            _ => Arc::new(shape),
        }
    }
    let mut taken = FxHashSet::default();
    made.into_iter().map(|made| shape_of(made, &mut taken, before, &has_node)).collect()
}

/// The fill and the line of the whole diagram, which its data has (`dgm:bg`, `dgm:whole`).
pub(crate) fn ground(data: &DataModel) -> (Option<Fill>, Option<Arc<Line>>) {
    let line = data.whole.as_ref().and_then(|whole| whole.child_local("ln")).map(|line| Arc::new(Line::read(line)));
    (data.background.as_ref().and_then(Fill::find), line)
}

impl DiagramFrame {
    pub(super) fn new(ids: Element) -> Self {
        Self { ids: Arc::new(ids), shapes: Vec::new(), images: None, diagram: None }
    }

    /// The part of a relationship of the diagram: `dm`, `lo`, `qs` or `cs`.
    pub(crate) fn part(&self, sheet: &Sheet, name: &str) -> Option<String> {
        sheet.resolve(self.ids.attr_ns(Ns::R, name)?)
    }

    fn data(&self, package: &Package, sheet: &Sheet) -> Option<DataModel> {
        let part = package.part(&self.part(sheet, PARTS[0])?)?;
        DataModel::read(&part.element().ok()?).ok()
    }

    /// The part with the shapes as they were saved.
    pub(crate) fn drawing(&self, sheet: &Sheet, data: &DataModel) -> Option<String> {
        let named = data.drawing_relationship().and_then(|id| sheet.resolve(id));
        // Files that do not name it can have only one.
        named.or_else(|| {
            let is_drawing = |one: &&ferroui_openxml::Relationship| one.rel_type == rel::DIAGRAM_PERSIST_LAYOUT;
            let mut all = sheet.relationships.iter().filter(is_drawing);
            let only = all.next().filter(|_| all.next().is_none())?;
            sheet.resolve(&only.id)
        })
    }

    pub(super) fn saved_drawing(&self, package: &Package, sheet: &Sheet) -> Option<String> {
        self.drawing(sheet, &self.data(package, sheet)?)
    }

    /// What is in the parts.
    pub(crate) fn read(&self, package: &Package, sheet: &Sheet) -> Option<Arc<Diagram>> {
        if let Some(diagram) = &self.diagram {
            return Some(Arc::clone(diagram));
        }
        let element = |name| package.part(&self.part(sheet, name)?)?.element().ok();
        Some(Arc::new(Diagram {
            data: self.data(package, sheet)?,
            layout: LayoutDefinition::read(element(PARTS[1])?).ok()?,
            style: StyleDefinition::read(element(PARTS[2])?).ok()?,
            colors: ColorsDefinition::read(element(PARTS[3])?).ok()?,
        }))
    }
}

/// A relationship of a part that leads to where one of another part does.
pub(crate) fn relate_like(own: &mut Relationships, uri: &str, other: &str, known: &Relationship) -> SmallStr {
    if known.external {
        return own.get_or_add(&known.rel_type, &known.target, true);
    }
    let target = resolve_target(other, &known.target);
    let same = own.iter().find(|own| {
        !own.external
            && own.rel_type == known.rel_type
            && resolve_target(uri, &own.target).eq_ignore_ascii_case(&target)
    });
    match same.map(|same| same.id.clone()) {
        Some(same) => same,
        None => own.add(&known.rel_type, &relative_target(uri, &target), false),
    }
}

/// Gives the links of a text the relationships of another part.
pub(crate) fn map_links(paragraph: &mut Arc<Paragraph>, relate: &mut dyn FnMut(&str) -> Option<SmallStr>) {
    let has_link = |own: &CharacterProperties| own.click.is_some() || own.hover.is_some();
    let runs = paragraph.runs.iter().map(|run| &run.properties);
    if !runs.chain(&paragraph.end).any(|own| has_link(own)) {
        return;
    }
    let paragraph = Arc::make_mut(paragraph);
    let runs = paragraph.runs.iter_mut().map(|run| &mut run.properties);
    for own in runs.chain(&mut paragraph.end).filter(|own| has_link(own)) {
        let own = Arc::make_mut(own);
        for link in [&mut own.click, &mut own.hover].into_iter().flatten() {
            if let Some(id) = link.relationship().filter(|id| !id.is_empty()) {
                link.set_relationship(&relate(&id).unwrap_or_default());
            }
        }
    }
}

/// Lets the links in the shapes of a diagram use relationships of the sheet, as those of all other
/// shapes do. `known` are those of the part at `uri`.
pub(crate) fn links_to_sheet(shapes: &mut [Arc<Shape>], sheet: &mut Sheet, uri: &str, known: &Relationships) {
    if !known.iter().any(|known| matches!(&*known.rel_type, rel::HYPERLINK | rel::SLIDE)) {
        return;
    }
    let (own, mut related) = (Arc::clone(&sheet.uri), Relationships::clone(&sheet.relationships));
    for shape in shapes {
        let Some(mut text) = shape.text.as_deref().cloned() else { continue };
        for paragraph in &mut text.paragraphs {
            map_links(paragraph, &mut |id| Some(relate_like(&mut related, &own, uri, known.get(id)?)));
        }
        if shape.text.as_deref() != Some(&text) {
            Arc::make_mut(shape).text = Some(Arc::new(text));
        }
    }
    sheet.relationships = Arc::new(related);
}

/// Gives the texts of saved shapes the colors that the colors of the diagram say. A saved shape has the
/// color of its style alone, such as white on a shape that the colors make white too.
fn set_text_colors(shapes: &mut [DiagramShape], data: &DataModel, colors: &ColorsDefinition) {
    let index = data.index();
    for shape in shapes {
        set_text_colors(&mut shape.children, data, colors);
        let point = index.get(&*shape.model_id).map(|at| &data.points[*at]);
        let label = point.and_then(|point| point.property("presStyleLbl")).and_then(|name| colors.label(name));
        let (Some(style), Some(label)) = (&mut shape.style, label) else { continue };
        let place = point.and_then(|point| point.property("presStyleIdx")?.parse().ok()).unwrap_or(0_usize);
        if let Some(color) = label.text_fill.colors.iter().cycle().nth(place % label.text_fill.colors.len().max(1)) {
            style.font_color = Some(color.clone());
        }
    }
}

/// Takes the shapes of the diagrams that do not have them yet out of their saved drawings.
pub(super) fn load(sheet: &mut Sheet, package: &Package) {
    let mut missing = Vec::new();
    sheet.visit(&mut |shape| {
        if let ShapeContent::Diagram(frame) = &shape.content {
            if frame.shapes.is_empty() && frame.diagram.is_none() {
                missing.push((shape.id, Arc::clone(frame)));
            }
        }
    });
    for (id, mut frame) in missing {
        let Some(data) = frame.data(package, sheet) else { continue };
        let drawing = frame.drawing(sheet, &data).filter(|uri| package.part(uri).is_some());
        let images = drawing.clone().or_else(|| frame.part(sheet, PARTS[0]));
        let shapes = drawing.and_then(|uri| package.part(&uri)?.element().ok());
        let own = Arc::make_mut(&mut frame);
        own.images = images.map(Arc::from);
        if let Some(mut made) = shapes.map(|drawing| drawing::read(&drawing)) {
            let colors = own.part(sheet, PARTS[3]).and_then(|uri| package.part(&uri)?.element().ok());
            if let Some(colors) = colors.and_then(|colors| ColorsDefinition::read(colors).ok()) {
                set_text_colors(&mut made, &data, &colors);
            }
            own.shapes = shapes_of(made, &data, &[]);
        }
        if let Some(uri) = own.images.clone() {
            links_to_sheet(&mut own.shapes, sheet, &uri, package.rels(&uri));
        }
        sheet.change_shape(id, |shape| {
            let properties = shape.properties_mut();
            (properties.fill, properties.line) = ground(&data);
            shape.content = ShapeContent::Diagram(frame);
        });
    }
}

/// Reads the shapes of all diagrams of a sheet again, after its relationships were given to others.
pub(super) fn reload(sheet: &mut Sheet, package: &Package) {
    let mut all = Vec::new();
    sheet.visit(&mut |shape| all.extend(shape.diagram().map(|frame| (shape.id, Arc::clone(&frame.ids)))));
    for (id, ids) in all {
        let frame = DiagramFrame { ids, shapes: Vec::new(), images: None, diagram: None };
        sheet.change_shape(id, |shape| shape.content = ShapeContent::Diagram(Arc::new(frame)));
    }
    load(sheet, package);
}

impl Shape {
    /// The diagram in the frame.
    pub fn diagram(&self) -> Option<&Arc<DiagramFrame>> {
        match &self.content {
            ShapeContent::Diagram(frame) => Some(frame),
            _ => None,
        }
    }

    /// The diagrams in the shape, which can be a group.
    pub(super) fn diagrams(&self) -> Vec<&Arc<DiagramFrame>> {
        let own = self.diagram().into_iter();
        own.chain(self.children().iter().flat_map(|child| child.diagrams())).collect()
    }
}

/// The name of the attribute with the point that a shape stands for.
pub(super) fn point_attribute(point: &str) -> (Ns, SmallStr, SmallStr) {
    (Ns::NONE, "modelId".into(), point.into())
}
