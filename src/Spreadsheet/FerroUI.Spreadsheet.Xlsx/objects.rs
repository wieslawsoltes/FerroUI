//! New drawings: shapes, text boxes, connectors and charts as Excel makes them, and groups.

use crate::diagrams::free_id;
use crate::drawings::{
    is_chart, update_properties, used_relationships, DrawingObject, EmbeddedPart, PartContent, RelatedPart, RelatedTarget,
};
use crate::text::{Attributes, Build};
use ferroui_drawingml::picture::Blip;
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_openxml::compatibility::alternate;
use ferroui_openxml::xml::Node;
use ferroui_openxml::{ct, rel, Element, Ns, SmallStr};
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent, Picture};
use std::sync::Arc;

fn xdr(local: &str) -> Element {
    Element::new(Ns::XDR, local)
}

fn a(local: &str) -> Element {
    Element::new(Ns::A, local)
}

fn scheme(name: &str) -> Element {
    a("schemeClr").with_attr("val", name)
}

/// The properties that every drawing has (`xdr:nvSpPr` and the like); [`update_properties`] fills
/// them in when the drawing is written.
fn about(local: &str, own: Element) -> Element {
    xdr(local).with_child(xdr("cNvPr").with_attr("id", "0").with_attr("name", "")).with_child(own)
}

fn rectangle(rect: EmuRect) -> [Element; 2] {
    [
        a("off").with_attr("x", rect.x.to_string()).with_attr("y", rect.y.to_string()),
        a("ext").with_attr("cx", rect.width.to_string()).with_attr("cy", rect.height.to_string()),
    ]
}

/// The frame of a chart or a diagram, which `data` names.
pub(crate) fn graphic_frame(kind: Ns, data: Element) -> Element {
    let data = a("graphicData").with_attr("uri", kind.uri()).with_child(data);
    xdr("graphicFrame")
        .with_attr("macro", "")
        .with_child(about("nvGraphicFramePr", xdr("cNvGraphicFramePr")))
        .with_child(xdr("xfrm").with_children(rectangle(EmuRect::default())))
        .with_child(a("graphic").with_child(data))
}

/// Whether a chart part is one of the kinds that came with Office 2016, which has another type.
fn is_extended(space: &Element) -> bool {
    space.is(Ns::CX, "chartSpace")
}

/// The name, the type and the relationship of a chart part.
fn chart_part(space: &Element) -> (&'static str, &'static str, &'static str) {
    if is_extended(space) {
        ("/xl/charts/chartEx1.xml", ct::EXTENDED_CHART, rel::EXTENDED_CHART)
    } else {
        ("/xl/charts/chart1.xml", ct::CHART, rel::CHART)
    }
}

/// The frame of a chart whose part has the relationship `id`. Programs that do not know the kinds of
/// Office 2016 show a text instead.
fn chart_frame(space: &Element, id: &SmallStr, about: Option<&Element>) -> Element {
    let kind = if is_extended(space) { Ns::CX } else { Ns::C };
    let data = Element::new(kind, "chart").with_declaration(kind).with_attr_ns(Ns::R, "id", id.clone());
    let mut frame = graphic_frame(kind, data);
    for known in about.into_iter().flat_map(Element::elements).filter(|known| known.local != "graphic") {
        if let Some(part) = frame.child_mut(known.ns, &known.local) {
            *part = known.clone();
        }
    }
    if kind == Ns::C {
        return frame;
    }
    // Each of these is a later version of the same markup.
    let layouts = |name: &str| {
        let mut is_there = false;
        space.visit(&mut |element| is_there |= element.local == "series" && element.attr("layoutId") == Some(name));
        is_there
    };
    let (prefix, version) = match () {
        () if layouts("regionMap") => ("cx4", "2016/5/10"),
        () if layouts("funnel") => ("cx2", "2015/10/21"),
        () => ("cx1", "2015/9/8"),
    };
    let required = Ns::intern(&format!("http://schemas.microsoft.com/office/drawing/{version}/chartex"), prefix);
    let locks = a("spLocks").with_attr("noTextEdit", "1");
    let color = |name: &str| a("solidFill").with_child(a("prstClr").with_attr("val", name));
    let shape = placed("spPr", "rect").with_child(color("white")).with_child(a("ln").with_child(color("gray")));
    let text = "This chart is of a kind that came with Excel 2016, and this program cannot show it. It is lost when \
                this shape is changed or the workbook is saved in another format.";
    let fallback = xdr("sp")
        .with_attr("macro", "")
        .with_attr("textlink", "")
        .with_child(self::about("nvSpPr", xdr("cNvSpPr").with_child(locks)))
        .with_child(shape)
        .with_child(text_body(text, false));
    alternate(required, frame, Some(fallback))
}

