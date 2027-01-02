//! Shapes on slides: text boxes and other shapes, pictures, connectors, groups, and the frames of
//! tables, charts and diagrams.

use super::diagram::{point_attribute, DiagramFrame};
use super::equation::Equations;
use super::placeholder::Placeholder;
use super::zoom::{Summary, Zoom};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::picture::{Blip, PictureFill};
use ferroui_drawingml::properties::{Geometry, ShapeProperties, ShapeStyle};
use ferroui_drawingml::table::Table;
use ferroui_drawingml::text::{Hyperlink, TextBody};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_drawingml::xml::{set_child, ElementExt};
use ferroui_openxml::{compatibility, Element, Ns, SmallStr};
use std::sync::Arc;

const TABLE: &str = "http://schemas.openxmlformats.org/drawingml/2006/table";
const CHART: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const EXTENDED_CHART: &str = "http://schemas.microsoft.com/office/drawing/2014/chartex";
const DIAGRAM: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
/// The extension that marks a shape as one that only looks nice.
const DECORATIVE: &str = "{C183D7F6-B498-43B3-948B-1728B52AA6E4}";
const OBJECT: &str = "http://schemas.openxmlformats.org/presentationml/2006/ole";

/// What a shape has beside its outline and its text.
#[derive(Clone, Debug, PartialEq)]
pub enum ShapeContent {
    /// `p:sp`.
    Shape,
    /// `p:cxnSp`.
    Connector,
    /// `p:pic`.
    Picture(Arc<PictureFill>),
    /// `p:grpSp`, with its shapes from the back to the front.
    Group(Vec<Arc<Shape>>),
    Table(Arc<Table>),
    /// The relationship of a chart part. The `cx` charts of newer versions are extended ones.
    Chart {
        relationship: SmallStr,
        is_extended: bool,
        element: Arc<Element>,
    },
    /// SmartArt.
    Diagram(Arc<DiagramFrame>),
    /// An embedded document, and the picture that is shown for it.
    Object {
        element: Arc<Element>,
        picture: Option<Arc<Shape>>,
    },
    /// Any other graphic of a frame, by its URI.
    Graphic {
        uri: SmallStr,
        element: Arc<Element>,
    },
    /// An element that is kept as it is, such as `p:contentPart`.
    Other(Arc<Element>),
}

/// A shape that was saved in more than one form (`mc:AlternateContent`).
#[derive(Debug, PartialEq)]
pub(super) struct Alternate {
    pub(super) element: Element,
    /// The transform in the file, to see whether the other forms have to be moved.
    transform: Option<Transform2D>,
    /// Whether the form that is shown here is the choice, and not the fallback.
    is_choice: bool,
}

/// What a shape forbids (`a:spLocks` and its like).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeLock {
    Group,
    Select,
    Rotate,
    ChangeAspect,
    Move,
    Resize,
    EditPoints,
    AdjustHandles,
    ChangeShapeType,
    TextEdit,
    Crop,
    Ungroup,
}

impl ShapeLock {
    fn attribute(self) -> &'static str {
        match self {
            ShapeLock::Group => "noGrp",
            ShapeLock::Select => "noSelect",
            ShapeLock::Rotate => "noRot",
            ShapeLock::ChangeAspect => "noChangeAspect",
            ShapeLock::Move => "noMove",
            ShapeLock::Resize => "noResize",
            ShapeLock::EditPoints => "noEditPoints",
            ShapeLock::AdjustHandles => "noAdjustHandles",
            ShapeLock::ChangeShapeType => "noChangeShapeType",
            ShapeLock::TextEdit => "noTextEdit",
            ShapeLock::Crop => "noCrop",
            ShapeLock::Ungroup => "noUngrp",
        }
    }
}

/// An end of a connector at a connection site of another shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Connection {
    pub shape: u32,
    pub site: u32,
}

/// What is cut off a sound or a video at its start and its end, and how long it takes to fade in and
/// out. All of it is in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MediaCut {
    pub start: f64,
    pub end: f64,
    pub fade_in: f64,
    pub fade_out: f64,
}

impl MediaCut {
    /// How loud it is at a time of the file, from 0 to 1: it becomes louder at its start and less loud
    /// at its end when it is to fade. `duration` is the length of the file, once it is known.
    pub fn volume_at(&self, time: f64, duration: Option<f64>) -> f64 {
        let part = |since: f64, fade: f64| if fade > 0.0 { (since / fade).clamp(0.0, 1.0) } else { 1.0 };
        let left = duration.map(|duration| (duration - self.end.max(0.0)).max(self.start) - time);
        part(time - self.start, self.fade_in) * left.map_or(1.0, |left| part(left, self.fade_out))
    }
}

/// A named place in a sound or a video, which effects can wait for.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaBookmark {
    /// Unique in its sound or video.
    pub name: String,
    /// In milliseconds from the start of the file, whatever is cut off.
    pub time: f64,
}

/// A sound or a video of a shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub is_video: bool,
    /// The relationship of the file, which can be a link.
    pub link: Option<SmallStr>,
    /// The relationship of the embedded file.
    pub embedded: Option<SmallStr>,
    pub cut: MediaCut,
    /// In the order of their times.
    pub bookmarks: Vec<MediaBookmark>,
}

