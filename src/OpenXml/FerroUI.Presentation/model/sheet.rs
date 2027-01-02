//! Sheets: the slides, layouts, masters and notes pages, which are all a background, a tree of
//! shapes and some settings.

use super::diagram::is_part;
use super::shape::Shape;
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::{BlackWhiteMode, StyleReference};
use ferroui_drawingml::text::ListStyle;
use ferroui_drawingml::xml::{set_child, ElementExt};
use ferroui_openxml::compatibility::{alternate, fallback, select};
use ferroui_openxml::xml::Node;
use ferroui_openxml::{ct, rel, resolve_target, Element, Ns, Package, Relationships, Result, SmallStr};
use std::sync::Arc;

/// What a sheet is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SheetKind {
    Slide,
    Layout,
    Master,
    Notes,
    NotesMaster,
    HandoutMaster,
}

impl SheetKind {
    pub(crate) fn content_type(self) -> &'static str {
        match self {
            SheetKind::Slide => ct::SLIDE,
            SheetKind::Layout => ct::SLIDE_LAYOUT,
            SheetKind::Master => ct::SLIDE_MASTER,
            SheetKind::Notes => ct::NOTES_SLIDE,
            SheetKind::NotesMaster => ct::NOTES_MASTER,
            SheetKind::HandoutMaster => ct::HANDOUT_MASTER,
        }
    }

    pub(crate) fn relationship(self) -> &'static str {
        match self {
            SheetKind::Slide => rel::SLIDE,
            SheetKind::Layout => rel::SLIDE_LAYOUT,
            SheetKind::Master => rel::SLIDE_MASTER,
            SheetKind::Notes => rel::NOTES_SLIDE,
            SheetKind::NotesMaster => rel::NOTES_MASTER,
            SheetKind::HandoutMaster => rel::HANDOUT_MASTER,
        }
    }

    /// The names of new parts, up to their number.
    pub(crate) fn stem(self) -> &'static str {
        match self {
            SheetKind::Slide => "/ppt/slides/slide",
            SheetKind::Layout => "/ppt/slideLayouts/slideLayout",
            SheetKind::Master => "/ppt/slideMasters/slideMaster",
            SheetKind::Notes => "/ppt/notesSlides/notesSlide",
            SheetKind::NotesMaster => "/ppt/notesMasters/notesMaster",
            SheetKind::HandoutMaster => "/ppt/handoutMasters/handoutMaster",
        }
    }

    fn root(self) -> &'static str {
        match self {
            SheetKind::Slide => "sld",
            SheetKind::Layout => "sldLayout",
            SheetKind::Master => "sldMaster",
            SheetKind::Notes => "notes",
            SheetKind::NotesMaster => "notesMaster",
            SheetKind::HandoutMaster => "handoutMaster",
        }
    }
}

/// `p:bg`.
#[derive(Clone, Debug, PartialEq)]
pub enum Background {
    /// `p:bgPr`.
    Own { fill: Fill, effects: Option<Arc<Effects>>, shades_to_title: bool },
    /// `p:bgRef`: a background of the theme.
    Theme(StyleReference),
}

impl Background {
    pub fn solid(color: ferroui_drawingml::color::DrawingColor) -> Self {
        Background::Own { fill: Fill::Solid(color), effects: Some(Arc::default()), shades_to_title: false }
    }

    pub(super) fn read(element: &Element) -> Option<Self> {
        element.elements().find_map(|child| match &*child.local {
            "bgPr" => Some(Background::Own {
                fill: Fill::find(child).unwrap_or(Fill::None),
                effects: Effects::find(child).map(Arc::new),
                shades_to_title: child.flag("shadeToTitle").unwrap_or(false),
            }),
            "bgRef" => Some(Background::Theme(StyleReference::read(child))),
            _ => None,
        })
    }

    pub(super) fn write(&self) -> Element {
        let child = match self {
            Background::Own { fill, effects, shades_to_title } => {
                let mut element = Element::new(Ns::P, "bgPr").with_child(fill.write());
                element.put_flag("shadeToTitle", shades_to_title.then_some(true));
                element.push_some(effects.as_ref().map(|effects| effects.write()));
                element
            }
            Background::Theme(reference) => reference.write(Ns::P, "bgRef"),
        };
        Element::new(Ns::P, "bg").with_child(child)
    }
}

