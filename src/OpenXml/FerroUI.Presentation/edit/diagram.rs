//! SmartArt: inserting it, changing its nodes and its looks, and turning it into text and shapes.
//!
//! The shapes of a diagram are in its frame like those of a group, and every command changes them as
//! it changes others. When it is done, [`Editor::fold_diagrams`] writes what was changed into the
//! data of the diagram and lays that out again: what is saved is the data.

use super::lists::give_bullets;
use super::{Editor, Merge, Selection, State};
use crate::model::diagram::{ground, links_to_sheet, map_links, relate_like, shapes_of, shown_points, PARTS};
use crate::model::{DiagramFrame, PlaceholderKind, Shape, ShapeContent, Sheet, SheetContext, SheetRef};
use crate::render::SlideRenderer;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::ShapeProperties;
use ferroui_drawingml::text::{Bullet, Paragraph, ParagraphProperties, Run, TextBody};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_openxml::{ct, rel, relative_target, resolve_target, Element, Ns, Package, Relationships, SmallStr};
use ferroui_openxml_diagram::model::{ConnectionKind, HierarchyBranch, Point, PointKind};
use ferroui_openxml_diagram::{
    drawing, ColorsKind, Diagram, DiagramLayout, LayoutKind, NodePlace, OutlineEntry, ShapeChange, StyleKind,
};
use std::sync::Arc;

/// Where new parts of diagrams are, with the relationship and the content type of each.
const FILES: [(&str, &str, &str); 4] = [
    ("/ppt/diagrams/data", rel::DIAGRAM_DATA, ct::DIAGRAM_DATA),
    ("/ppt/diagrams/layout", rel::DIAGRAM_LAYOUT_DEFINITION, ct::DIAGRAM_LAYOUT_DEFINITION),
    ("/ppt/diagrams/quickStyle", rel::DIAGRAM_STYLE, ct::DIAGRAM_STYLE),
    ("/ppt/diagrams/colors", rel::DIAGRAM_COLORS, ct::DIAGRAM_COLORS),
];
const DRAWINGS: &str = "/ppt/diagrams/drawing";

/// How often a diagram is laid out again to bring a shape to its place, and how close is enough, in
/// EMU.
const STEPS: usize = 6;
const CLOSE: i64 = 100;

/// What the diagram of the selection looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DiagramFormat {
    /// `None` for a layout that is not in the gallery. The same for the others.
    pub layout: Option<LayoutKind>,
    pub style: Option<StyleKind>,
    pub colors: Option<ColorsKind>,
    pub is_reversed: bool,
    pub can_be_reversed: bool,
    /// How the children of the selected node of an organization chart are placed.
    pub branch: Option<HierarchyBranch>,
    /// Whether the layout is an organization chart, which has assistants.
    pub is_organization_chart: bool,
}

impl SlideRenderer {
    /// Lays out a diagram in a frame, whose size is in EMU. An empty node gets the room for the text
    /// that an editor shows in it.
    pub fn lay_out_diagram(&self, diagram: &Diagram, width: i64, height: i64, context: &SheetContext) -> DiagramLayout {
        let is_empty = |point: &Point| point.is_node() && point.text.as_ref().is_none_or(|text| text.is_empty());
        let empty: Vec<&SmallStr> =
            diagram.data.points.iter().filter(|point| is_empty(point)).map(|point| &point.id).collect();
        if empty.is_empty() {
            return diagram.layout(width, height, context.theme_context(), self.text_context());
        }
        let mut filled = diagram.clone();
        for point in filled.data.points.iter_mut().filter(|point| is_empty(point)) {
            point.text.get_or_insert_default().set_text("[Text]");
        }
        let mut layout = filled.layout(width, height, context.theme_context(), self.text_context());
        let shown = shown_points(&diagram.data);
        for shape in &mut layout.shapes {
            let (Some(text), Some(shown)) = (&mut shape.text, shown.get(&*shape.model_id)) else { continue };
            let owners = paragraphs_of(shown);
            for (paragraph, (owner, _)) in text.paragraphs.iter_mut().zip(owners) {
                if empty.contains(&&owner) {
                    let paragraph = Arc::make_mut(paragraph);
                    paragraph.end = paragraph.runs.first().map(|run| Arc::clone(&run.properties));
                    paragraph.runs.clear();
                }
            }
        }
        layout
    }
}

/// The points and their paragraphs that the paragraphs of a shape are.
fn paragraphs_of(shown: &[&Point]) -> Vec<(SmallStr, usize)> {
    let count = |point: &Point| {
        let count = point.text.as_ref().map_or(0, |text| text.paragraphs.len());
        if point.is_node() {
            count.max(1)
        } else {
            count
        }
    };
    shown.iter().flat_map(|point| (0..count(point)).map(|index| (point.id.clone(), index))).collect()
}

/// Takes over what was changed of a paragraph. The level and the bullets are those of the layout.
fn change_paragraph(own: &mut ParagraphProperties, before: &ParagraphProperties, after: &ParagraphProperties) {
    macro_rules! take {
        ($($name:ident)+) => {
            $(if before.$name != after.$name {
                own.$name.clone_from(&after.$name);
            })+
        };
    }
    take!(alignment right_to_left line_spacing space_before space_after margin_end tabs font_alignment);
}

/// Writes the sizes that characters have into them: a text with sizes of its own keeps all.
fn with_sizes(paragraph: &mut Paragraph, text: &TextBody) {
    let level = usize::from(paragraph.properties.level.unwrap_or(0)).min(8);
    let given = text.list_style.levels[level].as_ref().and_then(|level| level.characters.as_ref()?.size);
    for run in &mut paragraph.runs {
        if run.properties.size.is_none() && given.is_some() {
            Arc::make_mut(&mut run.properties).size = given;
        }
    }
    if paragraph.runs.is_empty() && given.is_some() {
        let end = paragraph.end.get_or_insert_default();
        if end.size.is_none() {
            Arc::make_mut(end).size = given;
        }
    }
}

/// Takes the sizes out of characters that are fitted to their shape.
fn without_sizes(paragraph: &mut Paragraph) {
    let characters = paragraph.runs.iter_mut().map(|run| &mut run.properties).chain(&mut paragraph.end);
    for characters in characters.filter(|characters| characters.size.is_some()) {
        Arc::make_mut(characters).size = None;
    }
}