/// Puts `new` in the place of the frame that shows the part with the relationship `id`, or of the
/// `mc:AlternateContent` around it.
fn replace_frame(element: &mut Element, id: &SmallStr, new: &mut dyn FnMut(&Element) -> Element) -> bool {
    let shows = |element: &Element| {
        let graphic = element.child_local("graphic").and_then(|graphic| graphic.child_local("graphicData"));
        graphic.is_some_and(|data| data.elements().any(|chart| chart.attr_ns(Ns::R, "id") == Some(&**id)))
    };
    let frame = if element.is(Ns::MC, "AlternateContent") {
        element.elements().flat_map(Element::elements).find(|frame| shows(frame))
    } else {
        Some(&*element).filter(|frame| shows(frame))
    };
    if let Some(made) = frame.map(&mut *new) {
        *element = made;
        return true;
    }
    element.elements_mut().any(|child| replace_frame(child, id, new))
}

/// Removes the children of an element that have one of the names.
pub(crate) fn remove_children(element: &mut Element, names: &[&str]) {
    element.children.retain(|node| !matches!(node, Node::Element(child) if names.contains(&&*child.local)));
}

/// Gives a group a name of its own and the coordinates of its members, which begin at 0, 0.
pub(crate) fn frame_group(group: &mut Element, width: i64, height: i64) {
    remove_children(group, &["nvGrpSpPr", "grpSpPr"]);
    let inner = [
        a("chOff").with_attr("x", "0").with_attr("y", "0"),
        a("chExt").with_attr("cx", width.to_string()).with_attr("cy", height.to_string()),
    ];
    let rect = EmuRect { x: 0, y: 0, width, height };
    let transform = a("xfrm").with_children(rectangle(rect).into_iter().chain(inner));
    group.children.insert(0, Node::Element(xdr("grpSpPr").with_child(transform)));
    group.children.insert(0, Node::Element(about("nvGrpSpPr", xdr("cNvGrpSpPr"))));
}

fn geometry(name: &str) -> Element {
    a("prstGeom").with_attr("prst", name).with_child(a("avLst"))
}

fn placed(local: &str, geometry_name: &str) -> Element {
    let transform = a("xfrm").with_children(rectangle(EmuRect::default()));
    xdr(local).with_child(transform).with_child(geometry(geometry_name))
}

/// `xdr:style`: what a shape takes from the theme, with the numbers of its line, fill and effect.
fn style(line: (&str, Element), fill: &str, text: &str) -> Element {
    let reference = |local: &str, index: &str, color: Element| a(local).with_attr("idx", index).with_child(color);
    xdr("style")
        .with_child(reference("lnRef", line.0, line.1))
        .with_child(reference("fillRef", fill, scheme("accent1")))
        .with_child(reference("effectRef", "0", scheme("accent1")))
        .with_child(reference("fontRef", "minor", scheme(text)))
}

fn text_body(text: &str, is_centered: bool) -> Element {
    let mut body = a("bodyPr").with_attr("vertOverflow", "clip").with_attr("horzOverflow", "clip").with_attr("rtlCol", "0");
    body.set("anchor", if is_centered { "ctr" } else { "t" });
    let run = |local: &str| a(local).with_attr("lang", "en-US").with_attr("sz", "1100");
    let paragraphs = text.split('\n').map(|line| {
        let mut paragraph = a("p");
        if is_centered {
            paragraph.push(a("pPr").with_attr("algn", "ctr"));
        }
        if line.is_empty() {
            paragraph.push(run("endParaRPr"));
        } else {
            paragraph.push(a("r").with_child(run("rPr")).with_child(a("t").with_text(line)));
        }
        paragraph
    });
    xdr("txBody").with_child(body).with_child(a("lstStyle")).with_children(paragraphs)
}