/// The text styles of a master (`p:txStyles`, `p:notesStyle`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextStyles {
    pub title: Arc<ListStyle>,
    pub body: Arc<ListStyle>,
    pub other: Arc<ListStyle>,
}

/// The order of the children of the root of every kind of sheet.
const ORDER: [&str; 13] = [
    "cSld",
    "clrMap",
    "clrMapOvr",
    "sldLayoutIdLst",
    "transition",
    "AlternateContent",
    "timing",
    "hf",
    "txStyles",
    "notesStyle",
    "extLst",
    "",
    "",
];
const COMMON_ORDER: [&str; 5] = ["bg", "spTree", "custDataLst", "controls", "extLst"];

/// Takes the animations out of the root of a sheet. PowerPoint saves them twice when they have
/// something that came with its version of 2010, and the choice has all of it.
fn take_timing(root: &mut Element) -> Option<Element> {
    let has_it = |element: &Element| {
        element.is(Ns::P, "timing")
            || element.is(Ns::MC, "AlternateContent")
                && element.elements().any(|branch| branch.child(Ns::P, "timing").is_some())
    };
    let index = root.children.iter().position(|node| matches!(node, Node::Element(element) if has_it(element)))?;
    let Node::Element(element) = root.children.remove(index) else { return None };
    if element.local == "timing" {
        return Some(element);
    }
    let choice = select(&element, |ns| ns == Ns::P14).and_then(|branch| branch.child(Ns::P, "timing"));
    choice.or_else(|| fallback(&element)?.child(Ns::P, "timing")).cloned()
}

/// Whether animations have something that came with PowerPoint 2010.
fn needs_choice(timing: &Element) -> bool {
    let mut needs = false;
    timing.visit(&mut |element| {
        needs |= element.ns == Ns::P14 && element.local == "bmkTgt";
        needs |= element.attributes.iter().any(|attribute| attribute.ns == Ns::P14);
    });
    needs
}

/// The animations for a program that only knows the standard: those that wait for a bookmark are not
/// there. `None` when nothing is left.
fn without_extensions(timing: &Element) -> Option<Element> {
    let waits = |node: &Node| {
        let Node::Element(sequence) = node else { return false };
        let conditions = sequence.child_local("cTn").and_then(|node| node.child_local("stCondLst"));
        conditions.is_some_and(|conditions| conditions.descendant(Ns::P14, "bmkTgt").is_some())
    };
    let mut timing = timing.clone();
    timing.visit_mut(&mut |element| {
        element.attributes.retain(|attribute| attribute.ns != Ns::P14);
        if element.local == "childTnLst" {
            element.children.retain(|node| !waits(node));
        }
    });
    let mut shapes = Vec::new();
    timing.visit(&mut |element| {
        if element.local == "spTgt" {
            shapes.extend(element.attr("spid").map(str::to_owned));
        }
    });
    if shapes.is_empty() {
        return None;
    }
    if let Some(builds) = timing.child_mut(Ns::P, "bldLst") {
        let is_used = |id: &str| shapes.iter().any(|shape| shape == id);
        builds
            .children
            .retain(|node| !matches!(node, Node::Element(build) if !build.attr("spid").is_some_and(is_used)));
        if builds.elements().next().is_none() {
            set_child(&mut timing, &[], &["bldLst"], None);
        }
    }
    Some(timing)
}