/// Writes a changed text of a shape into the nodes whose texts are in it. A paragraph that is new
/// under another one with a bullet is a new node; a node whose paragraphs are all gone is deleted.
fn change_text(
    diagram: &mut Diagram,
    shape: &str,
    before: &TextBody,
    after: &TextBody,
    relate: &mut dyn FnMut(&str) -> Option<SmallStr>,
) {
    let shown = shown_points(&diagram.data);
    let Some(shown) = shown.get(shape) else { return };
    let owners = paragraphs_of(shown);
    let first = shown.first().map(|point| point.id.clone());
    let (old, new) = (&before.paragraphs, &after.paragraphs);
    if owners.len() != old.len() {
        // The saved shapes do not show what is in the data, or the text is the first one.
        if let Some(first) = first {
            let mut text = TextBody { paragraphs: new.clone(), ..TextBody::default() };
            text.paragraphs.iter_mut().for_each(|paragraph| map_links(paragraph, relate));
            for paragraph in &mut text.paragraphs {
                Arc::make_mut(paragraph).properties = Arc::default();
            }
            let has_size = |paragraph: &Arc<Paragraph>| paragraph.runs.iter().any(|run| run.properties.size.is_some());
            let keeps_size = text.paragraphs.iter().any(has_size);
            diagram.set_text_body(&first, text);
            if keeps_size {
                diagram.keep_text_size(&first, true);
            }
        }
        return;
    }
    // The paragraphs at both ends that stayed as they were belong to who they belonged to.
    let start = old.iter().zip(new).take_while(|(old, new)| old == new).count();
    let most = old.len().min(new.len()) - start;
    let end = old.iter().rev().zip(new.iter().rev()).take(most).take_while(|(old, new)| old == new).count();
    let owner_of = |index: usize| -> (Option<usize>, usize) {
        if index < start {
            (Some(index), index)
        } else if index >= new.len() - end {
            let own = index + old.len() - new.len();
            (Some(own), own)
        } else if index < old.len() - end {
            (Some(index), index)
        } else {
            (None, (old.len() - end).saturating_sub(1))
        }
    };
    // The nodes whose characters have sizes that a user gave them, now or before.
    let mut sized: Vec<SmallStr> =
        shown.iter().filter(|point| point.keeps_text_size()).map(|point| point.id.clone()).collect();
    for (index, paragraph) in new.iter().enumerate() {
        let like = owner_of(index).1;
        let was = |size| old[like].runs.iter().any(|run| run.properties.size == size);
        let is_new = |run: &Run| run.properties.size.is_some() && !was(run.properties.size);
        if paragraph.runs.iter().any(is_new) && !sized.contains(&owners[like].0) {
            sized.push(owners[like].0.clone());
        }
    }
    let mut texts: Vec<(SmallStr, Vec<Arc<Paragraph>>)> = Vec::new();
    // New nodes, each behind another one.
    let mut added: Vec<(SmallStr, Arc<Paragraph>)> = Vec::new();
    for (index, paragraph) in new.iter().enumerate() {
        let (known, like) = owner_of(index);
        let (owner, place) = &owners[like];
        let mut own = Paragraph::clone(paragraph);
        if sized.contains(owner) {
            with_sizes(&mut own, after);
        } else {
            without_sizes(&mut own);
        }
        let saved = diagram.text(owner).and_then(|text| text.paragraphs.get(*place)).cloned().unwrap_or_default();
        let mut properties = ParagraphProperties::clone(&saved.properties);
        change_paragraph(&mut properties, &old[like].properties, &paragraph.properties);
        own.properties = Arc::new(properties);
        let mut own = Arc::new(own);
        map_links(&mut own, relate);
        let has_bullet = !matches!(old[like].properties.bullet, None | Some(Bullet::None));
        if known.is_none() && has_bullet {
            added.push((owner.clone(), own));
            continue;
        }
        match texts.iter_mut().find(|(id, _)| id == owner) {
            Some((_, paragraphs)) => paragraphs.push(own),
            None => texts.push((owner.clone(), vec![own])),
        }
    }
    let mut gone: Vec<SmallStr> = owners.iter().map(|(owner, _)| owner.clone()).collect();
    gone.dedup();
    gone.retain(|owner| texts.iter().all(|(id, _)| id != owner));
    for id in &sized {
        diagram.keep_text_size(id, true);
    }
    for (id, paragraphs) in texts {
        let text = diagram.text(&id).cloned().unwrap_or_default();
        let is_same = text.paragraphs == paragraphs;
        if !is_same {
            diagram.set_text_body(&id, TextBody { paragraphs, ..text });
        }
    }
    for (behind, paragraph) in added.into_iter().rev() {
        if let Some(id) = diagram.add_node(Some(&behind), NodePlace::After, "") {
            diagram.set_text_body(&id, TextBody { paragraphs: vec![paragraph], ..TextBody::default() });
            diagram.keep_text_size(&id, sized.contains(&behind));
        }
    }
    for id in gone {
        diagram.delete_node(&id);
    }
}

fn percent_of(point: &Point, name: &str) -> Option<f64> {
    Some(point.property(name)?.trim_end_matches('%').trim().parse::<f64>().ok()? / 100_000.0)
}

/// What a user changed of a shape so far.
fn change_of(point: &Point) -> ShapeChange {
    let number = |name| percent_of(point, name).unwrap_or(0.0);
    ShapeChange {
        scale: (percent_of(point, "custScaleX").unwrap_or(1.0), percent_of(point, "custScaleY").unwrap_or(1.0)),
        offset: (
            number("custLinFactX") + number("custLinFactNeighborX"),
            number("custLinFactY") + number("custLinFactNeighborY"),
        ),
        angle: number("custAng") * 100_000.0 / 60_000.0,
    }
}

fn center(bounds: EmuRect) -> (f64, f64) {
    (bounds.x as f64 + bounds.width as f64 / 2.0, bounds.y as f64 + bounds.height as f64 / 2.0)
}

