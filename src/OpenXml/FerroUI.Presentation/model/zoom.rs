//! Zooms: pictures of slides and of sections that a show goes into, and comes back from.
//!
//! In a file a zoom is a frame for readers that know it, and a picture with a link to a slide for
//! all others. Here it is the picture, which knows where it leads.

use super::shape::{Alternate, Shape, ShapeContent};
use ferroui_drawingml::picture::PictureFill;
use ferroui_drawingml::properties::ShapeProperties;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_drawingml::xml::ElementExt;
use ferroui_openxml::{compatibility, Element, Ns, SmallStr};
use std::sync::Arc;

/// What is seen after a zoom.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ZoomTarget {
    /// A slide, by its identifier.
    Slide(u32),
    /// The slides of a section, by its GUID.
    Section(SmallStr),
}

/// Where a picture leads in a show, and how.
#[derive(Clone, Debug)]
pub struct Zoom {
    pub target: ZoomTarget,
    /// Whether the show comes back to the picture, and does not go on behind the target.
    pub returns: bool,
    /// Whether the picture is one that the author chose, and not one of the target.
    pub has_own_picture: bool,
    /// How long the way into the picture takes, in milliseconds. Without it the target comes with
    /// the transition that it has anyway.
    pub duration: Option<f64>,
    /// Whether the background of the target is in its picture.
    pub shows_background: bool,
    /// A GUID in braces.
    id: SmallStr,
    source: Option<Arc<Source>>,
}

impl Zoom {
    /// Whether the picture is still the one of the file, with a background or without.
    pub(crate) fn is_as_in_file(&self, fill: &Arc<PictureFill>) -> bool {
        let shown = |source: &Source| source.object.child_local("zmPr").and_then(|known| known.flag("showBg"));
        let is_same = |source: &Source| {
            source.fill.blip.embed == fill.blip.embed && shown(source).unwrap_or(true) == self.shows_background
        };
        self.source.as_deref().is_some_and(is_same)
    }
}

impl PartialEq for Zoom {
    fn eq(&self, other: &Self) -> bool {
        let known = |zoom: &Self| (zoom.returns, zoom.has_own_picture, zoom.duration, zoom.shows_background);
        self.target == other.target && self.id == other.id && known(self) == known(other)
    }
}

/// How a zoom was in its file, to keep what nothing changed.
#[derive(Debug)]
struct Source {
    object: Element,
    fill: Arc<PictureFill>,
    properties: ShapeProperties,
    place: EmuRect,
}

/// The arrangement of the pictures of a summary, by which other readers lay it out themselves.
#[derive(Debug, PartialEq)]
pub(super) struct Summary(Vec<(Option<Transform2D>, ZoomTarget)>);

/// The elements of one kind of zoom.
#[derive(Clone, Copy, PartialEq)]
enum Form {
    Slide,
    Section,
    Summary,
}

const MAIN: (&str, &str) = ("http://schemas.microsoft.com/office/powerpoint/2016/6/main", "p166");

/// How long the way into a new zoom takes, in milliseconds.
const DURATION: f64 = 1_000.0;

impl Form {
    fn names(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Slide => ("http://schemas.microsoft.com/office/powerpoint/2016/slidezoom", "pslz", "sldZm"),
            Self::Section => ("http://schemas.microsoft.com/office/powerpoint/2016/sectionzoom", "psez", "sectionZm"),
            Self::Summary => ("http://schemas.microsoft.com/office/powerpoint/2016/summaryzoom", "psuz", "summaryZm"),
        }
    }

    fn ns(self) -> Ns {
        let (uri, prefix, _) = self.names();
        Ns::intern(uri, prefix)
    }

    /// The element with the zoom in a form of a shape.
    fn find(element: &Element) -> Option<(Self, &Element)> {
        let data = element.child_local("graphic")?.child_local("graphicData")?;
        data.elements().find_map(|content| {
            let form = [Self::Slide, Self::Section, Self::Summary].into_iter();
            form.into_iter().find(|form| content.local == form.names().2).map(|form| (form, content))
        })
    }
}