impl Media {
    /// The part with its file, when it is in the presentation.
    pub fn part(&self, sheet: &super::Sheet) -> Option<String> {
        [&self.embedded, &self.link].into_iter().flatten().find_map(|id| sheet.resolve(id))
    }
}

/// The children of `p:nvPr` that are set here.
const APPLICATION_ORDER: [&str; 5] = ["ph", "audioFile", "videoFile", "custDataLst", "extLst"];
/// The children of the element with the embedded file of a sound or a video.
const MEDIA_ORDER: [&str; 4] = ["trim", "fade", "bmkLst", "extLst"];

/// A time of a sound or a video as it is saved.
fn media_time(time: f64) -> String {
    ((time.max(0.0) * 10.0).round() / 10.0).to_string()
}

/// The extension with the embedded file of a sound or a video.
const EMBEDDED_MEDIA: &str = "{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}";

/// A shape with everything it says itself. What it does not say, it takes from the layout and the
/// master of its slide (see [`SheetContext`](super::SheetContext)).
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// Unique on its slide.
    pub id: u32,
    pub name: SmallStr,
    /// The alternative text and its title.
    pub description: Option<SmallStr>,
    pub title: Option<SmallStr>,
    pub is_hidden: bool,
    pub click: Option<Hyperlink>,
    pub hover: Option<Hyperlink>,
    pub placeholder: Option<Placeholder>,
    /// The transform of a frame is here as well.
    pub properties: Arc<ShapeProperties>,
    pub style: Option<Arc<ShapeStyle>>,
    pub text: Option<Arc<TextBody>>,
    /// Where the text is, when it is not where the outline has it: in the drawings of SmartArt.
    pub text_transform: Option<Transform2D>,
    pub content: ShapeContent,
    /// Where the picture leads in a show, when it is a zoom.
    pub zoom: Option<Arc<Zoom>>,
    /// Whether the shape shows the background of the slide instead of a fill.
    pub uses_background: bool,
    /// The extensions of `cNvPr`.
    identity_extensions: Option<Arc<Element>>,
    /// `cNvSpPr` and its like: the locks, and the connections of a connector.
    drawing: Arc<Element>,
    /// `nvPr`, without the placeholder.
    application: Arc<Element>,
    /// The properties of a group that are not in [`ShapeProperties`], the attributes of the shape.
    attributes: Vec<(Ns, SmallStr, SmallStr)>,
    extensions: Option<Arc<Element>>,
    pub(super) alternate: Option<Arc<Alternate>>,
    /// What the file has for readers that do not know equations.
    pub(super) equations: Option<Arc<Equations>>,
    /// The pictures of a group that is a summary of the presentation.
    pub(super) summary: Option<Arc<Summary>>,
}

fn p(local: &str) -> Element {
    Element::new(Ns::P, local)
}

fn text_of(element: &Element, name: &str) -> Option<SmallStr> {
    element.attr(name).filter(|text| !text.is_empty()).map(SmallStr::new)
}

impl Shape {
    fn empty(content: ShapeContent, drawing: &str) -> Self {
        Self {
            id: 0,
            name: SmallStr::default(),
            description: None,
            title: None,
            is_hidden: false,
            click: None,
            hover: None,
            placeholder: None,
            properties: Arc::default(),
            style: None,
            text: None,
            text_transform: None,
            content,
            zoom: None,
            uses_background: false,
            identity_extensions: None,
            drawing: Arc::new(p(drawing)),
            application: Arc::new(p("nvPr")),
            attributes: Vec::new(),
            extensions: None,
            alternate: None,
            equations: None,
            summary: None,
        }
    }

    /// A shape with an outline at a place. It has no style and no text yet.
    pub fn new(geometry: Geometry, bounds: EmuRect) -> Self {
        let mut shape = Self::empty(ShapeContent::Shape, "cNvSpPr");
        shape.properties = Arc::new(ShapeProperties {
            transform: Some(Transform2D::new(bounds)),
            geometry: Some(geometry),
            ..ShapeProperties::default()
        });
        shape
    }

    /// A box for text.
    pub fn text_box(text: TextBody, bounds: EmuRect) -> Self {
        let mut shape = Self::new(Geometry::rectangle(), bounds);
        Arc::make_mut(&mut shape.properties).fill = Some(Fill::None);
        Arc::make_mut(&mut shape.drawing).put_flag("txBox", Some(true));
        shape.text = Some(Arc::new(text));
        shape
    }

    /// A placeholder. Without bounds it is where the layout has it.
    pub fn placeholder(placeholder: Placeholder, text: TextBody) -> Self {
        let mut shape = Self::empty(ShapeContent::Shape, "cNvSpPr");
        shape.placeholder = Some(placeholder);
        shape.text = Some(Arc::new(text));
        shape.set_lock(ShapeLock::Group, true);
        shape
    }

    pub fn picture(blip: Blip, bounds: EmuRect) -> Self {
        let fill = PictureFill::stretched(blip);
        let mut shape =
            Self { content: ShapeContent::Picture(Arc::new(fill)), ..Self::new(Geometry::rectangle(), bounds) };
        shape.drawing = Arc::new(p("cNvPicPr"));
        shape.set_lock(ShapeLock::ChangeAspect, true);
        shape
    }