/// A slide, a layout, a master or a page of notes.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub kind: SheetKind,
    /// The name of its part.
    pub uri: Arc<str>,
    /// The name of a layout.
    pub name: String,
    pub background: Option<Background>,
    /// How the background is shown without colors.
    pub background_mode: Option<BlackWhiteMode>,
    /// The shapes from the back to the front.
    pub shapes: Vec<Arc<Shape>>,
    /// The pictures of its ActiveX controls, which are seen behind the shapes. What the file says
    /// about the controls is kept as it is.
    pub controls: Vec<Arc<Shape>>,
    /// The colors of a master, or those a slide has instead of the ones of its master.
    pub colors: Option<ColorMap>,
    pub text_styles: Option<Arc<TextStyles>>,
    pub relationships: Arc<Relationships>,
    /// The tree of animations (`p:timing`), which [`Timing`](crate::timing::Timing) reads.
    pub timing: Option<Arc<Element>>,
    /// `p:transition`, in all of its forms. See [`Transition`](crate::transition::Transition).
    pub transition: Option<Arc<Element>>,
    /// The root without what is in the other fields.
    root: Arc<Element>,
}

impl PartialEq for Sheet {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.uri == other.uri && self.write() == other.write()
    }
}

impl Sheet {
    /// A sheet without shapes.
    pub(crate) fn new(kind: SheetKind, uri: &str) -> Self {
        let identity = Element::new(Ns::P, "nvGrpSpPr")
            .with_child(Element::new(Ns::P, "cNvPr").with_attr("id", "1").with_attr("name", ""))
            .with_child(Element::new(Ns::P, "cNvGrpSpPr"))
            .with_child(Element::new(Ns::P, "nvPr"));
        let zero = |name: &str, x: &str, y: &str| Element::new(Ns::A, name).with_attr(x, "0").with_attr(y, "0");
        let transform = Element::new(Ns::A, "xfrm").with_children([
            zero("off", "x", "y"),
            zero("ext", "cx", "cy"),
            zero("chOff", "x", "y"),
            zero("chExt", "cx", "cy"),
        ]);
        let tree = Element::new(Ns::P, "spTree")
            .with_child(identity)
            .with_child(Element::new(Ns::P, "grpSpPr").with_child(transform));
        let mut root = Element::new(Ns::P, kind.root()).with_child(Element::new(Ns::P, "cSld").with_child(tree));
        for ns in [Ns::A, Ns::R, Ns::P] {
            root = root.with_declaration(ns);
        }
        let mut sheet = Self {
            kind,
            uri: uri.into(),
            name: String::new(),
            background: None,
            background_mode: None,
            shapes: Vec::new(),
            controls: Vec::new(),
            colors: None,
            text_styles: None,
            relationships: Arc::default(),
            timing: None,
            transition: None,
            root: Arc::new(root),
        };
        if sheet.is_based() {
            let same = Element::new(Ns::P, "clrMapOvr").with_child(Element::new(Ns::A, "masterClrMapping"));
            set_child(Arc::make_mut(&mut sheet.root), &ORDER, &["clrMapOvr"], Some(same));
        } else {
            sheet.colors = Some(ColorMap::default());
        }
        sheet
    }

    pub(super) fn read(package: &Package, uri: &str, kind: SheetKind) -> Result<Self> {
        let part = package.part(uri).ok_or_else(|| ferroui_openxml::Error::MissingPart(uri.to_owned()))?;
        let relationships = Arc::new(package.rels(uri).clone());
        let mut sheet = Self::from_element(kind, uri, part.element()?, relationships);
        super::diagram::load(&mut sheet, package);
        super::legacy::load(&mut sheet, package);
        Ok(sheet)
    }

    /// The elements of its controls.
    pub(super) fn control_elements(&self) -> impl Iterator<Item = &Element> {
        let common = self.root.child(Ns::P, "cSld");
        let mut list = common.and_then(|common| common.child(Ns::P, "controls"));
        // A list with pictures is in a choice, for programs that do not know them.
        let choice = common.and_then(|common| common.child(Ns::MC, "AlternateContent"));
        list = list.or_else(|| choice?.child(Ns::MC, "Fallback")?.child(Ns::P, "controls"));
        list.into_iter().flat_map(Element::elements)
    }