/// A time of an animation, which is in milliseconds when it has no unit.
fn milliseconds(text: &str) -> Option<f64> {
    let text = text.trim();
    let units = [("ms", 1.0), ("min", 60_000.0), ("s", 1_000.0), ("h", 3_600_000.0)];
    let found = units.into_iter().find_map(|(unit, factor)| Some((text.strip_suffix(unit)?, factor)));
    let (number, factor) = found.unwrap_or((text, 1.0));
    number.trim().parse::<f64>().ok().map(|time| time * factor).filter(|time| time.is_finite() && *time >= 0.0)
}

impl Zoom {
    /// A new one. It comes back from a section, and goes on behind a slide.
    pub fn new(target: ZoomTarget, id: &str) -> Self {
        Self {
            returns: matches!(target, ZoomTarget::Section(_)),
            target,
            has_own_picture: false,
            duration: Some(DURATION),
            shows_background: true,
            id: id.into(),
            source: None,
        }
    }

    fn read(object: &Element, shape: &Shape, place: EmuRect) -> Option<Self> {
        let ShapeContent::Picture(fill) = &shape.content else { return None };
        let target = match object.attr("sldId") {
            Some(slide) => ZoomTarget::Slide(slide.trim().parse().ok()?),
            None => ZoomTarget::Section(object.attr("sectionId")?.trim().into()),
        };
        let properties = object.child_local("zmPr")?;
        Some(Self {
            target,
            returns: properties.flag("returnToParent").unwrap_or(true),
            has_own_picture: properties.attr("imageType") == Some("cover"),
            duration: properties.attr("transitionDur").and_then(milliseconds),
            shows_background: properties.flag("showBg").unwrap_or(true),
            id: properties.attr("id").unwrap_or_default().into(),
            source: Some(Arc::new(Source {
                object: object.clone(),
                fill: Arc::clone(fill),
                properties: unplaced(shape),
                place,
            })),
        })
    }

    /// The element of the zoom in one of the forms, for a picture at a place of its frame.
    fn write(&self, shape: &Shape, form: Form, place: EmuRect) -> Option<Element> {
        let ShapeContent::Picture(fill) = &shape.content else { return None };
        let (ns, main) = (form.ns(), Ns::intern(MAIN.0, MAIN.1));
        let source = self.source.as_deref();
        let mut object = Element::new(ns, &format!("{}Obj", form.names().2));
        match &self.target {
            ZoomTarget::Slide(id) => object.put("sldId", Some(id)),
            ZoomTarget::Section(id) => object.put("sectionId", Some(id)),
        }
        // The number of the slide that stays, and the place and the text in a summary.
        let others = source.into_iter().flat_map(|source| &source.object.attributes);
        for attribute in others.filter(|attribute| !matches!(&*attribute.local, "sldId" | "sectionId")) {
            let is_kept = match &*attribute.local {
                "cId" => form == Form::Slide,
                "title" | "descr" => false,
                _ => form == Form::Summary,
            };
            if is_kept {
                object.attributes.push(attribute.clone());
            }
        }
        if form == Form::Summary {
            object.put("title", shape.title.as_ref());
            object.put("descr", shape.description.as_ref());
        }
        let mut properties = Element::new(ns, "zmPr").with_attr("id", self.id.clone());
        properties.put_flag("returnToParent", (!self.returns).then_some(false));
        properties.put("imageType", self.has_own_picture.then_some("cover"));
        properties.put("transitionDur", self.duration.map(|time| time.round() as i64));
        properties.put_flag("showBg", (!self.shows_background).then_some(false));
        let known = source.and_then(|source| Some((source, source.object.child_local("zmPr")?)));
        let part = |name: &str| known.and_then(|(_, known)| known.child_local(name)).cloned();
        let is_known = |is_same: &dyn Fn(&Source) -> bool| source.is_some_and(is_same);
        let kept = part("blipFill").filter(|_| is_known(&|source| source.fill == *fill));
        properties.push(kept.unwrap_or_else(|| fill.write(main)));
        let is_same = |source: &Source| source.place == place && source.properties == unplaced(shape);
        let kept = part("spPr").filter(|_| is_known(&is_same));
        properties.push(kept.unwrap_or_else(|| {
            let own = ShapeProperties { transform: Some(Transform2D::new(place)), ..unplaced(shape) };
            own.write(main, "spPr")
        }));
        object.push(properties);
        object.push_some(source.and_then(|source| source.object.child_local("extLst")).cloned());
        Some(object)
    }
}