/// Writes another place, size or rotation of a shape into the data. Returns whether the shape has
/// another size, which can give it another place in the layout.
fn change_place(diagram: &mut Diagram, shape: &str, before: &Transform2D, after: &Transform2D) -> bool {
    let Some(point) = diagram.data.point_mut(shape).filter(|point| point.kind == PointKind::Presentation) else {
        return false;
    };
    for (name, before, after) in [
        ("custFlipHor", before.flips_horizontally, after.flips_horizontally),
        ("custFlipVert", before.flips_vertically, after.flips_vertically),
    ] {
        if before != after {
            point.set_property(name, after.then_some("1"));
        }
    }
    let mut change = change_of(point);
    let turn = before.rotation_degrees() - change.angle;
    // What the layout puts on its side is scaled before that.
    let is_sideways = (turn.rem_euclid(180.0) - 90.0).abs() < 1.0;
    let size = |place: &Transform2D| {
        let (width, height) = (place.bounds.width.max(1) as f64, place.bounds.height.max(1) as f64);
        if is_sideways {
            (height, width)
        } else {
            (width, height)
        }
    };
    let (old, new) = (size(before), size(after));
    change.scale.0 *= new.0 / old.0;
    change.scale.1 *= new.1 / old.1;
    change.angle += after.rotation_degrees() - before.rotation_degrees();
    let (from, to) = (center(before.bounds), center(after.bounds));
    change.offset.0 = (change.offset.0 * old.0 + to.0 - from.0) / new.0;
    change.offset.1 = (change.offset.1 * old.1 + to.1 - from.1) / new.1;
    diagram.change_shape(shape, change);
    old != new
}

/// What something of the theme looks like with a color of its own: `phClr` in it is that color.
fn with_color(mut element: Element, color: Option<&DrawingColor>) -> Element {
    let Some(color) = color.map(DrawingColor::write) else { return element };
    element.visit_mut(&mut |element| {
        if &*element.local == "schemeClr" && element.attr("val") == Some("phClr") {
            let changes = std::mem::take(&mut element.children);
            *element = color.clone();
            element.children.extend(changes);
        }
    });
    element
}

/// The properties of a shape with what its style gives it written into them.
fn with_style(shape: &Shape, context: &SheetContext) -> ShapeProperties {
    let mut own = ShapeProperties::clone(&shape.properties);
    let Some(style) = &shape.style else { return own };
    let formats = &context.theme_context().theme.formats;
    if own.fill.is_none() {
        let fill = formats.fill(style.fill.index).map(Fill::write);
        own.fill = fill.and_then(|fill| Fill::read(&with_color(fill, style.fill.color.as_ref())));
    }
    if own.line.is_none() {
        let line = formats.line(style.line.index).map(|line| line.write("ln"));
        own.line = line.map(|line| Arc::new(Line::read(&with_color(line, style.line.color.as_ref()))));
    }
    if own.effects.is_none() {
        let effects = formats.effect(style.effect.index).map(|style| style.effects.write());
        own.effects = effects.map(|one| Arc::new(Effects::read(&with_color(one, style.effect.color.as_ref()))));
    }
    own
}

/// Writes another look of a shape into the data. `relate` gives the relationship of the data that
/// leads to where one of the changed shape does.
fn change_look(
    diagram: &mut Diagram,
    before: &Shape,
    after: &Shape,
    context: &SheetContext,
    relate: &mut dyn FnMut(&str) -> Option<SmallStr>,
) {
    let Some(point) = after.diagram_point().and_then(|point| diagram.data.point_mut(point)) else { return };
    let mut own = point.shape.as_ref().map(ShapeProperties::read).unwrap_or_default();
    // The data has no place for a style of one shape: it gets what the style looks like.
    let restyled = (before.style != after.style).then(|| with_style(after, context));
    let (from, to) = (&*before.properties, restyled.as_ref().unwrap_or(&after.properties));
    let mut is_changed = false;
    macro_rules! take {
        ($($name:ident)+) => {
            $(if from.$name != to.$name {
                own.$name.clone_from(&to.$name);
                is_changed = true;
            })+
        };
    }
    take!(geometry line effects scene shape);
    if from.fill != to.fill {
        is_changed = true;
        own.fill = to.fill.as_ref().and_then(|fill| mapped_fill(fill, relate));
    }
    if is_changed {
        point.shape = Some(own.write(Ns::DGM, "spPr"));
    }
}

/// Gives a shape that was in a diagram the relationships of the sheet for the pictures in it.
pub(super) fn take_pictures(shape: &mut Shape, package: &Package, images: Option<&str>, sheet: &mut Sheet) {
    let Some(images) = images else { return };
    let mut relate = |id: &str| {
        let known = package.rels(images).get(id).filter(|known| !known.external)?;
        Some(sheet.relate(&known.rel_type, &resolve_target(images, &known.target)))
    };
    if let Some(Fill::Picture(_)) = &shape.properties.fill {
        let fill = shape.properties.fill.as_ref().and_then(|fill| mapped_fill(fill, &mut relate));
        shape.properties_mut().fill = fill;
    }
}

/// A fill with other relationships.
fn mapped_fill(fill: &Fill, relate: &mut dyn FnMut(&str) -> Option<SmallStr>) -> Option<Fill> {
    let mut fill = fill.write();
    fill.visit_mut(&mut |element| {
        for attribute in element.attributes.iter_mut().filter(|attribute| attribute.ns == Ns::R) {
            attribute.value = relate(&attribute.value).unwrap_or_default();
        }
    });
    Fill::read(&fill)
}

impl Editor {
    fn context_of(&self, sheet: &Arc<Sheet>) -> SheetContext {
        self.document().context(sheet)
    }

    /// The identifier of the frame of the selected diagram, also when a shape in it is selected.
    pub fn diagram_id(&self) -> Option<u32> {
        let sheet = self.sheet();
        let of = |id: &u32| sheet.path(*id).iter().rev().find(|shape| shape.diagram().is_some()).map(|shape| shape.id);
        let mut all = self.selection().shapes.iter().map(of);
        let first = all.next()??;
        all.all(|other| other == Some(first)).then_some(first)
    }

    fn diagram_of(&self, id: u32) -> Option<Arc<Diagram>> {
        let sheet = self.sheet();
        sheet.shape(id)?.diagram()?.read(self.document().package(), &sheet)
    }