    pub(super) fn from_element(
        kind: SheetKind,
        uri: &str,
        mut root: Element,
        relationships: Arc<Relationships>,
    ) -> Self {
        let mut sheet = Self { relationships, ..Self::new(kind, uri) };
        if let Some(common) = root.child_mut(Ns::P, "cSld") {
            sheet.name = common.attr("name").unwrap_or_default().to_owned();
            let background = common.child_local("bg");
            sheet.background_mode = background.and_then(|background| background.named("bwMode"));
            sheet.background = background.and_then(Background::read);
            set_child(common, &COMMON_ORDER, &["bg"], None);
            if let Some(tree) = common.child_mut(Ns::P, "spTree") {
                sheet.shapes = Shape::read_all(tree);
                let is_kept = |element: &Element| matches!(&*element.local, "nvGrpSpPr" | "grpSpPr" | "extLst");
                tree.children.retain(|node| !matches!(node, Node::Element(element) if !is_kept(element)));
            }
        }
        let map = match sheet.is_based() {
            true => root.child_local("clrMapOvr").and_then(|over| over.child_local("overrideClrMapping")),
            false => root.child_local("clrMap"),
        };
        sheet.colors = map.map(ColorMap::read);
        let list = |parent: Option<&Element>, name| {
            Arc::new(parent.and_then(|parent| parent.child_local(name)).map(ListStyle::read).unwrap_or_default())
        };
        sheet.text_styles = match kind {
            SheetKind::Master => {
                let styles = root.child_local("txStyles");
                Some(TextStyles {
                    title: list(styles, "titleStyle"),
                    body: list(styles, "bodyStyle"),
                    other: list(styles, "otherStyle"),
                })
            }
            SheetKind::NotesMaster => {
                Some(TextStyles { body: list(Some(&root), "notesStyle"), ..TextStyles::default() })
            }
            _ => None,
        }
        .map(Arc::new);
        sheet.timing = take_timing(&mut root).map(Arc::new);
        let is_transition = |element: &&Element| {
            element.local == "transition"
                || element.is(Ns::MC, "AlternateContent") && element.descendant(Ns::P, "transition").is_some()
        };
        sheet.transition = root.elements().find(is_transition).cloned().map(Arc::new);
        if sheet.transition.is_some() {
            root.children.retain(|node| !matches!(node, Node::Element(element) if is_transition(&element)));
        }
        sheet.root = Arc::new(root);
        sheet
    }

    pub fn write(&self) -> Element {
        let mut root = Element::clone(&self.root);
        if let Some(common) = root.child_mut(Ns::P, "cSld") {
            common.put("name", (!self.name.is_empty()).then_some(&self.name));
            let mut background = self.background.as_ref().map(Background::write);
            if let Some(background) = &mut background {
                background.put_named("bwMode", self.background_mode);
            }
            set_child(common, &COMMON_ORDER, &["bg"], background);
            if let Some(tree) = common.child_mut(Ns::P, "spTree") {
                let extensions = tree.child_local("extLst").cloned();
                set_child(tree, &[], &["extLst"], None);
                self.shapes.iter().for_each(|shape| tree.push(shape.write()));
                tree.push_some(extensions);
            }
        }
        if self.is_based() {
            let over = self.colors.as_ref().map_or_else(
                || Element::new(Ns::A, "masterClrMapping"),
                |colors| colors.write(Ns::A, "overrideClrMapping"),
            );
            if self.colors.is_some() || root.child_local("clrMapOvr").is_some() {
                let over = Element::new(Ns::P, "clrMapOvr").with_child(over);
                set_child(&mut root, &ORDER, &["clrMapOvr"], Some(over));
            }
        } else {
            let map = self.colors.clone().unwrap_or_default();
            set_child(&mut root, &ORDER, &["clrMap"], Some(map.write(Ns::P, "clrMap")));
        }
        if let Some(styles) = &self.text_styles {
            match self.kind {
                SheetKind::NotesMaster if !styles.body.is_empty() => {
                    set_child(&mut root, &ORDER, &["notesStyle"], Some(styles.body.write(Ns::P, "notesStyle")));
                }
                SheetKind::Master => {
                    let mut element = Element::new(Ns::P, "txStyles").with_children([
                        styles.title.write(Ns::P, "titleStyle"),
                        styles.body.write(Ns::P, "bodyStyle"),
                        styles.other.write(Ns::P, "otherStyle"),
                    ]);
                    let old = root.child_local("txStyles").and_then(|styles| styles.child_local("extLst"));
                    element.push_some(old.cloned());
                    set_child(&mut root, &ORDER, &["txStyles"], Some(element));
                }
                _ => {}
            }
        }
        let slot = ["transition", "AlternateContent"];
        if let Some(transition) = &self.transition {
            set_child(&mut root, &ORDER, &slot, Some(Element::clone(transition)));
        }
        set_child(&mut root, &ORDER, &["timing"], self.timing.as_deref().cloned());
        let timing = root.elements_mut().find(|element| element.local == "timing");
        if let Some(timing) = timing.filter(|timing| needs_choice(timing)) {
            let fallback = without_extensions(timing);
            let own = std::mem::replace(timing, Element::new(Ns::P, "timing"));
            *timing = alternate(Ns::P14, own, fallback);
        }
        root
    }