    pub fn connector(geometry: Geometry, transform: Transform2D) -> Self {
        let mut shape = Self { content: ShapeContent::Connector, ..Self::new(geometry, transform.bounds) };
        shape.drawing = Arc::new(p("cNvCxnSpPr"));
        Arc::make_mut(&mut shape.properties).transform = Some(transform);
        shape
    }

    /// A group around shapes, whose coordinates stay those of the slide.
    pub fn group(shapes: Vec<Arc<Shape>>, bounds: EmuRect) -> Self {
        let mut shape = Self::empty(ShapeContent::Group(shapes), "cNvGrpSpPr");
        let transform = Transform2D { children: Some(bounds), ..Transform2D::new(bounds) };
        shape.properties = Arc::new(ShapeProperties { transform: Some(transform), ..ShapeProperties::default() });
        shape
    }

    pub fn table(table: Table, x: i64, y: i64) -> Self {
        let bounds = EmuRect::new(x, y, table.width(), table.height());
        let mut shape = Self::empty(ShapeContent::Table(Arc::new(table)), "cNvGraphicFramePr");
        shape.set_lock(ShapeLock::Group, true);
        shape.set_transform(Some(Transform2D::new(bounds)));
        shape
    }

    /// A frame for the chart part of a relationship. `requirement` is what
    /// [`chart_requirement`](compatibility::chart_requirement) says of its markup.
    pub fn chart(relationship: &str, requirement: Option<Ns>, bounds: EmuRect) -> Self {
        let content = ShapeContent::Chart {
            relationship: SmallStr::default(),
            is_extended: false,
            element: Arc::new(Element::new(Ns::C, "chart")),
        };
        let mut shape = Self::empty(content, "cNvGraphicFramePr");
        shape.set_lock(ShapeLock::Group, true);
        shape.set_transform(Some(Transform2D::new(bounds)));
        shape.set_chart(relationship, requirement);
        shape
    }

    /// A frame for an object of another program, which `set_object` fills.
    pub(crate) fn object_frame() -> Self {
        let content = ShapeContent::Object { element: Arc::default(), picture: None };
        let mut shape = Self::empty(content, "cNvGraphicFramePr");
        shape.set_lock(ShapeLock::Group, true);
        shape.set_lock(ShapeLock::ChangeAspect, true);
        shape
    }

    /// Makes an empty placeholder the one of something else, such as a table or a chart.
    pub(crate) fn become_content(&mut self, mut content: Shape) {
        (content.id, content.name) = (self.id, self.name.clone());
        content.placeholder = self.placeholder.take();
        *self = content;
    }

    /// Shows the chart of a relationship. The element is a new one also where the relationship is the
    /// same, which tells that the part was changed. A chart of a kind that came with Office 2016 requires
    /// a program that knows it, and others show a note in its place.
    pub(crate) fn set_chart(&mut self, relationship: &str, requirement: Option<Ns>) {
        let transform = self.properties.transform;
        let ShapeContent::Chart { relationship: known, element, is_extended } = &mut self.content else { return };
        *known = SmallStr::new(relationship);
        *is_extended = requirement.is_some();
        let kind = if *is_extended { Ns::CX } else { Ns::C };
        let mut chart = if element.ns == kind { Element::clone(element) } else { Element::new(kind, "chart") };
        chart.set_attr(Ns::R, "id", relationship);
        *element = Arc::new(chart);
        // A picture of the chart as it was before would be a wrong one.
        self.alternate = requirement.map(|requirement| {
            let place = Element::new(Ns::P, "graphicFrame");
            let element = compatibility::alternate(requirement, place, Some(chart_note(transform)));
            Arc::new(Alternate { element, transform, is_choice: true })
        });
    }