    /// The selected diagram.
    pub fn diagram(&self) -> Option<Arc<Diagram>> {
        self.diagram_of(self.diagram_id()?)
    }

    pub fn diagram_format(&self) -> Option<DiagramFormat> {
        let diagram = self.diagram()?;
        let layout = LayoutKind::from_id(diagram.layout.id());
        let node = self.diagram_node();
        Some(DiagramFormat {
            layout,
            style: StyleKind::from_id(&diagram.style.description.id),
            colors: ColorsKind::from_id(&diagram.colors.description.id),
            is_reversed: diagram.is_reversed(),
            can_be_reversed: diagram.can_be_reversed(),
            branch: node.as_ref().and_then(|node| diagram.branch_layout(node)),
            is_organization_chart: layout == Some(LayoutKind::OrganizationChart),
        })
    }

    /// The selected node of the diagram: the one with the caret, or the one of the selected shape.
    pub fn diagram_node(&self) -> Option<SmallStr> {
        let diagram = self.diagram()?;
        let sheet = self.sheet();
        let id = *self.selection().shapes.last()?;
        let point = sheet.shape(id)?.diagram_point()?;
        let shown = shown_points(&diagram.data);
        let shown = shown.get(&**point)?;
        let caret = self.selection().text.map_or(0, |text| text.focus.paragraph);
        let owners = paragraphs_of(shown);
        let own = owners.get(caret).or(owners.first()).map(|(owner, _)| owner.clone());
        own.filter(|id| diagram.data.point(id).is_some_and(Point::is_node))
    }

    /// The shape that shows the text of a node, and the paragraph of it.
    fn shape_of_node(&self, frame: u32, node: &str) -> Option<(u32, usize)> {
        let diagram = self.diagram_of(frame)?;
        let shown = shown_points(&diagram.data);
        let sheet = self.sheet();
        let shapes = sheet.shape(frame)?.parts();
        let place = |shape: &Arc<Shape>| {
            let owners = paragraphs_of(shown.get(&**shape.diagram_point()?)?);
            let paragraph = owners.iter().position(|(owner, _)| owner == node)?;
            Some((shape.text.is_some(), shape.id, paragraph))
        };
        let all: Vec<_> = shapes.iter().filter_map(place).collect();
        let found = all.iter().find(|(has_text, ..)| *has_text).or(all.first())?;
        Some((found.1, found.2))
    }

    /// The shapes of a diagram in the order in which they come after each other: the point of each,
    /// the level of its node, and whether it is the first one of that. What is between two nodes
    /// belongs to the second one.
    pub(super) fn diagram_steps(&self, sheet: &Sheet, shape: &Shape) -> Vec<(SmallStr, usize, bool)> {
        let diagram = shape.diagram().and_then(|frame| frame.read(self.document().package(), sheet));
        let Some(diagram) = diagram else { return Vec::new() };
        let (nodes, shown) = (diagram.outline(), shown_points(&diagram.data));
        let node = |id: &str| nodes.iter().position(|node| node.id == id);
        let parents =
            || diagram.data.connections.iter().filter(|connection| connection.kind == ConnectionKind::ParentOf);
        let node_of = |point: &Point| {
            let is_it = |id: &Option<SmallStr>| id.as_ref() == Some(&point.id);
            let found = parents().find(|it| is_it(&it.parent_transition) || is_it(&it.sibling_transition))?;
            if is_it(&found.parent_transition) {
                return node(&found.destination);
            }
            let after = parents().filter(|it| it.source == found.source && it.source_order > found.source_order);
            node(&after.min_by_key(|it| it.source_order).unwrap_or(found).destination)
        };
        let mut steps = Vec::new();
        for part in shape.parts() {
            let Some(id) = part.diagram_point() else { continue };
            let point = shown.get(&**id).and_then(|all| all.first());
            let place = point.and_then(|point| if point.is_node() { node(&point.id) } else { node_of(point) });
            // What is around or behind all nodes comes with the first one.
            let is_node = point.is_some_and(|point| point.is_node());
            steps.push((place.unwrap_or(0), is_node, id.clone()));
        }
        steps.sort_by_key(|(place, is_node, _)| (*place, *is_node));
        let mut before = None;
        let step = |(place, _, id): (usize, bool, SmallStr)| {
            let is_first = before.replace(place) != Some(place);
            (id, nodes.get(place).map_or(0, |node| node.level), is_first)
        };
        steps.into_iter().map(step).collect()
    }

    /// Selects the shape of a node of the selected diagram.
    pub fn select_diagram_node(&mut self, node: &str) -> bool {
        let shape = self.diagram_id().and_then(|frame| self.shape_of_node(frame, node));
        if let Some((shape, _)) = shape {
            self.select(Selection::shape(shape));
        }
        shape.is_some()
    }

    /// The lines of the text pane of the selected diagram.
    pub fn diagram_outline(&self) -> Option<Vec<OutlineEntry>> {
        Some(self.diagram()?.outline())
    }

    /// Changes the selected diagram. `change` says whether it did something.
    pub fn change_diagram(&mut self, name: &'static str, change: impl FnOnce(&mut Diagram) -> bool) -> bool {
        let Some(id) = self.diagram_id() else { return false };
        self.change_diagram_of(id, name, None, change)
    }

    /// Changes a diagram while its text is typed outside of the slide.
    pub fn type_in_diagram(&mut self, id: u32, change: impl FnOnce(&mut Diagram) -> bool) -> bool {
        self.change_diagram_of(id, "Typing", Some(Merge::Diagram(id)), change)
    }

    fn change_diagram_of(
        &mut self,
        id: u32,
        name: &'static str,
        merge: Option<Merge>,
        change: impl FnOnce(&mut Diagram) -> bool,
    ) -> bool {
        let Some(diagram) = self.diagram_of(id) else { return false };
        let mut changed = Diagram::clone(&diagram);
        if !change(&mut changed) {
            return false;
        }
        let node = self.diagram_node();
        self.run(name, merge, |editor| {
            let is_done = editor.put_diagram(id, changed);
            // Another layout has other shapes: the one with the same node takes the place of the
            // selected one.
            let sheet = editor.sheet();
            if editor.selection().shapes.iter().any(|shape| sheet.shape(*shape).is_none()) {
                let shape = node.and_then(|node| editor.shape_of_node(id, &node));
                editor.state.selection = Selection::shape(shape.map_or(id, |(shape, _)| shape));
            }
            is_done
        })
    }