/// The markup of a picture that shows the image of a relationship.
pub(crate) fn picture_element(relationship: impl Into<SmallStr>, crop: [i32; 4], size: (i64, i64)) -> Element {
    let mut fill = xdr("blipFill").with_child(a("blip").with_attr_ns(Ns::R, "embed", relationship));
    if crop != [0; 4] {
        let mut sides = a("srcRect");
        for (name, side) in ["l", "t", "r", "b"].into_iter().zip(crop).filter(|(_, side)| *side != 0) {
            sides.set(name, side.to_string());
        }
        fill.push(sides);
    }
    fill.push(a("stretch").with_child(a("fillRect")));
    let transform = a("xfrm").with_children(rectangle(EmuRect::new(0, 0, size.0, size.1)));
    let locks = a("picLocks").with_attr("noChangeAspect", "1");
    xdr("pic")
        .with_child(about("nvPicPr", xdr("cNvPicPr").with_child(locks)))
        .with_child(fill)
        .with_child(xdr("spPr").with_child(transform).with_child(geometry("rect")))
}

impl DrawingObject {
    /// A shape with one of the forms of Office, such as `rect` or `rightArrow`.
    pub fn of_shape(form: &str, text: &str) -> Self {
        let border = scheme("accent1").with_child(a("shade").with_attr("val", "50000"));
        let element = xdr("sp")
            .with_attr("macro", "")
            .with_attr("textlink", "")
            .with_child(about("nvSpPr", xdr("cNvSpPr")))
            .with_child(placed("spPr", form))
            .with_child(style(("2", border), "1", "lt1"))
            .with_child(text_body(text, true));
        Self::new(element, Vec::new())
    }

    pub fn text_box(text: &str) -> Self {
        let mut properties = placed("spPr", "rect");
        let border = scheme("lt1").with_child(a("shade").with_attr("val", "50000"));
        properties.push(a("solidFill").with_child(scheme("lt1")));
        let line = a("ln").with_attr("w", "9525").with_attr("cmpd", "sng");
        properties.push(line.with_child(a("solidFill").with_child(border)));
        let none = a("scrgbClr").with_attr("r", "0").with_attr("g", "0").with_attr("b", "0");
        let style = style(("0", none), "0", "dk1");
        let element = xdr("sp")
            .with_attr("macro", "")
            .with_attr("textlink", "")
            .with_child(about("nvSpPr", xdr("cNvSpPr").with_attr("txBox", "1")))
            .with_child(properties)
            .with_child(style)
            .with_child(text_body(text, false));
        Self::new(element, Vec::new())
    }

    /// A line or a connector: `line`, `straightConnector1`, `bentConnector3` or `curvedConnector3`.
    /// `arrows` says whether it begins and ends with one.
    pub fn connector(form: &str, arrows: (bool, bool)) -> Self {
        let mut properties = placed("spPr", form);
        if arrows != (false, false) {
            let mut line = a("ln");
            for (local, _) in [("headEnd", arrows.0), ("tailEnd", arrows.1)].into_iter().filter(|(_, is_there)| *is_there) {
                line.push(a(local).with_attr("type", "triangle"));
            }
            properties.push(line);
        }
        let element = xdr("cxnSp")
            .with_attr("macro", "")
            .with_child(about("nvCxnSpPr", xdr("cNvCxnSpPr")))
            .with_child(properties)
            .with_child(style(("1", scheme("accent1")), "0", "tx1"));
        Self::new(element, Vec::new())
    }