    /// Reads a child of `p:spTree`. `None` for an element that is no shape.
    pub fn read(element: &Element) -> Option<Self> {
        if element.is(Ns::MC, "AlternateContent") {
            if let Some(mut shape) = Equations::choice(element).and_then(|form| form.elements().find_map(Self::read)) {
                shape.equations = Equations::of(&shape, element).map(Arc::new);
                return Some(shape);
            }
            if let Some(mut shape) = compatibility::select(element, compatibility::is_chart_requirement)
                .filter(|form| form.local == "Choice")
                .and_then(|form| form.elements().find_map(Self::read))
                .filter(|shape| matches!(shape.content, ShapeContent::Chart { .. }))
            {
                let transform = shape.properties.transform;
                shape.alternate = Some(Arc::new(Alternate { element: element.clone(), transform, is_choice: true }));
                return Some(shape);
            }
            // The forms of a shape that need a newer reader come first. What they have more is not
            // understood here, and the fallback looks right.
            let fallback = compatibility::fallback(element).and_then(|content| content.elements().find_map(Self::read));
            let mut shape = fallback.or_else(|| element.elements().flat_map(Element::elements).find_map(Self::read))?;
            let transform = shape.properties.transform;
            shape.alternate = Some(Arc::new(Alternate { element: element.clone(), transform, is_choice: false }));
            shape.read_zooms(element);
            return Some(shape);
        }
        let (content, non_visual) = match &*element.local {
            "sp" => (ShapeContent::Shape, "nvSpPr"),
            "cxnSp" => (ShapeContent::Connector, "nvCxnSpPr"),
            "pic" => {
                let fill = element.child_local("blipFill").map(PictureFill::read);
                let fill = fill.unwrap_or_else(|| PictureFill::stretched(Blip::default()));
                (ShapeContent::Picture(Arc::new(fill)), "nvPicPr")
            }
            "grpSp" | "spTree" => (ShapeContent::Group(Self::read_all(element)), "nvGrpSpPr"),
            "graphicFrame" => (read_graphic(element), "nvGraphicFramePr"),
            "contentPart" => (ShapeContent::Other(Arc::new(element.clone())), "nvContentPartPr"),
            _ => return None,
        };
        let mut shape = Self::empty(content, "cNvSpPr");
        for child in element.child_local(non_visual).into_iter().flat_map(Element::elements) {
            match &*child.local {
                "cNvPr" => {
                    shape.id = child.attr("id").and_then(|id| id.trim().parse().ok()).unwrap_or(0);
                    shape.name = SmallStr::new(child.attr("name").unwrap_or_default());
                    shape.description = text_of(child, "descr");
                    shape.title = text_of(child, "title");
                    shape.is_hidden = child.flag("hidden").unwrap_or(false);
                    shape.click = child.child_local("hlinkClick").map(Hyperlink::read);
                    shape.hover = child.child_local("hlinkHover").map(Hyperlink::read);
                    shape.identity_extensions = child.extensions();
                }
                "nvPr" => {
                    shape.placeholder = child.child_local("ph").map(Placeholder::read);
                    let mut rest = child.clone();
                    set_child(&mut rest, &[], &["ph"], None);
                    shape.application = Arc::new(rest);
                }
                _ => shape.drawing = Arc::new(child.clone()),
            }
        }
        let properties = element.elements().find(|child| matches!(&*child.local, "spPr" | "grpSpPr"));
        shape.properties = Arc::new(properties.map(ShapeProperties::read).unwrap_or_default());
        // A frame has its transform where the properties of a shape are.
        if let Some(transform) = element.child_local("xfrm") {
            Arc::make_mut(&mut shape.properties).transform = Some(Transform2D::read(transform));
        }
        shape.style = element.child_local("style").map(|style| Arc::new(ShapeStyle::read(style)));
        shape.text = element.child_local("txBody").map(|text| Arc::new(TextBody::read(text)));
        shape.text_transform = element.child_local("txXfrm").map(Transform2D::read);
        shape.extensions = element.extensions();
        shape.uses_background = element.flag("useBgFill").unwrap_or(false);
        let attributes = element.attributes.iter().filter(|attribute| attribute.local != "useBgFill");
        shape.attributes =
            attributes.map(|attribute| (attribute.ns, attribute.local.clone(), attribute.value.clone())).collect();
        Some(shape)
    }

    /// A frame for the diagram of some relationships (`dgm:relIds`).
    pub(crate) fn diagram_frame(ids: Element, bounds: EmuRect) -> Self {
        let content = ShapeContent::Diagram(Arc::new(DiagramFrame::new(ids)));
        let mut shape = Self::empty(content, "cNvGraphicFramePr");
        shape.set_transform(Some(Transform2D::new(bounds)));
        shape
    }

    /// A shape that the layout of a diagram made for a point.
    pub(super) fn of_diagram(content: ShapeContent, id: u32, point: &str) -> Self {
        let drawing = if matches!(content, ShapeContent::Group(_)) { "cNvGrpSpPr" } else { "cNvSpPr" };
        Self { id, attributes: vec![point_attribute(point)], ..Self::empty(content, drawing) }
    }

    /// The shape of a diagram as one of a sheet: with its own sizes of the text, and without the point.
    pub(crate) fn out_of_diagram(&self) -> Self {
        let mut shape = self.clone();
        let (ns, name, _) = point_attribute("");
        shape.attributes.retain(|known| (&known.0, &known.1) != (&ns, &name));
        if let Some(text) = shape.text.as_mut().filter(|text| !text.is_empty()) {
            let text = Arc::make_mut(text);
            let styles = Arc::clone(&text.list_style);
            for paragraph in &mut text.paragraphs {
                let level = usize::from(paragraph.properties.level.unwrap_or(0)).min(8);
                let size = styles.levels[level].as_ref().and_then(|level| level.characters.as_ref()?.size);
                for run in &mut Arc::make_mut(paragraph).runs {
                    let run = Arc::make_mut(&mut run.properties);
                    run.size = run.size.or(size);
                }
            }
        } else {
            shape.text = None;
        }
        shape.text_transform = None;
        shape
    }

    /// Whether the fill of the shape names a relationship.
    pub(crate) fn has_relationship(&self, id: &str) -> bool {
        let mut found = false;
        if let Some(fill) = &self.properties.fill {
            fill.write().visit(&mut |element| {
                found |= element.attributes.iter().any(|attribute| attribute.ns == Ns::R && attribute.value == id);
            });
        }
        found
    }

    /// The point of SmartArt that the shape stands for, when it is a shape of a diagram.
    pub fn diagram_point(&self) -> Option<&SmallStr> {
        self.attributes.iter().find(|(_, name, _)| name == "modelId").map(|(.., value)| value)
    }

    /// The shapes among the children of a group or of `p:spTree`.
    pub fn read_all(element: &Element) -> Vec<Arc<Shape>> {
        element.elements().filter_map(Self::read).map(Arc::new).collect()
    }