    /// Puts a diagram with some texts on the slide. Each has its level in the outline, from 0.
    pub fn insert_diagram(&mut self, kind: LayoutKind, texts: &[(usize, &str)]) -> Option<u32> {
        self.insert_diagram_at(kind, texts, None)
    }

    /// The same in a place that is known; without one it goes into an empty placeholder or into the
    /// middle.
    pub fn insert_diagram_at(
        &mut self,
        kind: LayoutKind,
        texts: &[(usize, &str)],
        bounds: Option<EmuRect>,
    ) -> Option<u32> {
        let mut id = None;
        self.run("Insert SmartArt", None, |editor| {
            let place = match bounds {
                Some(_) => None,
                None => editor.free_placeholder(&[PlaceholderKind::Object, PlaceholderKind::Diagram]),
            };
            let bounds = bounds.or_else(|| place.and_then(|id| Some(editor.laid().shape(id)?.transform.bounds)));
            let (width, height) = editor.document().sheet_size(editor.view());
            let size = ((width * 2 / 3).min(9 * EMU_PER_INCH), (height * 3 / 4).min(6 * EMU_PER_INCH));
            let bounds = bounds.unwrap_or_else(|| editor.middle(size));
            id = editor.add_diagram(Diagram::create(kind, texts), bounds, place);
            editor.state.selection = id.map(Selection::shape).unwrap_or_default();
            id.is_some()
        });
        id
    }

    /// Adds the frame of a new diagram, in an empty placeholder when there is one.
    fn add_diagram(&mut self, diagram: Diagram, bounds: EmuRect, place: Option<u32>) -> Option<u32> {
        let frame = Shape::diagram_frame(Element::new(Ns::DGM, "relIds"), bounds);
        let id = self.change_sheet(|sheet| match place {
            Some(place) => {
                sheet.change_shape(place, |shape| shape.become_content(frame));
                place
            }
            None => sheet.add_shape(frame, "Diagram"),
        })?;
        self.put_diagram(id, diagram).then_some(id)
    }

    /// Lays a diagram out in its frame and writes its parts. Parts that other slides show too stay,
    /// and the frame gets its own.
    fn put_diagram(&mut self, id: u32, diagram: Diagram) -> bool {
        self.put_diagram_with(id, diagram, None)
    }

    /// `related` are the relationships of the data where they are others than before.
    fn put_diagram_with(&mut self, id: u32, mut diagram: Diagram, related: Option<Relationships>) -> bool {
        let sheet = self.sheet();
        let context = self.context_of(&sheet);
        let Some(shape) = sheet.shape(id) else { return false };
        let Some(frame) = shape.diagram().cloned() else { return false };
        let bounds = shape.transform().unwrap_or_default().bounds;
        let layout = self.renderer().lay_out_diagram(&diagram, bounds.width, bounds.height, &context);
        let drawn = drawing::write(&layout.shapes).to_part();

        let document = self.document();
        let known = PARTS.map(|name| frame.part(&sheet, name));
        let is_own = frame.diagram.is_some() || known[0].as_ref().is_some_and(|data| !self.is_shared(&sheet, data));
        let own = |uri: Option<String>| uri.filter(|uri| is_own && document.package().part(uri).is_some());
        let before = frame.read(document.package(), &sheet).filter(|_| is_own);
        let drawing = own(frame.drawing(&sheet, &diagram.data));
        let drawing = drawing.unwrap_or_else(|| document.package().free_uri(DRAWINGS, "xml"));
        let data = known[0].clone();
        let named = related.or_else(|| Some(document.package().rels(data.as_deref()?).clone())).unwrap_or_default();
        let mut uris: Vec<String> = Vec::new();
        for (uri, (stem, ..)) in known.into_iter().zip(FILES) {
            uris.push(own(uri).unwrap_or_else(|| document.package().free_uri(stem, "xml")));
        }
        // The pictures of the nodes are named in the data, and in the same way in the drawing.
        let mut pictures = [Relationships::default(), Relationships::default()];
        if let Some(data) = &data {
            for (relationships, uri) in pictures.iter_mut().zip([&uris[0], &drawing]) {
                for known in named.iter() {
                    let mut known = known.clone();
                    if !known.external {
                        known.target = relative_target(uri, &resolve_target(data, &known.target)).into();
                    }
                    relationships.insert(known);
                }
            }
        }
        let related = self.change_sheet(|sheet| {
            let parts = FILES.iter().zip(&uris).map(|((_, kind, _), uri)| sheet.relate(kind, uri));
            (parts.collect::<Vec<_>>(), sheet.relate(rel::DIAGRAM_PERSIST_LAYOUT, &drawing))
        });
        let Some((related, drawing_id)) = related else { return false };
        diagram.data.set_drawing_relationship(Some(&drawing_id));
        let [data_pictures, drawing_pictures] = pictures;
        let parts = &mut self.state.document;
        parts.add_part(&uris[0], FILES[0].2, diagram.data.write().to_part(), Some(data_pictures));
        // The definitions are large, and seldom others than before.
        let is_same = |is_same: &dyn Fn(&Diagram) -> bool| before.as_ref().is_some_and(|before| is_same(before));
        if !is_same(&|before| before.layout == diagram.layout) {
            parts.add_part(&uris[1], FILES[1].2, diagram.layout.element().to_part(), None);
        }
        if !is_same(&|before| before.style == diagram.style) {
            parts.add_part(&uris[2], FILES[2].2, diagram.style.element().to_part(), None);
        }
        if !is_same(&|before| before.colors == diagram.colors) {
            parts.add_part(&uris[3], FILES[3].2, diagram.colors.element().to_part(), None);
        }
        parts.add_part(&drawing, ct::DIAGRAM_PERSIST_LAYOUT, drawn, Some(drawing_pictures));

        let mut ids = Element::new(Ns::DGM, "relIds").with_declaration(Ns::DGM).with_declaration(Ns::R);
        for (name, id) in PARTS.iter().zip(related) {
            ids.set_attr(Ns::R, name, id);
        }
        let frame = DiagramFrame {
            shapes: shapes_of(layout.shapes, &diagram.data, &frame.shapes),
            ids: Arc::new(ids),
            images: Some(drawing.into()),
            diagram: Some(Arc::new(diagram)),
        };
        let source = uris.swap_remove(0);
        let changed = self.change_sheet(|sheet| {
            let mut frame = frame;
            links_to_sheet(&mut frame.shapes, sheet, &source, &named);
            sheet.change_shape(id, |shape| {
                let looks = frame.diagram.as_ref().map(|diagram| ground(&diagram.data)).unwrap_or_default();
                let properties = shape.properties_mut();
                (properties.fill, properties.line) = looks;
                shape.content = ShapeContent::Diagram(Arc::new(frame));
            })
        });
        changed.flatten().is_some()
    }