    /// The sheet with another content: what [`write`](Self::write) gave, after it was changed.
    pub(crate) fn with_element(&self, element: Element) -> Self {
        Self::from_element(self.kind, &self.uri, element, Arc::clone(&self.relationships))
    }

    /// Whether the sheet takes what it does not say from a layout or a master.
    fn is_based(&self) -> bool {
        matches!(self.kind, SheetKind::Slide | SheetKind::Layout | SheetKind::Notes)
    }

    /// The part the first relationship of a type leads to.
    pub fn related(&self, kind: &str) -> Option<String> {
        let relationship = self.relationships.of_type(kind).filter(|relationship| !relationship.external)?;
        Some(resolve_target(&self.uri, &relationship.target))
    }

    /// The part of a relationship.
    pub fn resolve(&self, id: &str) -> Option<String> {
        let relationship = self.relationships.get(id).filter(|relationship| !relationship.external)?;
        Some(resolve_target(&self.uri, &relationship.target))
    }

    /// A relationship to another part, which is made when there is none yet.
    pub fn relate(&mut self, kind: &str, uri: &str) -> SmallStr {
        let known = self.relationships.iter().find(|relationship| {
            relationship.rel_type == kind
                && !relationship.external
                && resolve_target(&self.uri, &relationship.target).eq_ignore_ascii_case(uri)
        });
        if let Some(known) = known {
            return known.id.clone();
        }
        let target = ferroui_openxml::relative_target(&self.uri, uri);
        Arc::make_mut(&mut self.relationships).add(kind, &target, false)
    }

    /// A relationship to something outside of the document, such as a web page.
    pub fn relate_external(&mut self, kind: &str, target: &str) -> SmallStr {
        Arc::make_mut(&mut self.relationships).get_or_add(kind, target, true)
    }

    /// The relationship to the part with the tags.
    pub(super) fn tags(&self) -> Option<SmallStr> {
        super::tags::tags_in(self.root.child_local("cSld")?)
    }

    pub(super) fn set_tags(&mut self, id: Option<&str>) {
        if let Some(common) = Arc::make_mut(&mut self.root).child_mut(Ns::P, "cSld") {
            super::tags::set_tags_in(common, &COMMON_ORDER, id);
        }
    }