    pub fn write(&self) -> Element {
        if let Some(zooms) = self.write_zooms() {
            return zooms;
        }
        let element = self.write_plain();
        if self.has_equation() {
            return self.write_equations(element);
        }
        match &self.alternate {
            Some(alternate) if self.summary.is_none() => self.write_alternate(alternate, element),
            // The pictures of what was a summary lead to their sections by themselves.
            _ => element,
        }
    }

    /// All forms of the shape, with its element as it is now as the one that is shown here.
    pub(super) fn write_alternate(&self, alternate: &Alternate, element: Element) -> Element {
        let mut written = alternate.element.clone();
        let has_fallback = compatibility::fallback(&written).is_some_and(|content| content.elements().next().is_some());
        let transform = self.properties.transform;
        let mut is_replaced = false;
        for branch in written.elements_mut() {
            let is_shown = !is_replaced && (alternate.is_choice || branch.local == "Fallback" || !has_fallback);
            if is_shown {
                branch.children.clear();
                branch.push(element.clone());
                is_replaced = true;
            } else {
                branch.elements_mut().for_each(|other| self.move_other_form(other, alternate.transform, transform));
            }
        }
        written
    }

    /// Gives another form of the same shape the name and the place of this one.
    pub(super) fn move_other_form(&self, element: &mut Element, from: Option<Transform2D>, to: Option<Transform2D>) {
        for child in element.elements_mut() {
            if child.local.starts_with("nv") {
                if let Some(identity) = child.elements_mut().find(|child| child.local == "cNvPr") {
                    identity.put("id", Some(self.id));
                    identity.put("name", Some(&self.name));
                }
            }
            let (Some(to), true) = (to, from != to) else { continue };
            if child.local == "xfrm" {
                *child = to.write(child.ns);
            } else if matches!(&*child.local, "spPr" | "grpSpPr") {
                ferroui_drawingml::properties::edit::set_transform(child, Some(&to));
            }
        }
    }

    pub(super) fn write_plain(&self) -> Element {
        let (local, non_visual) = match &self.content {
            ShapeContent::Shape => ("sp", "nvSpPr"),
            ShapeContent::Connector => ("cxnSp", "nvCxnSpPr"),
            ShapeContent::Picture(_) => ("pic", "nvPicPr"),
            ShapeContent::Group(_) => ("grpSp", "nvGrpSpPr"),
            ShapeContent::Other(element) => return Element::clone(element),
            _ => ("graphicFrame", "nvGraphicFramePr"),
        };
        let mut element = p(local);
        element.put_flag("useBgFill", self.uses_background.then_some(true));
        for (ns, name, value) in &self.attributes {
            element.set_attr(*ns, name, value.clone());
        }
        element.push(self.write_non_visual(non_visual));
        match &self.content {
            ShapeContent::Shape | ShapeContent::Connector => {
                element.push(self.properties.write(Ns::P, "spPr"));
                element.push_some(self.style.as_ref().map(|style| style.write(Ns::P)));
                element.push_some(self.text.as_ref().map(|text| text.write(Ns::P, "txBody")));
            }
            ShapeContent::Picture(fill) => {
                element.push(fill.write(Ns::P));
                element.push(self.properties.write(Ns::P, "spPr"));
                element.push_some(self.style.as_ref().map(|style| style.write(Ns::P)));
            }
            ShapeContent::Group(shapes) => {
                element.push(self.properties.write(Ns::P, "grpSpPr"));
                shapes.iter().for_each(|shape| element.push(shape.write()));
            }
            ShapeContent::Table(table) => element.push(self.write_graphic(TABLE, table.write())),
            ShapeContent::Chart { is_extended, element: chart, .. } => {
                let uri = if *is_extended { EXTENDED_CHART } else { CHART };
                element.push(self.write_graphic(uri, Element::clone(chart)));
            }
            ShapeContent::Diagram(frame) => {
                element.push(self.write_graphic(DIAGRAM, Element::clone(&frame.ids)));
            }
            ShapeContent::Object { element: object, .. } => {
                element.push(self.write_graphic(OBJECT, Element::clone(object)));
            }
            ShapeContent::Graphic { uri, element: graphic } => {
                element.push(self.write_graphic(uri, Element::clone(graphic)));
            }
            ShapeContent::Other(_) => {}
        }
        if local == "graphicFrame" {
            let transform = self.properties.transform.unwrap_or_default().write(Ns::P);
            let index = element.children.len() - 1;
            element.children.insert(index, ferroui_openxml::xml::Node::Element(transform));
        }
        element.push_some(self.extensions.as_deref().cloned());
        element
    }

    fn write_graphic(&self, uri: &str, content: Element) -> Element {
        let data = Element::new(Ns::A, "graphicData").with_attr("uri", uri).with_child(content);
        Element::new(Ns::A, "graphic").with_child(data)
    }

    fn write_non_visual(&self, local: &str) -> Element {
        let mut identity = p("cNvPr").with_attr("id", self.id.to_string()).with_attr("name", self.name.clone());
        identity.put("descr", self.description.as_ref());
        identity.put_flag("hidden", self.is_hidden.then_some(true));
        identity.put("title", self.title.as_ref());
        identity.push_some(self.click.as_ref().map(|link| link.write("hlinkClick")));
        identity.push_some(self.hover.as_ref().map(|link| link.write("hlinkHover")));
        identity.push_some(self.identity_extensions.as_deref().cloned());
        let mut application = Element::clone(&self.application);
        set_child(&mut application, &["ph"], &["ph"], self.placeholder.as_ref().map(Placeholder::write));
        p(local).with_child(identity).with_child(Element::clone(&self.drawing)).with_child(application)
    }