    fn is_shared(&self, sheet: &Sheet, data: &str) -> bool {
        let mut count = 0;
        sheet.visit(&mut |shape| {
            let own = shape.diagram().and_then(|frame| frame.part(sheet, PARTS[0]));
            count += usize::from(own.is_some_and(|own| own.eq_ignore_ascii_case(data)));
        });
        count > 1 || self.document().uses_of_part(data) > 1
    }

    /// Writes what a command did to the shapes of diagrams into the diagrams.
    pub(super) fn fold_diagrams(&mut self, before: &State) {
        let view = self.state.view;
        let mut views = self.document().changed_slides(&before.document);
        if !matches!(view, SheetRef::Slide(_)) {
            views.push(view);
        }
        for changed in views {
            if let Some(before) = before.document.sheet(changed) {
                self.state.view = changed;
                self.fold_sheet(&before);
            }
        }
        self.state.view = view;
    }

    fn fold_sheet(&mut self, before: &Sheet) {
        let sheet = self.sheet();
        if sheet.uri != before.uri {
            return;
        }
        let mut frames = Vec::new();
        sheet.visit(&mut |shape| {
            let (Some(new), Some(old)) = (shape.diagram(), before.shape(shape.id)) else { return };
            let Some(frame) = old.diagram() else { return };
            let size = |shape: &Shape| shape.transform().map(|place| (place.bounds.width, place.bounds.height));
            let is_known = match (&frame.diagram, &new.diagram) {
                (None, None) => true,
                (Some(old), Some(new)) => Arc::ptr_eq(old, new),
                _ => false,
            };
            let has_same_shapes = frame.shapes.len() == new.shapes.len()
                && frame.shapes.iter().zip(&new.shapes).all(|(old, new)| Arc::ptr_eq(old, new));
            let ground = |shape: &Shape| (shape.properties.fill.clone(), shape.properties.line.clone());
            let is_same = has_same_shapes && size(old) == size(shape) && ground(old) == ground(shape);
            if is_known && !is_same {
                frames.push((shape.id, Arc::clone(old), Arc::clone(shape)));
            }
        });
        for (id, old, new) in frames {
            self.fold_diagram(id, &old, &new);
        }
    }

    fn fold_diagram(&mut self, id: u32, old: &Shape, new: &Shape) {
        let (Some(before), Some(after)) = (old.diagram(), new.diagram()) else { return };
        let Some(diagram) = self.diagram_of(id) else { return };
        let sheet = self.sheet();
        let Some(data_uri) = after.part(&sheet, PARTS[0]) else { return };
        let context = self.context_of(&sheet);
        let package = self.document().package();
        let mut related = package.rels(&data_uri).clone();
        let mut changed = Diagram::clone(&diagram);
        if old.properties.fill != new.properties.fill {
            let fill = new.properties.fill.as_ref();
            changed.data.background = fill.map(|fill| Element::new(Ns::DGM, "bg").with_child(fill.write()));
        }
        if old.properties.line != new.properties.line {
            let line = new.properties.line.as_ref();
            let line = line.map(|line| Element::new(Ns::DGM, "whole").with_child(line.write("ln")));
            changed.data.whole = line.or_else(|| Some(Element::new(Ns::DGM, "whole")));
        }
        // Where the shapes have to be that get another size.
        let mut wanted = Vec::new();
        for shape in &after.shapes {
            let Some(old) = before.shapes.iter().find(|old| old.id == shape.id) else { continue };
            let Some(point) = shape.diagram_point().filter(|_| !Arc::ptr_eq(old, shape)) else { continue };
            if let (Some(from), Some(to)) = (old.transform(), shape.transform()) {
                if from != to && change_place(&mut changed, point, &from, &to) {
                    wanted.push((point.clone(), to));
                }
            }
            change_look(&mut changed, old, shape, &context, &mut |id| {
                // A picture that was given to the shape now is one of the slide.
                let images = before.images.as_deref();
                let of_part = images.and_then(|uri| Some((uri, package.rels(uri).get(id)?)));
                let of_sheet = sheet.relationships.get(id).filter(|known| {
                    let is_image = !known.external && known.rel_type == rel::IMAGE;
                    is_image && !old.has_relationship(id)
                });
                let of_sheet = of_sheet.map(|known| (&*sheet.uri, known));
                let (from, known) = of_sheet.or(of_part)?;
                Some(relate_like(&mut related, &data_uri, from, known))
            });
            if let Some(text) = shape.text.as_ref().filter(|text| old.text.as_ref() != Some(text)) {
                let empty = TextBody::default();
                change_text(&mut changed, point, old.text.as_deref().unwrap_or(&empty), text, &mut |id| {
                    let known = sheet.relationships.get(id)?;
                    Some(relate_like(&mut related, &data_uri, &sheet.uri, known))
                });
            }
        }
        for gone in &before.shapes {
            if after.shapes.iter().any(|shape| shape.id == gone.id) {
                continue;
            }
            let shown = shown_points(&diagram.data);
            let nodes = gone.diagram_point().and_then(|point| shown.get(&**point));
            if let Some(node) = nodes.into_iter().flatten().find(|point| point.is_node()) {
                changed.delete_node(&node.id);
            }
        }
        // A shape with another size can change the sizes and the places of all of them, so that it
        // takes some steps until it is where it was put.
        for _ in 0..STEPS {
            if wanted.is_empty() {
                break;
            }
            let bounds = new.transform().unwrap_or_default().bounds;
            let layout = self.renderer().lay_out_diagram(&changed, bounds.width, bounds.height, &context);
            wanted.retain(|(point, to)| {
                let found = layout.shapes.iter().find(|shape| shape.model_id == *point);
                let Some(from) = found.and_then(|shape| shape.properties.transform) else { return false };
                let (one, two) = (from.bounds, to.bounds);
                let off = [one.x - two.x, one.y - two.y, one.width - two.width, one.height - two.height];
                let is_off = off.iter().any(|off| off.abs() > CLOSE);
                if is_off {
                    change_place(&mut changed, point, &from, to);
                }
                is_off
            });
        }
        self.put_diagram_with(id, changed, Some(related));
    }