/// The looks of a shape, without its place.
fn unplaced(shape: &Shape) -> ShapeProperties {
    ShapeProperties { transform: None, ..ShapeProperties::clone(&shape.properties) }
}

/// The place of a picture in the frame that is only for it.
fn own_place(shape: &Shape) -> EmuRect {
    let bounds = shape.transform().unwrap_or_default().bounds;
    EmuRect::new(0, 0, bounds.width, bounds.height)
}

/// The place of a picture of a group, from the corner of the group.
fn place_in(group: &Shape, shape: &Shape) -> EmuRect {
    let (outer, own) = (group.transform().unwrap_or_default(), shape.transform().unwrap_or_default().bounds);
    let inner = outer.children.unwrap_or(outer.bounds);
    let scaled = |length: i64, outer: i64, inner: i64| match inner {
        0 => length,
        _ => (length as f64 * outer as f64 / inner as f64).round() as i64,
    };
    EmuRect::new(
        scaled(own.x - inner.x, outer.bounds.width, inner.width),
        scaled(own.y - inner.y, outer.bounds.height, inner.height),
        scaled(own.width, outer.bounds.width, inner.width),
        scaled(own.height, outer.bounds.height, inner.height),
    )
}

fn arrangement(children: &[Arc<Shape>]) -> Option<Vec<(Option<Transform2D>, ZoomTarget)>> {
    children.iter().map(|child| Some((child.transform(), child.zoom.as_ref()?.target.clone()))).collect()
}

impl Shape {
    /// Learns from the forms of the shape in a file where its pictures lead.
    pub(super) fn read_zooms(&mut self, alternate: &Element) {
        let choices = alternate.elements().filter(|branch| branch.is(Ns::MC, "Choice"));
        let found = choices.flat_map(Element::elements).find_map(Form::find);
        let Some((form, content)) = found else { return };
        let name = format!("{}Obj", form.names().2);
        let objects: Vec<&Element> = content.elements().filter(|child| child.local == *name).collect();
        if form != Form::Summary {
            self.zoom = objects.first().and_then(|object| Zoom::read(object, self, own_place(self))).map(Arc::new);
            return;
        }
        let group = self.clone();
        let Some(children) = self.children_mut().filter(|children| children.len() == objects.len()) else { return };
        for (child, object) in children.iter_mut().zip(objects) {
            let zoom = Zoom::read(object, child, place_in(&group, child));
            Arc::make_mut(child).zoom = zoom.map(Arc::new);
        }
        self.keep_as_summary();
    }

    /// Says that a group of pictures is a summary of the presentation, as long as they stay as they
    /// are in it.
    pub(crate) fn keep_as_summary(&mut self) {
        self.summary = arrangement(self.children()).map(|all| Arc::new(Summary(all)));
    }

    /// Whether the shape is a summary whose pictures are where they were.
    pub fn is_summary(&self) -> bool {
        let own = self.summary.as_deref().map(|summary| &summary.0);
        own.is_some_and(|known| !known.is_empty() && arrangement(self.children()).as_ref() == Some(known))
    }

    /// Makes the shape and those in it what other readers see of a zoom: pictures with links.
    pub(crate) fn forget_zooms(&mut self) {
        if self.zoom.take().is_some() | self.summary.take().is_some() {
            self.alternate = None;
        }
        for child in self.children_mut().into_iter().flatten().filter(|child| child.has_zooms()) {
            Arc::make_mut(child).forget_zooms();
        }
    }