    pub fn transform(&self) -> Option<Transform2D> {
        self.properties.transform
    }

    pub fn set_transform(&mut self, transform: Option<Transform2D>) {
        Arc::make_mut(&mut self.properties).transform = transform;
    }

    pub fn properties_mut(&mut self) -> &mut ShapeProperties {
        Arc::make_mut(&mut self.properties)
    }

    /// The text, which a shape that has none yet gets.
    pub fn text_mut(&mut self) -> &mut TextBody {
        Arc::make_mut(self.text.get_or_insert_with(|| Arc::new(TextBody::new(""))))
    }

    /// The shapes of a group.
    pub fn children(&self) -> &[Arc<Shape>] {
        match &self.content {
            ShapeContent::Group(shapes) => shapes,
            _ => &[],
        }
    }

    pub fn children_mut(&mut self) -> Option<&mut Vec<Arc<Shape>>> {
        match &mut self.content {
            ShapeContent::Group(shapes) => Some(shapes),
            _ => None,
        }
    }

    /// The shapes in this one: those of a group, or those that the layout of a diagram makes.
    pub fn parts(&self) -> &[Arc<Shape>] {
        match &self.content {
            ShapeContent::Diagram(frame) => &frame.shapes,
            _ => self.children(),
        }
    }

    pub fn parts_mut(&mut self) -> Option<&mut Vec<Arc<Shape>>> {
        match &mut self.content {
            ShapeContent::Diagram(frame) => Some(&mut Arc::make_mut(frame).shapes),
            ShapeContent::Group(shapes) => Some(shapes),
            _ => None,
        }
    }

    pub fn is_group(&self) -> bool {
        matches!(self.content, ShapeContent::Group(_))
    }

    pub(super) fn identity_extensions(&self) -> Option<&Element> {
        self.identity_extensions.as_deref()
    }

    /// Whether the shape was made as a box for text, which grows with it.
    pub fn is_text_box(&self) -> bool {
        self.drawing.flag("txBox").unwrap_or(false)
    }

    /// Whether the shape can have text.
    pub fn can_have_text(&self) -> bool {
        matches!(self.content, ShapeContent::Shape)
    }

    /// Whether the shape is only there to look nice, so that nobody has to be told about it.
    pub fn is_decorative(&self) -> bool {
        let extensions = self.identity_extensions.as_deref();
        let mark = extensions.and_then(|list| ferroui_drawingml::xml::extension(list, DECORATIVE));
        mark.and_then(|mark| mark.flag("val")).unwrap_or(false)
    }

    pub fn set_decorative(&mut self, is_decorative: bool) {
        let mut list = self.identity_extensions.as_deref().cloned().unwrap_or_else(|| Element::new(Ns::A, "extLst"));
        let is_mark = |node: &ferroui_openxml::xml::Node| match node {
            ferroui_openxml::xml::Node::Element(element) => element.attr("uri") == Some(DECORATIVE),
            ferroui_openxml::xml::Node::Text(_) => false,
        };
        list.children.retain(|node| !is_mark(node));
        if is_decorative {
            let mark = Element::new(Ns::ADEC, "decorative").with_declaration(Ns::ADEC).with_attr("val", "1");
            list.push(Element::new(Ns::A, "ext").with_attr("uri", DECORATIVE).with_child(mark));
        }
        self.identity_extensions = (!list.children.is_empty()).then(|| Arc::new(list));
    }

    fn lock_element(&self) -> Option<&Element> {
        self.drawing.elements().find(|child| child.local.ends_with("Locks"))
    }

    pub fn is_locked(&self, lock: ShapeLock) -> bool {
        if self.zoom.is_some() || self.summary.is_some() {
            // For readers that do not know zooms, the picture is locked as a whole.
            return matches!(lock, ShapeLock::ChangeAspect | ShapeLock::Rotate);
        }
        self.lock_element().and_then(|locks| locks.flag(lock.attribute())).unwrap_or(false)
    }

    pub fn set_lock(&mut self, lock: ShapeLock, is_locked: bool) {
        let name = match &self.content {
            ShapeContent::Shape => "spLocks",
            ShapeContent::Connector => "cxnSpLocks",
            ShapeContent::Picture(_) => "picLocks",
            ShapeContent::Group(_) => "grpSpLocks",
            ShapeContent::Other(_) => return,
            _ => "graphicFrameLocks",
        };
        let mut locks = self.lock_element().cloned().unwrap_or_else(|| Element::new(Ns::A, name));
        locks.put_flag(lock.attribute(), is_locked.then_some(true));
        let locks = (!locks.attributes.is_empty()).then_some(locks);
        set_child(Arc::make_mut(&mut self.drawing), &[name], &[name], locks);
    }

    /// The shape and the site an end of a connector is attached to: the start, and the end.
    pub fn connections(&self) -> [Option<Connection>; 2] {
        ["stCxn", "endCxn"].map(|name| {
            let connection = self.drawing.child_local(name)?;
            let number = |name| connection.attr(name)?.trim().parse().ok();
            Some(Connection { shape: number("id")?, site: number("idx")? })
        })
    }