    /// Whether the selected node has a place for a picture.
    pub fn can_have_diagram_picture(&self) -> bool {
        self.diagram().zip(self.diagram_node()).is_some_and(|(diagram, node)| diagram.can_have_picture(&node))
    }

    /// Shows a picture in the place that the layout has for one of the selected node.
    pub fn set_diagram_picture(&mut self, data: &Arc<[u8]>) -> bool {
        let (Some(id), Some(node)) = (self.diagram_id(), self.diagram_node()) else { return false };
        let Some(diagram) = self.diagram_of(id) else { return false };
        let Some((content_type, extension)) = super::insert::image_type(data) else { return false };
        let mut changed = Diagram::clone(&diagram);
        if !changed.can_have_picture(&node) {
            return false;
        }
        self.run("Insert Picture", None, |editor| {
            let sheet = editor.sheet();
            let frame = sheet.shape(id).and_then(|shape| shape.diagram());
            let Some(data_uri) = frame.and_then(|frame| frame.part(&sheet, PARTS[0])) else { return false };
            let uri = editor.state.document.add_media(Arc::clone(data), extension, content_type);
            let mut related = editor.document().package().rels(&data_uri).clone();
            let picture = related.get_or_add(rel::IMAGE, &relative_target(&data_uri, &uri), false);
            changed.set_picture(&node, Some(&picture));
            editor.put_diagram_with(id, changed, Some(related))
        })
    }

    /// Adds a node next to the selected one, and selects it.
    pub fn add_diagram_node(&mut self, place: NodePlace) -> bool {
        let Some(frame) = self.diagram_id() else { return false };
        let node = self.diagram_node();
        let mut added = None;
        self.run("Add Shape", None, |editor| {
            let is_changed = editor.change_diagram("Add Shape", |diagram| {
                added = diagram.add_node(node.as_deref(), place, "");
                added.is_some()
            });
            let shape = added.as_ref().and_then(|added| editor.shape_of_node(frame, added));
            editor.state.selection = Selection::shape(shape.map_or(frame, |(shape, _)| shape));
            is_changed
        })
    }

    /// Adds a node with the same text behind the selected one, and selects it.
    pub(super) fn duplicate_diagram_node(&mut self) -> bool {
        let (Some(frame), Some(node)) = (self.diagram_id(), self.diagram_node()) else { return false };
        let mut added = None;
        self.run("Duplicate", None, |editor| {
            let is_changed = editor.change_diagram("Duplicate", |diagram| {
                let text = diagram.text(&node).cloned();
                added = diagram.add_node(Some(&node), NodePlace::After, "");
                if let (Some(added), Some(text)) = (&added, text) {
                    diagram.set_text_body(added, text);
                }
                added.is_some()
            });
            let shape = added.as_ref().and_then(|added| editor.shape_of_node(frame, added));
            editor.state.selection = Selection::shape(shape.map_or(frame, |(shape, _)| shape));
            is_changed
        })
    }

    /// Moves the selected node one level up or down in the outline, or before or behind another one
    /// of its level.
    fn move_node(&mut self, name: &'static str, change: impl FnOnce(&mut Diagram, &str) -> bool) -> bool {
        let (Some(frame), Some(node)) = (self.diagram_id(), self.diagram_node()) else { return false };
        let is_editing = self.selection().text.is_some();
        self.run(name, None, |editor| {
            let is_changed = editor.change_diagram(name, |diagram| change(diagram, &node));
            if is_changed {
                let shape = editor.shape_of_node(frame, &node);
                let mut selection = Selection::shape(shape.map_or(frame, |(shape, _)| shape));
                if let (true, Some((_, paragraph)), Some(text)) = (is_editing, shape, editor.state.selection.text) {
                    let mut text = text;
                    (text.focus.paragraph, text.anchor.paragraph) = (paragraph, paragraph);
                    selection.text = Some(text);
                }
                editor.state.selection = selection;
            }
            is_changed
        })
    }

    pub fn promote_diagram_node(&mut self) -> bool {
        self.move_node("Promote", |diagram, node| diagram.promote(node))
    }

    pub fn demote_diagram_node(&mut self) -> bool {
        self.move_node("Demote", |diagram, node| diagram.demote(node))
    }

    pub fn move_diagram_node(&mut self, is_down: bool) -> bool {
        let name = if is_down { "Move Down" } else { "Move Up" };
        self.move_node(name, |diagram, node| if is_down { diagram.move_down(node) } else { diagram.move_up(node) })
    }

    pub fn set_diagram_branch(&mut self, branch: HierarchyBranch) -> bool {
        let Some(node) = self.diagram_node() else { return false };
        self.change_diagram("Organization Chart Layout", |diagram| diagram.set_branch_layout(&node, branch))
    }

    /// Takes back what was changed of the shapes of the diagram, but not its text.
    pub fn reset_diagram(&mut self) -> bool {
        self.change_diagram("Reset Graphic", |diagram| {
            diagram.reset_shapes();
            true
        })
    }