    /// An attribute of the root, such as `show` of a slide or `type` of a layout.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.root.attr(name)
    }

    pub fn set_attribute(&mut self, name: &str, value: Option<&str>) {
        Arc::make_mut(&mut self.root).put(name, value);
    }

    /// The number that tells the slide from others, whatever happens to its identifier.
    pub fn creation_id(&self) -> Option<u32> {
        let common = self.root.child_local("cSld")?.child_local("extLst")?;
        common.descendant(Ns::P14, "creationId")?.attr("val")?.trim().parse().ok()
    }

    /// Whether the slide is left out of the show.
    pub fn is_hidden(&self) -> bool {
        self.root.flag("show") == Some(false)
    }

    /// Whether the slide comes with a transition or has animations.
    pub fn is_animated(&self) -> bool {
        self.transition.is_some() || self.timing.is_some()
    }

    pub fn set_hidden(&mut self, is_hidden: bool) {
        self.set_attribute("show", is_hidden.then_some("0"));
    }

    /// Whether the shapes of the master (and of the layout, for a slide) are shown behind those of
    /// this sheet.
    pub fn shows_master_shapes(&self) -> bool {
        self.root.flag("showMasterSp").unwrap_or(true)
    }

    pub fn set_shows_master_shapes(&mut self, shows: bool) {
        self.set_attribute("showMasterSp", (!shows).then_some("0"));
    }

    /// A child of the root that has no field of its own, such as `hf`.
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.root.child_local(name)
    }

    pub fn set_child(&mut self, name: &str, child: Option<Element>) {
        set_child(Arc::make_mut(&mut self.root), &ORDER, &[name], child);
    }

    /// Calls `visit` for every shape, those in groups included.
    pub fn visit<'s>(&'s self, visit: &mut dyn FnMut(&'s Arc<Shape>)) {
        self.shapes.iter().for_each(|shape| shape.visit(visit));
    }

    /// The shape of an identifier, wherever it is.
    pub fn shape(&self, id: u32) -> Option<&Arc<Shape>> {
        fn find(shapes: &[Arc<Shape>], id: u32) -> Option<&Arc<Shape>> {
            shapes.iter().find_map(|shape| if shape.id == id { Some(shape) } else { find(shape.parts(), id) })
        }
        find(&self.shapes, id)
    }

    /// The shapes from the one at the top of the tree to the one of an identifier.
    pub fn path(&self, id: u32) -> Vec<&Arc<Shape>> {
        fn find<'s>(shapes: &'s [Arc<Shape>], id: u32, path: &mut Vec<&'s Arc<Shape>>) -> bool {
            shapes.iter().any(|shape| {
                path.push(shape);
                let found = shape.id == id || find(shape.parts(), id, path);
                if !found {
                    path.pop();
                }
                found
            })
        }
        let mut path = Vec::new();
        find(&self.shapes, id, &mut path);
        path
    }

    /// Changes the shape of an identifier. Only the shape and the groups around it are copied.
    pub fn change_shape<T>(&mut self, id: u32, change: impl FnOnce(&mut Shape) -> T) -> Option<T> {
        fn find(shapes: &mut [Arc<Shape>], id: u32) -> Option<&mut Shape> {
            let index = shapes.iter().position(|shape| {
                let mut found = false;
                shape.visit(&mut |shape| found |= shape.id == id);
                found
            })?;
            let shape = Arc::make_mut(&mut shapes[index]);
            if shape.id == id {
                Some(shape)
            } else {
                find(shape.parts_mut()?, id)
            }
        }
        find(&mut self.shapes, id).map(change)
    }

    /// An identifier no shape has.
    pub fn free_id(&self) -> u32 {
        // The tree of shapes itself has the first one.
        let mut highest = 1;
        self.visit(&mut |shape| {
            if !is_part(shape.id) {
                highest = highest.max(shape.id);
            }
        });
        highest + 1
    }

    /// Adds a shape in front of the others, with a free identifier and a name.
    pub fn add_shape(&mut self, mut shape: Shape, name: &str) -> u32 {
        let id = self.free_id();
        shape.id = id;
        if shape.name.is_empty() {
            shape.name = SmallStr::new(&format!("{name} {}", id - 1));
        }
        self.shapes.push(Arc::new(shape));
        id
    }

    /// Whether the sheet has a title, a text or a footer of a kind itself.
    pub fn has_placeholder(&self, kind: super::PlaceholderKind) -> bool {
        self.shapes.iter().filter_map(|shape| shape.placeholder.as_ref()).any(|place| place.kind.is_same(kind))
    }

    /// The shape with the title of the slide.
    pub fn title_shape(&self) -> Option<&Arc<Shape>> {
        self.shapes.iter().find(|shape| shape.placeholder.as_ref().is_some_and(|place| place.kind.is_title()))
    }

    /// The title of the slide, in one line.
    pub fn title(&self) -> Option<String> {
        let text = self.title_shape()?.text.as_ref()?.text();
        let text = text.split(['\n', '\u{B}', '\t']).map(str::trim).filter(|part| !part.is_empty());
        Some(text.collect::<Vec<_>>().join(" ")).filter(|title| !title.is_empty())
    }
}