    pub fn set_connections(&mut self, connections: [Option<Connection>; 2]) {
        const ORDER: [&str; 4] = ["cxnSpLocks", "stCxn", "endCxn", "extLst"];
        let drawing = Arc::make_mut(&mut self.drawing);
        for (name, connection) in ["stCxn", "endCxn"].into_iter().zip(connections) {
            let element = connection.map(|connection| {
                Element::new(Ns::A, name)
                    .with_attr("id", connection.shape.to_string())
                    .with_attr("idx", connection.site.to_string())
            });
            set_child(drawing, &ORDER, &[name], element);
        }
    }

    /// The sound or the video of the shape.
    pub fn media(&self) -> Option<Media> {
        let file = self.application.elements().find(|child| {
            matches!(&*child.local, "audioFile" | "videoFile" | "quickTimeFile" | "wavAudioFile" | "audioCd")
        })?;
        let extension = self
            .application
            .child_local("extLst")
            .and_then(|extensions| ferroui_drawingml::xml::extension(extensions, EMBEDDED_MEDIA));
        let time = |element: &str, name: &str| {
            let value = extension.and_then(|media| media.child_local(element)?.attr(name)?.trim().parse().ok());
            value.filter(|time: &f64| time.is_finite() && *time > 0.0).unwrap_or(0.0)
        };
        let list = extension.and_then(|media| media.child_local("bmkLst"));
        let bookmark = |element: &Element| {
            let time = element.attr("time").and_then(|time| time.trim().parse().ok()).unwrap_or(0.0);
            Some(MediaBookmark { name: element.attr("name")?.to_owned(), time: if time > 0.0 { time } else { 0.0 } })
        };
        let mut bookmarks: Vec<_> = list.into_iter().flat_map(Element::elements).filter_map(bookmark).collect();
        bookmarks.sort_by(|one, other| one.time.total_cmp(&other.time));
        Some(Media {
            is_video: matches!(&*file.local, "videoFile" | "quickTimeFile"),
            link: file.attr_ns(Ns::R, "link").or_else(|| file.attr_ns(Ns::R, "embed")).map(SmallStr::new),
            embedded: extension.and_then(|media| media.attr_ns(Ns::R, "embed")).map(SmallStr::new),
            cut: MediaCut {
                start: time("trim", "st"),
                end: time("trim", "end"),
                fade_in: time("fade", "in"),
                fade_out: time("fade", "out"),
            },
            bookmarks,
        })
    }

    /// The element of the embedded sound or video.
    fn media_mut(&mut self) -> Option<&mut Element> {
        let application = Arc::make_mut(&mut self.application);
        let extensions = application.elements_mut().find(|child| child.local == "extLst")?;
        let extension = extensions.elements_mut().find(|extension| extension.attr("uri") == Some(EMBEDDED_MEDIA))?;
        extension.elements_mut().find(|child| child.local == "media")
    }

    /// Cuts the embedded sound or video. Returns whether there is one.
    pub fn set_media_cut(&mut self, cut: MediaCut) -> bool {
        let Some(media) = self.media_mut() else { return false };
        for (name, values) in
            [("trim", [("st", cut.start), ("end", cut.end)]), ("fade", [("in", cut.fade_in), ("out", cut.fade_out)])]
        {
            let mut element = Element::new(Ns::P14, name);
            let is_there = values.iter().any(|(_, time)| *time > 0.0);
            for (attribute, time) in values.into_iter().filter(|(_, time)| *time > 0.0) {
                element.set_attr(Ns::NONE, attribute, media_time(time));
            }
            set_child(media, &MEDIA_ORDER, &[name], is_there.then_some(element));
        }
        true
    }

    /// Sets the bookmarks of the embedded sound or video. Returns whether there is one.
    pub fn set_media_bookmarks(&mut self, bookmarks: &[MediaBookmark]) -> bool {
        let Some(media) = self.media_mut() else { return false };
        let list = bookmarks.iter().map(|bookmark| {
            Element::new(Ns::P14, "bmk")
                .with_attr("name", bookmark.name.as_str())
                .with_attr("time", media_time(bookmark.time))
        });
        let list = (!bookmarks.is_empty()).then(|| Element::new(Ns::P14, "bmkLst").with_children(list));
        set_child(media, &MEDIA_ORDER, &["bmkLst"], list);
        true
    }

    /// Makes the shape a sound or a video. Both relationships are of the same file: the first one
    /// is for readers that do not know embedded media.
    pub fn set_media(&mut self, is_video: bool, link: &str, embedded: &str) {
        self.set_media_link(is_video, link);
        let media = Element::new(Ns::P14, "media").with_attr_ns(Ns::R, "embed", embedded);
        let extension = p("ext").with_attr("uri", EMBEDDED_MEDIA).with_child(media);
        let application = Arc::make_mut(&mut self.application);
        set_child(application, &APPLICATION_ORDER, &["extLst"], Some(p("extLst").with_child(extension)));
    }

    /// Makes the shape a sound or a video that is in a file of its own.
    pub(crate) fn set_media_link(&mut self, is_video: bool, link: &str) {
        let name = if is_video { "videoFile" } else { "audioFile" };
        let file = Element::new(Ns::A, name).with_attr_ns(Ns::R, "link", link);
        let application = Arc::make_mut(&mut self.application);
        set_child(application, &APPLICATION_ORDER, &["audioFile", "videoFile"], Some(file));
    }