    /// A chart, from its `c:chartSpace` or `cx:chartSpace`.
    pub fn of_chart(space: Element) -> Self {
        let id = SmallStr::from("rId1");
        let element = chart_frame(&space, &id, None);
        let (uri, content_type, rel_type) = chart_part(&space);
        let part = EmbeddedPart {
            uri: uri.into(),
            content_type: content_type.into(),
            content: PartContent::Markup(Arc::new(space)),
            related: Vec::new(),
        };
        let related = RelatedPart { id, rel_type: rel_type.into(), target: RelatedTarget::Part(Arc::new(part)) };
        Self::new(element, vec![related])
    }

    /// A picture as markup, for the formats that a [`Picture`] does not have.
    pub fn of_picture(picture: &Picture) -> Self {
        let related = RelatedPart::image("rId1".into(), &picture.data, &picture.content_type);
        Self::new(picture_element("rId1", picture.crop, (0, 0)), vec![related])
    }

    /// The same picture with an SVG image, which programs that can read one show in place of the
    /// other.
    pub fn with_svg(&self, data: &Arc<[u8]>) -> Self {
        let (object, id) = self.with_image(data, ct::SVG);
        object.with_changes(|element| {
            let Some(blip) = element.child_mut(Ns::XDR, "blipFill").and_then(|fill| fill.child_mut(Ns::A, "blip")) else {
                return;
            };
            let mut changed = Blip::read(blip);
            changed.set_svg(Some(&id));
            *blip = changed.write();
        })
    }

    /// The same drawing with another chart, where it shows one.
    pub fn with_chart(&self, space: Element) -> Self {
        let mut made = self.clone();
        let mut related = Vec::clone(&self.related);
        let chart = related.iter_mut().find(|related| is_chart(&related.rel_type));
        if let Some(RelatedPart { id, rel_type, target: RelatedTarget::Part(part) }) = chart {
            let part = Arc::make_mut(part);
            let (uri, content_type, new_type) = chart_part(&space);
            if *rel_type != new_type {
                // It is a part of another type now. What was beside it was for the other one.
                let mut element = Element::clone(&self.element);
                if replace_frame(&mut element, id, &mut |frame| chart_frame(&space, id, Some(frame))) {
                    made.element = Arc::new(element);
                    made.alternate = None;
                }
                let used = used_relationships(&space);
                part.related.retain(|related| used.contains(&related.id));
                (part.uri, part.content_type, *rel_type) = (uri.into(), content_type.into(), new_type.into());
            }
            part.content = PartContent::Markup(Arc::new(space));
        }
        Self { related: Arc::new(related), ..made }
    }

    /// The same drawing with its markup changed. Inside of an `mc:AlternateContent` the choice for
    /// newer versions changes.
    pub fn with_changes(&self, change: impl FnOnce(&mut Element)) -> Self {
        let mut element = Element::clone(&self.element);
        let inner = if element.is(Ns::MC, "AlternateContent") {
            element.elements_mut().next().and_then(|choice| choice.elements_mut().next())
        } else {
            Some(&mut element)
        };
        inner.map(change);
        Self { element: Arc::new(element), ..self.clone() }
    }

    /// The same drawing with an image that a fill can show, and the relationship that leads to it. In
    /// a chart it is an image of the chart.
    pub fn with_image(&self, data: &Arc<[u8]>, content_type: &str) -> (Self, SmallStr) {
        let add = |related: &mut Vec<RelatedPart>| -> SmallStr {
            let id = free_id(related);
            related.push(RelatedPart::image(id.clone(), data, content_type));
            id
        };
        let mut related = Vec::clone(&self.related);
        let chart = related.iter_mut().find(|related| is_chart(&related.rel_type));
        let id = match chart {
            Some(RelatedPart { target: RelatedTarget::Part(part), .. }) => add(&mut Arc::make_mut(part).related),
            _ => add(&mut related),
        };
        (Self { related: Arc::new(related), ..self.clone() }, id)
    }

    /// The text of a shape.
    pub fn text(&self) -> Option<TextBody> {
        self.content().child_local("txBody").map(TextBody::read)
    }

    /// The same shape with another text.
    pub fn with_text(&self, text: &TextBody) -> Self {
        self.with_changes(|element| {
            let body = text.write(Ns::XDR, "txBody");
            if let Some(old) = element.child_mut(Ns::XDR, "txBody") {
                *old = body;
            } else {
                element.push(body);
            }
        })
    }