    /// Replaces the diagram by a text box with its outline.
    pub fn diagram_to_text(&mut self) -> bool {
        let (Some(id), Some(outline)) = (self.diagram_id(), self.diagram_outline()) else { return false };
        let sheet = self.sheet();
        let Some(frame) = sheet.shape(id).cloned() else { return false };
        let diagram = self.diagram_of(id);
        let paragraphs = outline.iter().flat_map(|entry| {
            let text = diagram.as_ref().and_then(|diagram| diagram.text(&entry.id)).cloned().unwrap_or_default();
            text.paragraphs.into_iter().map(|paragraph| {
                let mut paragraph = Paragraph::clone(&paragraph);
                let level = (entry.level > 0).then_some(entry.level.min(8) as u8);
                paragraph.properties = Arc::new(ParagraphProperties { level, ..ParagraphProperties::default() });
                Arc::new(paragraph)
            })
        });
        let mut text = TextBody { paragraphs: paragraphs.collect(), ..TextBody::default() };
        if text.paragraphs.is_empty() {
            text = TextBody::new("");
        }
        self.run("Convert to Text", None, |editor| {
            let changed = editor.change_sheet(|sheet| {
                sheet.change_shape(id, |shape| {
                    let mut content = match &frame.placeholder {
                        Some(place) => Shape::placeholder(place.clone(), text),
                        None => {
                            give_bullets(&mut text);
                            Shape::text_box(text, frame.transform().unwrap_or_default().bounds)
                        }
                    };
                    (content.id, content.name) = (frame.id, frame.name.clone());
                    *shape = content;
                })
            });
            editor.state.selection = Selection::shape(id);
            changed.flatten().is_some()
        })
    }

    /// Replaces the diagram by a group of its shapes.
    pub fn diagram_to_shapes(&mut self) -> bool {
        let Some(id) = self.diagram_id() else { return false };
        let sheet = self.sheet();
        let Some(frame) = sheet.shape(id).cloned() else { return false };
        let Some(images) = frame.diagram().map(|frame| frame.images.clone()) else { return false };
        let bounds = frame.transform().unwrap_or_default().bounds;
        self.run("Convert to Shapes", None, |editor| {
            let package = Arc::new(editor.document().package().clone());
            let changed = editor.change_sheet(|sheet| {
                let mut free = sheet.free_id();
                let mut members = Vec::new();
                for shape in frame.parts().iter().filter(|shape| !shape.is_hidden) {
                    let mut shape = shape.out_of_diagram();
                    if let Some(mut place) = shape.transform() {
                        (place.bounds.x, place.bounds.y) = (place.bounds.x + bounds.x, place.bounds.y + bounds.y);
                        shape.set_transform(Some(place));
                    }
                    take_pictures(&mut shape, &package, images.as_deref(), sheet);
                    (shape.id, free) = (free, free + 1);
                    shape.name = format!("Freeform {}", shape.id - 1).as_str().into();
                    members.push(Arc::new(shape));
                }
                let mut group = Shape::group(members, bounds);
                (group.id, group.name) = (id, frame.name.clone());
                sheet.change_shape(id, |shape| *shape = group).is_some()
            });
            editor.state.selection = Selection::shape(id);
            changed.unwrap_or(false)
        })
    }

    /// Makes a diagram of the text of the selected shape, with a node for each paragraph.
    pub fn text_to_diagram(&mut self, kind: LayoutKind) -> Option<u32> {
        let id = self.selection().single()?;
        let sheet = self.sheet();
        let shape = sheet.shape(id).filter(|shape| shape.can_have_text() && shape.diagram_point().is_none())?;
        let text = shape.text.as_ref().filter(|text| !text.is_empty())?;
        let bounds = self.laid().shape(id)?.transform.bounds;
        let lines: Vec<(usize, String)> = text
            .paragraphs
            .iter()
            .filter(|paragraph| !paragraph.is_empty())
            .map(|paragraph| (usize::from(paragraph.properties.level.unwrap_or(0)), paragraph.text()))
            .collect();
        let lines: Vec<(usize, &str)> = lines.iter().map(|(level, text)| (*level, text.as_str())).collect();
        let mut diagram = Diagram::create(kind, &lines);
        // The looks of the characters come along, but not their sizes.
        let nodes: Vec<SmallStr> = diagram.outline().into_iter().map(|entry| entry.id).collect();
        for (node, paragraph) in nodes.iter().zip(text.paragraphs.iter().filter(|paragraph| !paragraph.is_empty())) {
            let mut own = Paragraph::clone(paragraph);
            own.properties = Arc::default();
            for run in &mut own.runs {
                if run.properties.size.is_some() {
                    Arc::make_mut(&mut run.properties).size = None;
                }
            }
            diagram.set_text_body(node, TextBody { paragraphs: vec![Arc::new(own)], ..TextBody::default() });
        }
        let is_placeholder = shape.placeholder.as_ref().is_some_and(|place| place.kind != PlaceholderKind::Title);
        let mut added = None;
        self.run("Convert to SmartArt", None, |editor| {
            if !is_placeholder {
                editor.change_sheet(|sheet| sheet.shapes.retain(|shape| shape.id != id));
            }
            added = editor.add_diagram(diagram, bounds, is_placeholder.then_some(id));
            editor.state.selection = added.map(Selection::shape).unwrap_or_default();
            added.is_some()
        });
        added
    }

    /// Lays out the diagrams of a sheet that have no shapes yet: another program did not save them.
    pub(super) fn complete_diagrams(&mut self) {
        let sheet = self.sheet();
        let mut missing = Vec::new();
        sheet.visit(&mut |shape| {
            if shape.diagram().is_some_and(|frame| frame.shapes.is_empty()) {
                missing.push(shape.id);
            }
        });
        let version = self.state.version;
        for id in missing {
            if let Some(diagram) = self.diagram_of(id) {
                self.put_diagram(id, Diagram::clone(&diagram));
            }
        }
        // That is not a change of the document.
        self.state.version = version;
    }

    /// Lays out the diagrams of all slides again, after all slides got another size.
    pub(super) fn refit_diagrams(&mut self) {
        let view = self.state.view;
        for index in 0..self.document().slide_count() {
            self.state.view = SheetRef::Slide(index);
            let sheet = self.sheet();
            let mut all = Vec::new();
            sheet.visit(&mut |shape| all.extend(shape.diagram().map(|_| shape.id)));
            for id in all {
                if let Some(diagram) = self.diagram_of(id) {
                    self.put_diagram(id, Diagram::clone(&diagram));
                }
            }
        }
        self.state.view = view;
    }
}

#[cfg(test)]
pub(super) fn data_of(editor: &Editor, id: u32) -> Option<ferroui_openxml_diagram::model::DataModel> {
    Some(editor.diagram_of(id)?.data.clone())
}