    /// The relationship to the part with the tags.
    pub(super) fn tags(&self) -> Option<SmallStr> {
        super::tags::tags_in(&self.application)
    }

    pub(super) fn set_tags(&mut self, id: Option<&str>) {
        super::tags::set_tags_in(Arc::make_mut(&mut self.application), &APPLICATION_ORDER, id);
    }

    /// The `nvPr` element, for what has no field here.
    pub fn application_properties(&self) -> &Element {
        &self.application
    }

    /// A picture of the shape, when it is one or is shown by one.
    pub fn picture_fill(&self) -> Option<&Arc<PictureFill>> {
        match &self.content {
            ShapeContent::Picture(fill) => Some(fill),
            ShapeContent::Object { picture: Some(picture), .. } => picture.picture_fill(),
            _ => None,
        }
    }

    /// Calls `visit` for the shape and all shapes in it.
    pub fn visit<'s>(self: &'s Arc<Self>, visit: &mut dyn FnMut(&'s Arc<Shape>)) {
        visit(self);
        self.parts().iter().for_each(|child| child.visit(visit));
    }

    /// Changes every relationship the shape uses, for a shape that gets to another part. `None`
    /// removes what the relationship was for.
    pub fn map_relationships(&mut self, map: &mut dyn FnMut(&str) -> Option<SmallStr>) {
        fn walk(element: &mut Element, map: &mut dyn FnMut(&str) -> Option<SmallStr>) {
            for attribute in &mut element.attributes {
                if attribute.ns == Ns::R && !attribute.value.is_empty() {
                    attribute.value = map(&attribute.value).unwrap_or_default();
                }
            }
            element.elements_mut().for_each(|child| walk(child, map));
        }
        let mut element = self.write();
        walk(&mut element, map);
        if let Some(shape) = Self::read(&element) {
            *self = shape;
        }
    }

    /// Whether any part of the shape refers to another part of the package.
    pub fn has_relationships(&self) -> bool {
        let mut found = false;
        self.write().visit(&mut |element| {
            found |= element.attributes.iter().any(|attribute| attribute.ns == Ns::R && !attribute.value.is_empty());
        });
        found
    }
}

/// What programs show that do not know the charts of Office 2016. The identity is that of the chart,
/// which is written when it is saved.
fn chart_note(transform: Option<Transform2D>) -> Element {
    let text = "This chart is of a kind that came with PowerPoint 2016, and this program cannot show it. It is \
                lost when this shape is changed or the presentation is saved in another format.";
    let a = |name: &str| Element::new(Ns::A, name);
    let p = |name: &str| Element::new(Ns::P, name);
    let color = |name: &str| a("solidFill").with_child(a("prstClr").with_attr("val", name));
    let locks = a("spLocks").with_attr("noTextEdit", "1");
    let identity = p("nvSpPr")
        .with_child(p("cNvPr").with_attr("id", "0").with_attr("name", ""))
        .with_child(p("cNvSpPr").with_child(locks))
        .with_child(p("nvPr"));
    let properties = p("spPr")
        .with_child(transform.unwrap_or_default().write(Ns::A))
        .with_child(a("prstGeom").with_attr("prst", "rect").with_child(a("avLst")))
        .with_child(color("white"))
        .with_child(a("ln").with_child(color("gray")));
    let look = a("rPr").with_attr("lang", "en-US").with_attr("sz", "1200").with_child(color("black"));
    let paragraph = a("p").with_child(a("r").with_child(look).with_child(a("t").with_text(text)));
    let body = p("txBody").with_child(a("bodyPr").with_attr("anchor", "ctr")).with_child(a("lstStyle"));
    p("sp").with_child(identity).with_child(properties).with_child(body.with_child(paragraph))
}

fn read_graphic(frame: &Element) -> ShapeContent {
    let data = frame.child_local("graphic").and_then(|graphic| graphic.child_local("graphicData"));
    let content = data.and_then(|data| data.elements().next());
    let (Some(data), Some(content)) = (data, content) else {
        return ShapeContent::Graphic { uri: SmallStr::default(), element: Arc::new(Element::new(Ns::A, "none")) };
    };
    match (data.attr("uri").unwrap_or_default(), &*content.local) {
        (_, "tbl") => ShapeContent::Table(Arc::new(Table::read(content))),
        (uri, "chart") => ShapeContent::Chart {
            relationship: SmallStr::new(content.attr_ns(Ns::R, "id").unwrap_or_default()),
            is_extended: uri == EXTENDED_CHART,
            element: Arc::new(content.clone()),
        },
        (_, "relIds") => ShapeContent::Diagram(Arc::new(DiagramFrame::new(content.clone()))),
        (OBJECT, _) => {
            let mut picture = None;
            content.visit(&mut |element| {
                // The fallback is the last one, and the one with the picture.
                if element.local == "pic" {
                    picture = Shape::read(element).map(Arc::new);
                }
            });
            ShapeContent::Object { element: Arc::new(content.clone()), picture }
        }
        (uri, _) => ShapeContent::Graphic { uri: SmallStr::new(uri), element: Arc::new(content.clone()) },
    }
}