    /// Several drawings as one. Each comes with its place before it is turned, and `around` is the
    /// rectangle around all of them. Slicers cannot be in a group.
    pub fn group(members: &[(&Drawing, EmuRect)], around: EmuRect) -> Self {
        let [offset, extent] = rectangle(around);
        let [mut child_offset, mut child_extent] = rectangle(around);
        (child_offset.local, child_extent.local) = ("chOff".into(), "chExt".into());
        let transform = a("xfrm").with_children([offset, extent, child_offset, child_extent]);
        let mut element =
            xdr("grpSp").with_child(about("nvGrpSpPr", xdr("cNvGrpSpPr"))).with_child(xdr("grpSpPr").with_child(transform));
        let mut all = Vec::new();
        for (drawing, place) in members {
            let object = match &drawing.content {
                DrawingContent::Picture(picture) => Self::of_picture(picture),
                DrawingContent::Other(payload) => match payload.as_any().downcast_ref::<Self>() {
                    Some(object) => object.clone(),
                    None => continue,
                },
                DrawingContent::Slicer(_) | DrawingContent::Control(_) => continue,
            };
            let mut child = Element::clone(&object.element);
            // Every drawing counts its relationships from the beginning.
            let first = all.len();
            let id = |index: usize| -> SmallStr { format!("rId{}", first + index + 1).as_str().into() };
            child.visit_mut(&mut |element| {
                for attribute in element.attributes.iter_mut().filter(|attribute| attribute.ns == Ns::R) {
                    if let Some(index) = object.related.iter().position(|related| related.id == attribute.value) {
                        attribute.value = id(index);
                    }
                }
            });
            all.extend(
                object.related.iter().enumerate().map(|(index, related)| RelatedPart { id: id(index), ..related.clone() }),
            );
            update_properties(&mut child, drawing);
            set_place(&mut child, *place);
            element.push(child);
        }
        Self::new(element, all)
    }

    /// The drawings of a group that is at `place`, each with its name and its transform. Empty for
    /// what is not a group.
    pub fn ungroup(&self, place: Transform2D) -> Vec<(Self, Arc<str>, Transform2D)> {
        let group = self.content();
        if group.local != "grpSp" {
            return Vec::new();
        }
        let inner = group.child_local("grpSpPr").and_then(|properties| properties.child_local("xfrm")).map(Transform2D::read);
        let around = Transform2D { children: inner.and_then(|inner| inner.children), ..place };
        let is_shape = |element: &&Element| {
            matches!(&*element.local, "sp" | "cxnSp" | "pic" | "grpSp" | "graphicFrame" | "AlternateContent")
        };
        let members = group.elements().filter(is_shape).map(|element| {
            let mut used = Vec::new();
            element.visit(&mut |element| {
                used.extend(
                    element.attributes.iter().filter(|attribute| attribute.ns == Ns::R).map(|attribute| attribute.value.clone()),
                );
            });
            let related = self.related.iter().filter(|related| used.contains(&related.id)).cloned().collect();
            let object = Self::new(element.clone(), related);
            let shown = object.content();
            let transform = crate::drawings::transform_of(shown).map(Transform2D::read).unwrap_or_default();
            let name = crate::drawings::find_local(shown, "cNvPr").and_then(|about| about.shared("name"));
            (object.clone(), name.unwrap_or_else(|| "".into()), transform.out_of_group(&around))
        });
        members.collect()
    }
}