    /// Gives the zooms of a copy identifiers of their own.
    pub(crate) fn renew_zooms(&mut self) {
        if let Some(zoom) = &mut self.zoom {
            Arc::make_mut(zoom).id = super::new_guid(self.id).as_str().into();
        }
        for child in self.children_mut().into_iter().flatten().filter(|child| child.has_zooms()) {
            Arc::make_mut(child).renew_zooms();
        }
    }

    /// Whether the shape or one in it leads to a slide or a section.
    pub fn has_zooms(&self) -> bool {
        self.zoom.is_some() || self.children().iter().any(|child| child.has_zooms())
    }

    /// The element of a zoom with all its forms. `None` for a shape that is none.
    pub(super) fn write_zooms(&self) -> Option<Element> {
        let (form, plain, objects) = match &self.zoom {
            Some(zoom) => {
                let form = match &zoom.target {
                    ZoomTarget::Slide(_) => Form::Slide,
                    ZoomTarget::Section(_) => Form::Section,
                };
                (form, self.write_plain(), vec![zoom.write(self, form, own_place(self))?])
            }
            None if self.is_summary() => {
                let object =
                    |child: &Arc<Shape>| child.zoom.as_ref()?.write(child, Form::Summary, place_in(self, child));
                let objects = self.children().iter().filter_map(object).collect();
                let mut plain = self.clone();
                plain.children_mut()?.iter_mut().for_each(|child| Arc::make_mut(child).forget_zooms());
                (Form::Summary, plain.write_plain(), objects)
            }
            None => return None,
        };
        let known = self.alternate.as_deref().filter(|known| known.holds(form.names().2));
        let mut written = match known {
            Some(known) => self.write_alternate(known, plain),
            None => compatibility::alternate(form.ns(), self.frame(form), Some(plain)),
        };
        let mut objects = Some(objects);
        written.visit_mut(&mut |element| {
            if element.local == "nvGraphicFramePr" {
                if let Some(identity) = element.elements_mut().find(|child| child.local == "cNvPr") {
                    identity.put("descr", self.description.as_ref());
                    identity.put_flag("hidden", self.is_hidden.then_some(true));
                    identity.put("title", self.title.as_ref());
                }
            } else if element.local == form.names().2 {
                let Some(objects) = objects.take() else { return };
                let is_object = |child: &Element| child.local.ends_with("Obj");
                let others: Vec<Element> = element.elements().filter(|child| !is_object(child)).cloned().collect();
                element.children.clear();
                objects.into_iter().chain(others).for_each(|child| element.push(child));
            }
        });
        Some(written)
    }

    /// A frame for a new zoom.
    fn frame(&self, form: Form) -> Element {
        let p = |local: &str| Element::new(Ns::P, local);
        let mut identity = p("cNvPr").with_attr("id", self.id.to_string()).with_attr("name", self.name.clone());
        identity.push_some(self.identity_extensions().cloned());
        let locks = Element::new(Ns::A, "graphicFrameLocks").with_attr("noChangeAspect", "1");
        let mut zoom = Element::new(form.ns(), form.names().2);
        if form == Form::Summary {
            zoom.push(Element::new(form.ns(), "gridLayout"));
        }
        let data = Element::new(Ns::A, "graphicData").with_attr("uri", form.names().0).with_child(zoom);
        p("graphicFrame")
            .with_child(
                p("nvGraphicFramePr")
                    .with_child(identity)
                    .with_child(p("cNvGraphicFramePr").with_child(locks))
                    .with_child(p("nvPr")),
            )
            .with_child(Transform2D::new(self.transform().unwrap_or_default().bounds).write(Ns::P))
            .with_child(Element::new(Ns::A, "graphic").with_child(data))
    }
}

impl Alternate {
    /// Whether one of the forms has an element of a name.
    fn holds(&self, name: &str) -> bool {
        let mut found = false;
        self.element.visit(&mut |element| found |= element.local == *name);
        found
    }
}