/// Sets the place of the markup of a shape in a group.
fn set_place(element: &mut Element, place: EmuRect) {
    if element.ns == Ns::MC {
        element.elements_mut().flat_map(Element::elements_mut).for_each(|child| set_place(child, place));
        return;
    }
    let holder = element.elements_mut().find(|child| matches!(&*child.local, "spPr" | "grpSpPr" | "xfrm"));
    let transform = match holder {
        Some(holder) if holder.local == "xfrm" => holder,
        Some(holder) => {
            if holder.child(Ns::A, "xfrm").is_none() {
                holder.children.insert(0, Node::Element(a("xfrm")));
            }
            match holder.child_mut(Ns::A, "xfrm") {
                Some(transform) => transform,
                None => return,
            }
        }
        None => return,
    };
    let is_place = |node: &Node| matches!(node, Node::Element(child) if matches!(&*child.local, "off" | "ext"));
    transform.children.retain(|node| !is_place(node));
    transform.children.splice(0..0, rectangle(place).map(Node::Element));
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_spreadsheet_core::drawing::{Anchor, DrawingContent};
    use ferroui_spreadsheet_core::Workbook;

    fn drawing(name: &str, object: DrawingObject, rotation: i32) -> Drawing {
        Drawing {
            id: 7,
            name: name.into(),
            description: "".into(),
            anchor: Anchor::Absolute { x: 0, y: 0, width: 952_500, height: 476_250 },
            rotation,
            flip_horizontal: false,
            flip_vertical: false,
            is_hidden: false,
            is_locked: true,
            is_printed: true,
            content: DrawingContent::Other(Arc::new(object)),
        }
    }

    fn object(drawing: &Drawing) -> &DrawingObject {
        let DrawingContent::Other(payload) = &drawing.content else { panic!("not markup") };
        payload.as_any().downcast_ref().expect("an object")
    }

    #[test]
    fn new_objects_are_valid_and_come_back_from_a_file() {
        let mut book = Workbook::default();
        let sheet = book.active_sheet;
        let data = Picture { data: Arc::from(*b"image"), content_type: "image/png".into(), crop: [10_000, 0, 0, 0] };
        let space = Element::new(Ns::C, "chartSpace")
            .with_child(Element::new(Ns::C, "chart").with_child(Element::new(Ns::C, "plotArea")));
        let objects = [
            ("Rectangle", DrawingObject::of_shape("roundRect", "one\n\ntwo")),
            ("TextBox", DrawingObject::text_box("text")),
            ("Connector", DrawingObject::connector("bentConnector3", (false, true))),
            ("Chart", DrawingObject::of_chart(space)),
            ("Picture", DrawingObject::of_picture(&data)),
        ];
        let all: Vec<Drawing> = objects.into_iter().map(|(name, object)| drawing(name, object, 0)).collect();
        for drawing in &all {
            let issues = ferroui_openxml::schema::validate(&object(drawing).element, 5);
            assert!(issues.is_empty(), "{}: {issues:?}", drawing.name);
        }
        let places = [0, 1, 2, 3, 4].map(|index| EmuRect::new(index * 952_500, 0, 952_500, 476_250));
        let members: Vec<_> = all.iter().zip(places).collect();
        let group = DrawingObject::group(&members, EmuRect::new(0, 0, 5 * 952_500, 476_250));
        assert_eq!(group.related.len(), 2);
        for drawing in all.iter().cloned().chain([drawing("Group", group, 0)]) {
            book.add_drawing(sheet, drawing).expect("a free worksheet");
        }
        let bytes = crate::write(&book, &crate::Source::default()).expect("a file");
        let (again, _) = crate::read(bytes).expect("a workbook");
        let drawings = &again.active().expect("a worksheet").drawings;
        assert_eq!(drawings.len(), 6);
        assert_eq!(object(&drawings[0]).text().expect("a text").text(), "one\n\ntwo");
        assert!(object(&drawings[3]).chart().is_some());
        let group = object(&drawings[5]);
        assert!(group.chart().is_some());
        // The group is twice as wide as it was.
        let place = Transform2D::new(EmuRect::new(0, 0, 10 * 952_500, 476_250));
        let members = group.ungroup(place);
        let names: Vec<&str> = members.iter().map(|(_, name, _)| &**name).collect();
        assert_eq!(
            names,
            ["Rectangle 1", "TextBox 1", "Connector 1", "Chart 1", "Picture 1"].map(|name| name.trim_end_matches(" 1"))
        );
        assert_eq!(members[1].2.bounds, EmuRect::new(2 * 952_500, 0, 2 * 952_500, 476_250));
        assert!(members[3].0.chart().is_some() && members[0].0.related.is_empty());
    }
}
