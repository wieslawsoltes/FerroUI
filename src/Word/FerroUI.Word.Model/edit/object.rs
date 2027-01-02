//! Pictures, shapes and text boxes: putting them into the text, and changing their size, their
//! place and their looks.

use super::{Action, Editor, Selection};
use crate::content::*;
use crate::props::*;
use crate::{Document, Position, Str, TextRange};
use ferroui_openxml::units::{EMU_PER_INCH, EMU_PER_TWIP};
use ferroui_openxml::{compatibility, Element, Ns};
use std::sync::Arc;

/// Names the vector image of an element that shows a picture, when it has none.
pub(crate) fn set_vector(blip: &mut Element, svg: u32) {
    let mut has_one = false;
    blip.visit(&mut |element| has_one |= &*element.local == "svgBlip");
    if has_one {
        return;
    }
    let vector = Element::new(Ns::ASVG, "svgBlip").with_attr_ns(Ns::R, "embed", svg.to_string());
    let extension = a("ext")
        .with_attr("uri", "{96DAC541-7B7A-43D3-8B79-37D633B846F1}")
        .with_child(vector);
    match blip.child_mut(Ns::A, "extLst") {
        Some(list) => list.push(extension),
        None => blip.push(a("extLst").with_child(extension)),
    }
}

/// A picture to put into the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// The index of its data, from [`Document::add_picture`].
    pub resource: u32,
    /// The same picture as a vector drawing.
    pub svg: Option<u32>,
    /// The size in EMU.
    pub width: i64,
    pub height: i64,
    pub name: String,
    pub description: String,
}

/// Where an object goes in the order of those that float.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObjectOrder {
    Front,
    Forward,
    Backward,
    Back,
    InFrontOfText,
    BehindText,
}

/// A place on the page an object is put to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Corner {
    TopLeft,
    Top,
    TopRight,
    Left,
    Middle,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Corner {
    /// How an object there is aligned to the margins.
    pub fn alignment(self) -> (AnchorAlign, AnchorAlign) {
        use AnchorAlign::{Bottom, Center, Left, Right, Top};
        match self {
            Self::TopLeft => (Left, Top),
            Self::Top => (Center, Top),
            Self::TopRight => (Right, Top),
            Self::Left => (Left, Center),
            Self::Middle => (Center, Center),
            Self::Right => (Right, Center),
            Self::BottomLeft => (Left, Bottom),
            Self::Bottom => (Center, Bottom),
            Self::BottomRight => (Right, Bottom),
        }
    }
}

impl Default for Anchor {
    fn default() -> Self {
        Self {
            behind_text: false,
            order: 251_658_240,
            locked: false,
            in_cell: true,
            allow_overlap: true,
            horizontal: (HorizontalBase::Column, Place::Offset(0)),
            vertical: (VerticalBase::Paragraph, Place::Offset(0)),
            wrap: TextWrap::None,
            distance: [114_300, 0, 114_300, 0],
            relative_width: None,
            relative_height: None,
        }
    }
}

pub(super) const PICTURE: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
pub(super) const SHAPE: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
pub(crate) const GROUP: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup";

fn a(local: &str) -> Element {
    Element::new(Ns::A, local)
}

fn wp(local: &str) -> Element {
    Element::new(Ns::WP, local)
}

fn extent(element: Element, width: i64, height: i64) -> Element {
    element
        .with_attr("cx", width.to_string())
        .with_attr("cy", height.to_string())
}

/// The transform of a shape at the origin.
fn transform(width: i64, height: i64) -> Element {
    a("xfrm")
        .with_child(a("off").with_attr("x", "0").with_attr("y", "0"))
        .with_child(extent(a("ext"), width, height))
}

fn preset(name: &str) -> Element {
    a("prstGeom").with_attr("prst", name).with_child(a("avLst"))
}

impl Drawing {
    /// A drawing in the line with something in its `a:graphicData`.
    pub fn graphic(
        name: &str,
        description: &str,
        size: (i64, i64),
        uri: &str,
        content: Element,
        stories: Vec<StoryId>,
    ) -> Self {
        let mut props = wp("docPr").with_attr("id", "0").with_attr("name", name);
        if !description.is_empty() {
            props.set_attr(Ns::NONE, "descr", description);
        }
        let data = a("graphicData").with_attr("uri", uri).with_child(content);
        let place = wp("inline")
            .with_attr("distT", "0")
            .with_attr("distB", "0")
            .with_attr("distL", "0")
            .with_attr("distR", "0")
            .with_child(extent(wp("extent"), size.0, size.1))
            .with_child(effect_extent([0; 4]))
            .with_child(props)
            .with_child(wp("cNvGraphicFramePr"))
            .with_child(a("graphic").with_child(data));
        let mut element = Element::new(Ns::W, "drawing").with_child(place);
        if uri == SHAPE {
            let choice = Element::new(Ns::MC, "Choice")
                .with_attr("Requires", "wps")
                .with_declaration(Ns::WPS)
                .with_child(element);
            element = Element::new(Ns::MC, "AlternateContent").with_child(choice);
        } else if uri == GROUP {
            // Programs that do not know the namespaces skip the group.
            let choice = Element::new(Ns::MC, "Choice")
                .with_attr("Requires", "wpg")
                .with_declaration(Ns::WPG)
                .with_declaration(Ns::WPS)
                .with_child(element);
            element = Element::new(Ns::MC, "AlternateContent").with_child(choice);
        }
        Self::from_element(element, stories)
    }

    /// A picture in the line.
    pub fn picture(picture: &Picture) -> Self {
        let pic = |local: &str| Element::new(Ns::PIC, local);
        let mut blip =
            a("blip").with_attr_ns(Ns::R, "embed", picture.resource.to_string().as_str());
        if let Some(svg) = picture.svg {
            set_vector(&mut blip, svg);
        }
        let element = pic("pic")
            .with_child(
                pic("nvPicPr")
                    .with_child(
                        pic("cNvPr")
                            .with_attr("id", "0")
                            .with_attr("name", picture.name.as_str()),
                    )
                    .with_child(
                        pic("cNvPicPr").with_child(a("picLocks").with_attr("noChangeAspect", "1")),
                    ),
            )
            .with_child(
                pic("blipFill")
                    .with_child(blip)
                    .with_child(a("stretch").with_child(a("fillRect"))),
            )
            .with_child(
                pic("spPr")
                    .with_child(transform(picture.width, picture.height))
                    .with_child(preset("rect")),
            );
        let mut drawing = Self::graphic(
            &picture.name,
            &picture.description,
            (picture.width, picture.height),
            PICTURE,
            element,
            Vec::new(),
        );
        drawing.edit(|place| {
            if let Some(frame) = place.child_mut(Ns::WP, "cNvGraphicFramePr") {
                frame.push(a("graphicFrameLocks").with_attr("noChangeAspect", "1"));
            }
        });
        drawing
    }

    /// A shape in the line. One with a story is a text box; `line` shapes have no area.
    pub fn shape(geometry: &str, size: (i64, i64), name: &str, look: &ShapeLook) -> Self {
        let wps = |local: &str| Element::new(Ns::WPS, local);
        let is_line = crate::outline::is_line(geometry);
        let mut shape = wps("wsp");
        shape.push(match (is_line, look.story) {
            (true, _) => wps("cNvCnPr"),
            (false, Some(_)) if look.style.is_none() => wps("cNvSpPr").with_attr("txBox", "1"),
            _ => wps("cNvSpPr"),
        });
        let mut props = wps("spPr")
            .with_child(transform(size.0, size.1))
            .with_child(preset(geometry));
        props.children.extend(
            look.props
                .iter()
                .cloned()
                .map(ferroui_openxml::xml::Node::Element),
        );
        shape.push(props);
        shape.children.extend(
            look.style
                .iter()
                .cloned()
                .map(ferroui_openxml::xml::Node::Element),
        );
        if let Some(story) = look.story {
            let content = Element::new(Ns::W, "txbxContent").with_child(story_element(story));
            shape.push(wps("txbx").with_child(content));
        }
        if !is_line {
            let fit = if look.fits_text {
                "spAutoFit"
            } else {
                "noAutofit"
            };
            shape.push(
                wps("bodyPr")
                    .with_attr("rot", "0")
                    .with_attr("vert", "horz")
                    .with_attr("wrap", if look.wraps { "square" } else { "none" })
                    .with_attr("lIns", "91440")
                    .with_attr("tIns", "45720")
                    .with_attr("rIns", "91440")
                    .with_attr("bIns", "45720")
                    .with_attr("anchor", if look.centered { "ctr" } else { "t" })
                    .with_attr("anchorCtr", "0")
                    .with_child(
                        a("prstTxWarp")
                            .with_attr("prst", "textNoShape")
                            .with_child(a("avLst")),
                    )
                    .with_child(a(fit)),
            );
        } else {
            shape.push(wps("bodyPr"));
        }
        let stories = look.story.into_iter().collect();
        Self::graphic(name, "", size, SHAPE, shape, stories)
    }

    /// The `wp:inline` or `wp:anchor`. Absent for drawings in the form of older programs.
    pub fn place(&self) -> Option<&Element> {
        let content = crate::docx::drawing_content(&self.element)?;
        (&*content.local == "drawing")
            .then(|| content.elements().next())
            .flatten()
    }

    /// Whether it is a shape that can have a text, which a line cannot.
    pub fn can_have_text(&self) -> bool {
        self.graphic_content().is_some_and(|content| {
            content.is(Ns::WPS, "wsp") && content.child(Ns::WPS, "cNvCnPr").is_none()
        })
    }

    /// Gives a shape without a text that of a story.
    fn add_text(&mut self, story: StoryId) {
        self.stories.push(story);
        self.edit(|place| {
            let shape = find_mut(place, &|element| element.is(Ns::WPS, "wsp"));
            let Some(shape) = shape else { return };
            let content = Element::new(Ns::W, "txbxContent").with_child(story_element(story));
            let text = Element::new(Ns::WPS, "txbx").with_child(content);
            let at = shape
                .elements()
                .position(|child| child.is(Ns::WPS, "bodyPr"))
                .unwrap_or(shape.children.len());
            shape
                .children
                .insert(at, ferroui_openxml::xml::Node::Element(text));
        });
    }

    /// The shape, the picture or the chart in the drawing.
    pub fn graphic_content(&self) -> Option<&Element> {
        self.place()?
            .child(Ns::A, "graphic")?
            .child(Ns::A, "graphicData")?
            .elements()
            .next()
    }

    /// A part of the shape or the picture: its properties (`spPr`), those of its text (`bodyPr`)
    /// or its picture (`blipFill`).
    pub fn part(&self, local: &str) -> Option<&Element> {
        let content = self.graphic_content()?;
        content.elements().find(|child| &*child.local == local)
    }

    /// Changes one of the parts that [`Drawing::part`] finds.
    pub fn edit_part(&mut self, local: &str, change: impl FnOnce(&mut Element)) -> bool {
        self.part(local).is_some()
            && self.edit(|place| {
                let content = place
                    .child_mut(Ns::A, "graphic")
                    .and_then(|graphic| graphic.child_mut(Ns::A, "graphicData"))
                    .and_then(|data| data.elements_mut().next());
                let part = content.and_then(|content| {
                    content.elements_mut().find(|child| &*child.local == local)
                });
                if let Some(part) = part {
                    change(part);
                }
            })
    }

    /// Replaces the fill, the outline or the effects of the shape. `names` are the elements
    /// that go, of which `new` is one.
    pub fn set_look(&mut self, names: &[&str], new: Option<Element>) -> bool {
        const ORDER: [&str; 16] = [
            "xfrm",
            "custGeom",
            "prstGeom",
            "noFill",
            "solidFill",
            "gradFill",
            "blipFill",
            "pattFill",
            "grpFill",
            "ln",
            "effectLst",
            "effectDag",
            "scene3d",
            "sp3d",
            "extLst",
            "ext",
        ];
        self.edit_part("spPr", |props| {
            use ferroui_openxml::xml::Node;
            let is_one = |node: &Node| {
                matches!(node, Node::Element(child) if names.contains(&&*child.local))
            };
            props.children.retain(|node| !is_one(node));
            let Some(new) = new else { return };
            let rank = |local: &str| ORDER.iter().position(|name| *name == local);
            let own = rank(&new.local);
            let behind = props.children.iter().position(
                |node| matches!(node, Node::Element(child) if rank(&child.local) > own),
            );
            let at = behind.unwrap_or(props.children.len());
            props.children.insert(at, Node::Element(new));
        })
    }

    /// Gives a shape a style of the theme, which is a `wps:style`.
    pub fn set_style(&mut self, style: Element) -> bool {
        let is_shape = self
            .graphic_content()
            .is_some_and(|content| content.is(Ns::WPS, "wsp"));
        is_shape
            && self.edit(|place| {
                use ferroui_openxml::xml::Node;
                let Some(shape) = find_mut(place, &|element| element.is(Ns::WPS, "wsp")) else {
                    return;
                };
                let is = |node: &Node, name: &str| {
                    matches!(node, Node::Element(child) if child.is(Ns::WPS, name))
                };
                shape.children.retain(|node| !is(node, "style"));
                let props = shape.children.iter().position(|node| is(node, "spPr"));
                let at = props.map_or(0, |index| index + 1);
                shape.children.insert(at, Node::Element(style));
            })
    }

    /// Whether the handles keep the height in proportion to the width.
    pub fn keeps_ratio(&self) -> bool {
        self.place().is_some_and(|place| {
            ["graphicFrameLocks", "picLocks", "spLocks"]
                .iter()
                .filter_map(|locks| place.descendant(Ns::A, locks))
                .any(|locks| locks.attr("noChangeAspect") == Some("1"))
        })
    }

    pub fn set_keeps_ratio(&mut self, on: bool) -> bool {
        self.edit(|place| {
            for (holder, name) in [
                ("cNvGraphicFramePr", "graphicFrameLocks"),
                ("cNvPicPr", "picLocks"),
                ("cNvSpPr", "spLocks"),
            ] {
                let Some(holder) = find_mut(place, &|element| &*element.local == holder) else {
                    continue;
                };
                if holder.child(Ns::A, name).is_none() {
                    holder
                        .children
                        .insert(0, ferroui_openxml::xml::Node::Element(a(name)));
                }
                if let Some(locks) = holder.child_mut(Ns::A, name) {
                    if on {
                        locks.set_attr(Ns::NONE, "noChangeAspect", "1");
                    } else {
                        locks.remove_attr(Ns::NONE, "noChangeAspect");
                    }
                }
            }
        })
    }

    /// Whether the drawing is a line, which has ends and no area.
    pub fn is_line(&self) -> bool {
        let content = self.graphic_content();
        content.is_some_and(|content| {
            content.child_local("cNvCnPr").is_some()
                || self
                    .part("spPr")
                    .and_then(|props| props.child(Ns::A, "prstGeom"))
                    .and_then(|geometry| geometry.attr("prst"))
                    .is_some_and(crate::outline::is_line)
        })
    }

    /// The brightness and the contrast of a picture, in thousandths of a percent.
    pub fn brightness(&self) -> (i32, i32) {
        let blip = self
            .place()
            .and_then(|place| place.descendant(Ns::A, "blip"));
        let level = blip.and_then(|blip| blip.child(Ns::A, "lum"));
        let value = |name| {
            level
                .and_then(|level| level.attr(name)?.parse().ok())
                .unwrap_or(0)
        };
        (value("bright"), value("contrast"))
    }

    pub fn set_brightness(&mut self, brightness: i32, contrast: i32) -> bool {
        self.edit(|place| {
            let Some(blip) = find_mut(place, &|element| element.is(Ns::A, "blip")) else {
                return;
            };
            blip.children.retain(|node| {
                !matches!(node, ferroui_openxml::xml::Node::Element(child)
                    if child.is(Ns::A, "lum"))
            });
            if (brightness, contrast) != (0, 0) {
                let level = a("lum")
                    .with_attr("bright", brightness.to_string())
                    .with_attr("contrast", contrast.to_string());
                blip.children
                    .insert(0, ferroui_openxml::xml::Node::Element(level));
            }
        })
    }

    /// Hides the drawing, or shows it again.
    pub fn set_hidden(&mut self, on: bool) -> bool {
        if self.place().is_none() {
            return self.edit_vml(&[("visibility", on.then(|| "hidden".to_owned()))]);
        }
        self.edit(|place| {
            if let Some(props) = place.child_mut(Ns::WP, "docPr") {
                match on {
                    true => props.set_attr(Ns::NONE, "hidden", "1"),
                    false => drop(props.remove_attr(Ns::NONE, "hidden")),
                }
            }
        })
    }

    /// Gives the drawing another name.
    pub fn rename(&mut self, name: &str) -> bool {
        self.edit(|place| {
            if let Some(props) = place.child_mut(Ns::WP, "docPr") {
                props.set_attr(Ns::NONE, "name", name);
            }
        })
    }

    /// Whether the drawing only decorates the page, so that there is nothing to say about it.
    pub fn is_decorative(&self) -> bool {
        let props = self.place().and_then(|place| place.child(Ns::WP, "docPr"));
        let mut is_on = false;
        if let Some(props) = props {
            props.visit(&mut |element| {
                is_on |= &*element.local == "decorative" && element.attr("val") == Some("1");
            });
        }
        is_on
    }

    pub fn set_decorative(&mut self, on: bool) -> bool {
        const URI: &str = "{C183D7F6-B498-43B3-948B-1728B52AA6E4}";
        self.edit(|place| {
            let Some(props) = place.child_mut(Ns::WP, "docPr") else {
                return;
            };
            if props.child(Ns::A, "extLst").is_none() {
                props.push(a("extLst"));
            }
            let Some(list) = props.child_mut(Ns::A, "extLst") else {
                return;
            };
            list.children.retain(|node| {
                !matches!(node, ferroui_openxml::xml::Node::Element(child)
                    if child.attr("uri") == Some(URI))
            });
            if on {
                let mark = Element::new(Ns::ADEC, "decorative").with_attr("val", "1");
                list.push(a("ext").with_attr("uri", URI).with_child(mark));
            }
            if list.children.is_empty() {
                props.children.retain(|node| {
                    !matches!(node, ferroui_openxml::xml::Node::Element(child)
                        if child.is(Ns::A, "extLst"))
                });
            }
        })
    }

    /// The index of the picture that is shown.
    pub fn picture_resource(&self) -> Option<u32> {
        let blip = self.place()?.descendant(Ns::A, "blip")?;
        blip.attr_ns(Ns::R, "embed")
            .or_else(|| blip.attr_ns(Ns::R, "link"))?
            .parse()
            .ok()
    }

    /// How far it is turned, in 60000ths of a degree.
    pub fn rotation(&self) -> i32 {
        self.graphic_content()
            .and_then(|content| content.descendant(Ns::A, "xfrm"))
            .and_then(|transform| transform.attr("rot")?.parse().ok())
            .unwrap_or(0)
    }

    /// Changes the `wp:inline` or `wp:anchor`, and reads the drawing again. What is there for
    /// older programs is dropped, as it would not be the same.
    pub fn edit(&mut self, change: impl FnOnce(&mut Element)) -> bool {
        let mut element = (*self.element).clone();
        let Some(place) = place_mut(&mut element) else {
            return false;
        };
        change(place);
        place_choices(&mut element);
        *self = Self::from_element(element, std::mem::take(&mut self.stories));
        true
    }

    /// Changes the style of a drawing in the form of older programs.
    fn edit_vml(&mut self, values: &[(&str, Option<String>)]) -> bool {
        let mut element = (*self.element).clone();
        let mut done = false;
        element.visit_mut(&mut |element| {
            let is_shape = element.ns == Ns::V
                && !matches!(&*element.local, "shapetype" | "formulas")
                && element.attr("style").is_some();
            if done || !is_shape {
                return;
            }
            done = true;
            let old = element.attr("style").unwrap_or_default().to_owned();
            let mut parts: Vec<String> = old
                .split(';')
                .filter(|part| {
                    let name = part.split(':').next().unwrap_or_default().trim();
                    !name.is_empty() && !values.iter().any(|(own, _)| *own == name)
                })
                .map(str::to_owned)
                .collect();
            for (name, value) in values {
                parts.extend(value.as_ref().map(|value| format!("{name}:{value}")));
            }
            element.set_attr(Ns::NONE, "style", parts.join(";"));
        });
        if done {
            *self = Self::from_element(element, std::mem::take(&mut self.stories));
        }
        done
    }

    /// Changes the size, in EMU.
    pub fn set_size(&mut self, width: i64, height: i64) -> bool {
        let (width, height) = (width.max(0), height.max(0));
        let (old_width, old_height) = (self.width, self.height);
        if self.place().is_none() {
            let points = |emu: i64| Some(format!("{:.2}pt", emu as f64 / 12_700.0));
            return self.edit_vml(&[("width", points(width)), ("height", points(height))]);
        }
        let changed = self.edit(|place| {
            if let Some(size) = place.child_mut(Ns::WP, "extent") {
                size.set_attr(Ns::NONE, "cx", width.to_string());
                size.set_attr(Ns::NONE, "cy", height.to_string());
            }
            if (width, height) != (old_width, old_height) {
                super::diagram::forget_shapes(place);
            }
            // A size that follows the page is a fixed one now.
            for (local, same) in [
                ("sizeRelH", width == old_width),
                ("sizeRelV", height == old_height),
            ] {
                if !same {
                    place.children.retain(|node| {
                        !matches!(node, ferroui_openxml::xml::Node::Element(child)
                            if child.is(Ns::WP14, local))
                    });
                }
            }
            if let Some(size) = shape_transform(place).and_then(|t| t.child_mut(Ns::A, "ext")) {
                size.set_attr(Ns::NONE, "cx", width.to_string());
                size.set_attr(Ns::NONE, "cy", height.to_string());
            }
        });
        if changed && self.rotation() != 0 {
            self.set_rotation(self.rotation());
        }
        changed
    }

    /// Turns the drawing, in 60000ths of a degree.
    pub fn set_rotation(&mut self, rotation: i32) -> bool {
        let rotation = rotation.rem_euclid(21_600_000);
        if self.place().is_none() {
            let degrees = format!("{}", f64::from(rotation) / 60_000.0);
            return self.edit_vml(&[("rotation", (rotation != 0).then_some(degrees))]);
        }
        // The box that is placed lies across when the drawing does; its middle stays where it is.
        let (was, is) = (lies_across(self.rotation()), lies_across(rotation));
        if let Some(anchor) = self.anchor.clone().filter(|_| was != is) {
            let half = (self.width - self.height) / 2;
            let half = if is { half } else { -half };
            let moved = |place: Place, by: i64| match place {
                Place::Offset(offset) => Place::Offset(offset + by),
                kept => kept,
            };
            let mut anchor = (*anchor).clone();
            anchor.horizontal.1 = moved(anchor.horizontal.1, half);
            anchor.vertical.1 = moved(anchor.vertical.1, -half);
            self.set_anchor(Some(&anchor));
        }
        let (width, height) = (self.width as f64, self.height as f64);
        let (base_width, base_height) = if is { (height, width) } else { (width, height) };
        self.edit(|place| {
            let Some(transform) = shape_transform(place) else {
                return;
            };
            if rotation == 0 {
                transform.remove_attr(Ns::NONE, "rot");
            } else {
                transform.set_attr(Ns::NONE, "rot", rotation.to_string());
            }
            // The corners that stick out of the box of the drawing take room too.
            let (sin, cos) = (f64::from(rotation) / 60_000.0).to_radians().sin_cos();
            let (sin, cos) = (sin.abs(), cos.abs());
            let around = |turned: f64, base: f64| ((turned - base) / 2.0).max(0.0).round() as i64;
            let x = around(width * cos + height * sin, base_width);
            let y = around(height * cos + width * sin, base_height);
            set_effect_extent(place, [x, y, x, y]);
        })
    }

    /// Mirrors the drawing.
    pub fn flip(&mut self, horizontal: bool) -> bool {
        self.edit(|place| {
            let name = if horizontal { "flipH" } else { "flipV" };
            if let Some(transform) = shape_transform(place) {
                let on = transform.attr(name) == Some("1");
                if on {
                    transform.remove_attr(Ns::NONE, name);
                } else {
                    transform.set_attr(Ns::NONE, name, "1");
                }
            }
        })
    }

    /// Lets the drawing float at a place, or puts it into the line.
    pub fn set_anchor(&mut self, anchor: Option<&Anchor>) -> bool {
        if self.place().is_none() {
            return self.set_vml_anchor(anchor);
        }
        self.edit(|place| {
            let mut new = match anchor {
                Some(anchor) => anchor_element(anchor),
                None => wp("inline")
                    .with_attr("distT", "0")
                    .with_attr("distB", "0")
                    .with_attr("distL", "0")
                    .with_attr("distR", "0"),
            };
            let take = |local: &str| place.child(Ns::WP, local).cloned();
            new.children.extend(
                [take("extent"), take("effectExtent")]
                    .into_iter()
                    .flatten()
                    .map(ferroui_openxml::xml::Node::Element),
            );
            if let Some(anchor) = anchor {
                new.push(wrap_element(&anchor.wrap));
            }
            let rest = [take("docPr"), take("cNvGraphicFramePr")];
            let graphic = place.child(Ns::A, "graphic").cloned();
            new.children.extend(
                rest.into_iter()
                    .chain([graphic])
                    .flatten()
                    .map(ferroui_openxml::xml::Node::Element),
            );
            if let Some(anchor) = anchor {
                for (local, value, size) in [
                    ("sizeRelH", "pctWidth", &anchor.relative_width),
                    ("sizeRelV", "pctHeight", &anchor.relative_height),
                ] {
                    if let Some((base, share)) = size {
                        new.push(
                            Element::new(Ns::WP14, local)
                                .with_attr("relativeFrom", base.clone())
                                .with_child(
                                    Element::new(Ns::WP14, value).with_text(share.to_string()),
                                ),
                        );
                    }
                }
            }
            *place = new;
        })
    }

    fn set_vml_anchor(&mut self, anchor: Option<&Anchor>) -> bool {
        const NAMES: [&str; 11] = [
            "position",
            "left",
            "top",
            "margin-left",
            "margin-top",
            "z-index",
            "mso-position-horizontal",
            "mso-position-vertical",
            "mso-position-horizontal-relative",
            "mso-position-vertical-relative",
            "mso-wrap-style",
        ];
        let mut values: Vec<(&str, Option<String>)> =
            NAMES.iter().map(|name| (*name, None)).collect();
        if let Some(anchor) = anchor {
            let mut set = |name: &str, value: String| {
                if let Some(slot) = values.iter_mut().find(|(own, _)| *own == name) {
                    slot.1 = Some(value);
                }
            };
            set("position", "absolute".into());
            let order = i64::from(anchor.order);
            let order = if anchor.behind_text {
                order - 503_316_480
            } else {
                order
            };
            set("z-index", order.to_string());
            let points = |emu: i64| format!("{:.2}pt", emu as f64 / 12_700.0);
            match anchor.horizontal.1 {
                Place::Align(align) => {
                    set("mso-position-horizontal", align.name().into());
                    set("margin-left", "0".into());
                }
                Place::Offset(offset) => set("margin-left", points(offset)),
                Place::Percent(_) => {}
            }
            match anchor.vertical.1 {
                Place::Align(align) => {
                    set("mso-position-vertical", align.name().into());
                    set("margin-top", "0".into());
                }
                Place::Offset(offset) => set("margin-top", points(offset)),
                Place::Percent(_) => {}
            }
            set(
                "mso-position-horizontal-relative",
                match anchor.horizontal.0 {
                    HorizontalBase::Margin => "margin",
                    HorizontalBase::Page => "page",
                    HorizontalBase::Character => "char",
                    HorizontalBase::LeftMargin | HorizontalBase::InsideMargin => "left-margin-area",
                    HorizontalBase::RightMargin | HorizontalBase::OutsideMargin => {
                        "right-margin-area"
                    }
                    HorizontalBase::Column => "text",
                }
                .into(),
            );
            set(
                "mso-position-vertical-relative",
                match anchor.vertical.0 {
                    VerticalBase::Margin => "margin",
                    VerticalBase::Page => "page",
                    VerticalBase::Line => "line",
                    VerticalBase::TopMargin | VerticalBase::InsideMargin => "top-margin-area",
                    VerticalBase::BottomMargin | VerticalBase::OutsideMargin => {
                        "bottom-margin-area"
                    }
                    VerticalBase::Paragraph => "text",
                }
                .into(),
            );
        }
        self.edit_vml(&values)
    }

    /// Cuts off the edges of a picture: thousandths of a percent of its size, from the left, the
    /// top, the right and the bottom. The size of the drawing changes so that the picture keeps
    /// its scale.
    pub fn set_crop(&mut self, crop: [i32; 4]) -> bool {
        let old = self.crop();
        let share = |one: i32, two: i32| (f64::from(100_000 - one - two) / 100_000.0).max(0.001);
        let width = self.width as f64 / share(old[0], old[2]) * share(crop[0], crop[2]);
        let height = self.height as f64 / share(old[1], old[3]) * share(crop[1], crop[3]);
        let changed = self.edit(|place| {
            let Some(fill) = find_mut(place, &|element| &*element.local == "blipFill") else {
                return;
            };
            fill.children.retain(|node| {
                !matches!(node, ferroui_openxml::xml::Node::Element(child)
                    if child.is(Ns::A, "srcRect"))
            });
            let mut rect = a("srcRect");
            for (name, value) in ["l", "t", "r", "b"].into_iter().zip(crop) {
                if value != 0 {
                    rect.set_attr(Ns::NONE, name, value.to_string());
                }
            }
            let at = fill
                .elements()
                .position(|child| child.is(Ns::A, "blip"))
                .map_or(0, |at| at + 1);
            fill.children
                .insert(at, ferroui_openxml::xml::Node::Element(rect));
        });
        changed && self.set_size(width.round() as i64, height.round() as i64)
    }

    /// What is cut off the edges of the picture.
    pub fn crop(&self) -> [i32; 4] {
        let rect = self
            .place()
            .and_then(|place| place.descendant(Ns::A, "srcRect"));
        ["l", "t", "r", "b"].map(|name| {
            rect.and_then(|rect| rect.attr(name)?.parse().ok())
                .unwrap_or(0)
        })
    }

    pub(super) fn set_id(&mut self, id: u32) {
        self.edit(|place| {
            if let Some(props) = place.child_mut(Ns::WP, "docPr") {
                props.set_attr(Ns::NONE, "id", id.to_string());
            }
        });
    }

    fn id(&self) -> Option<u32> {
        self.place()?
            .child(Ns::WP, "docPr")?
            .attr("id")?
            .parse()
            .ok()
    }
}

/// What a new shape looks like.
#[derive(Clone, Debug, Default)]
pub struct ShapeLook {
    /// The fill, the outline and the effects, as `a:spPr` has them.
    pub props: Vec<Element>,
    /// `wps:style`.
    pub style: Option<Element>,
    pub story: Option<StoryId>,
    /// The height follows the text.
    pub fits_text: bool,
    pub wraps: bool,
    /// The text is in the middle of the height.
    pub centered: bool,
}

impl ShapeLook {
    /// A shape in the first accent colour of the theme.
    pub fn accent() -> Self {
        let scheme = |name: &str| a("schemeClr").with_attr("val", name);
        let reference = |local: &str, index: &str| a(local).with_attr("idx", index);
        let style = Element::new(Ns::WPS, "style")
            .with_child(
                reference("lnRef", "2")
                    .with_child(scheme("accent1").with_child(a("shade").with_attr("val", "15000"))),
            )
            .with_child(reference("fillRef", "1").with_child(scheme("accent1")))
            .with_child(reference("effectRef", "0").with_child(scheme("accent1")))
            .with_child(reference("fontRef", "minor").with_child(scheme("lt1")));
        Self {
            style: Some(style),
            wraps: true,
            centered: true,
            ..Self::default()
        }
    }

    /// A line in the first accent colour of the theme.
    pub fn line(arrow: bool) -> Self {
        let mut look = Self::accent();
        if let Some(style) = &mut look.style {
            let scheme = |name: &str| a("schemeClr").with_attr("val", name);
            let reference = |local: &str, index: &str, color: &str| {
                a(local).with_attr("idx", index).with_child(scheme(color))
            };
            *style = Element::new(Ns::WPS, "style")
                .with_child(reference("lnRef", "1", "accent1"))
                .with_child(reference("fillRef", "0", "accent1"))
                .with_child(reference("effectRef", "0", "accent1"))
                .with_child(reference("fontRef", "minor", "tx1"));
        }
        if arrow {
            look.props
                .push(a("ln").with_child(a("tailEnd").with_attr("type", "triangle")));
        }
        look
    }

    /// A white box with a thin black outline.
    pub fn text_box(story: StoryId) -> Self {
        let fill = a("solidFill").with_child(a("schemeClr").with_attr("val", "lt1"));
        let outline = a("ln")
            .with_attr("w", "6350")
            .with_child(a("solidFill").with_child(a("prstClr").with_attr("val", "black")));
        Self {
            props: vec![fill, outline],
            story: Some(story),
            wraps: true,
            ..Self::default()
        }
    }

    /// Text without a box around it.
    pub fn plain_text(story: StoryId) -> Self {
        Self {
            props: vec![a("noFill"), a("ln").with_child(a("noFill"))],
            story: Some(story),
            fits_text: true,
            ..Self::default()
        }
    }
}

fn find_mut<'e>(
    element: &'e mut Element,
    fits: &dyn Fn(&Element) -> bool,
) -> Option<&'e mut Element> {
    if fits(element) {
        return Some(element);
    }
    element
        .elements_mut()
        .find_map(|child| find_mut(child, fits))
}

/// The `wp:inline` or `wp:anchor` in a `w:drawing`, or in a choice of an `mc:AlternateContent`.
fn place_in(element: &mut Element) -> Option<&mut Element> {
    if element.ns == Ns::MC {
        let drawing = element
            .elements_mut()
            .find(|child| child.is(Ns::W, "drawing"));
        return place_in(drawing?);
    }
    element
        .is(Ns::W, "drawing")
        .then(|| element.elements_mut().next())?
}

/// Whether the model knows what one of the choices of an `mc:AlternateContent` needs.
fn is_choice_known(element: &Element) -> bool {
    compatibility::select(element, crate::docx::understands)
        .is_some_and(|chosen| !chosen.is(Ns::MC, "Fallback"))
}

/// The `wp:inline` or `wp:anchor` of an element that is shown. What is there for older programs is
/// taken out, unless it is what is shown.
fn place_mut(element: &mut Element) -> Option<&mut Element> {
    if !element.is(Ns::MC, "AlternateContent") {
        return place_in(element);
    }
    if !is_choice_known(element) {
        return place_in(element.child_mut(Ns::MC, "Fallback")?);
    }
    element.children.retain(|node| {
        !matches!(node, ferroui_openxml::xml::Node::Element(child)
            if child.is(Ns::MC, "Fallback"))
    });
    element.elements_mut().find_map(place_in)
}

/// Gives the place and the size of what is shown for older programs to the choices that are not
/// known, such as a map.
fn place_choices(element: &mut Element) {
    if !element.is(Ns::MC, "AlternateContent") || is_choice_known(element) {
        return;
    }
    let shown = element.child_mut(Ns::MC, "Fallback").and_then(place_in);
    let Some(shown) = shown.cloned() else { return };
    let choices = element
        .elements_mut()
        .filter(|child| child.is(Ns::MC, "Choice"));
    for place in choices.filter_map(place_in) {
        let mut moved = shown.clone();
        for name in ["cNvGraphicFramePr", "graphic"] {
            let own = place.child_local(name).cloned();
            let there = moved.elements_mut().find(|child| child.local == *name);
            if let Some((own, there)) = own.zip(there) {
                *there = own;
            }
        }
        *place = moved;
    }
}

/// The `a:xfrm` of the shape or the picture of a drawing.
pub(super) fn shape_transform(place: &mut Element) -> Option<&mut Element> {
    let content = place
        .child_mut(Ns::A, "graphic")?
        .child_mut(Ns::A, "graphicData")?
        .elements_mut()
        .next()?;
    if content.is(Ns::W14, "contentPart") {
        return content.child_mut(Ns::W14, "xfrm");
    }
    content
        .elements_mut()
        .find(|child| matches!(&*child.local, "spPr" | "grpSpPr"))?
        .child_mut(Ns::A, "xfrm")
}

/// Whether a drawing with a rotation, in 60,000ths of a degree, lies more across than upright.
/// Word 2010 and later place such a drawing by a box with its width and height exchanged.
pub fn lies_across(rotation: i32) -> bool {
    (45 * 60_000..135 * 60_000).contains(&rotation.rem_euclid(180 * 60_000))
}

fn effect_extent(sides: [i64; 4]) -> Element {
    let mut element = wp("effectExtent");
    for (name, value) in ["l", "t", "r", "b"].into_iter().zip(sides) {
        element.set_attr(Ns::NONE, name, value.to_string());
    }
    element
}

fn set_effect_extent(place: &mut Element, sides: [i64; 4]) {
    if let Some(known) = place.child_mut(Ns::WP, "effectExtent") {
        *known = effect_extent(sides);
        return;
    }
    let at = place
        .elements()
        .position(|child| child.is(Ns::WP, "extent"))
        .map_or(0, |at| at + 1);
    place.children.insert(
        at,
        ferroui_openxml::xml::Node::Element(effect_extent(sides)),
    );
}

/// A `wp:anchor` with its place, up to the size of the drawing.
fn anchor_element(anchor: &Anchor) -> Element {
    let flag = |on: bool| if on { "1" } else { "0" };
    let [left, top, right, bottom] = anchor.distance;
    let place = |local: &str, base: &str, place: Place, share: &str, paper: i64| {
        let position = |content: Element| {
            wp(local)
                .with_attr("relativeFrom", base)
                .with_child(content)
        };
        let offset = |offset: i64| position(wp("posOffset").with_text(offset.to_string()));
        match place {
            Place::Offset(place) => offset(place),
            Place::Align(align) => position(wp("align").with_text(align.name())),
            // Older programs get the place that it is at on letter paper.
            Place::Percent(part) => {
                let choice = Element::new(Ns::WP14, share).with_text(part.to_string());
                Element::new(Ns::MC, "AlternateContent")
                    .with_child(
                        Element::new(Ns::MC, "Choice")
                            .with_attr("Requires", "wp14")
                            .with_declaration(Ns::WP14)
                            .with_child(position(choice)),
                    )
                    .with_child(
                        Element::new(Ns::MC, "Fallback")
                            .with_child(offset(paper * i64::from(part) / 100_000)),
                    )
            }
        }
    };
    wp("anchor")
        .with_attr("distT", top.to_string())
        .with_attr("distB", bottom.to_string())
        .with_attr("distL", left.to_string())
        .with_attr("distR", right.to_string())
        .with_attr("simplePos", "0")
        .with_attr("relativeHeight", anchor.order.to_string())
        .with_attr("behindDoc", flag(anchor.behind_text))
        .with_attr("locked", flag(anchor.locked))
        .with_attr("layoutInCell", flag(anchor.in_cell))
        .with_attr("allowOverlap", flag(anchor.allow_overlap))
        .with_child(wp("simplePos").with_attr("x", "0").with_attr("y", "0"))
        .with_child(place(
            "positionH",
            anchor.horizontal.0.name(),
            anchor.horizontal.1,
            "pctPosHOffset",
            7_772_400,
        ))
        .with_child(place(
            "positionV",
            anchor.vertical.0.name(),
            anchor.vertical.1,
            "pctPosVOffset",
            10_058_400,
        ))
}

fn wrap_element(wrap: &TextWrap) -> Element {
    match wrap {
        TextWrap::None => wp("wrapNone"),
        TextWrap::TopBottom => wp("wrapTopAndBottom"),
        TextWrap::Square(side) => wp("wrapSquare").with_attr("wrapText", side.name()),
        TextWrap::Tight {
            side,
            through,
            contour,
        } => {
            let point = |local: &str, (x, y): (i32, i32)| {
                wp(local)
                    .with_attr("x", x.to_string())
                    .with_attr("y", y.to_string())
            };
            let usual = [(0, 0), (0, 21_600), (21_600, 21_600), (21_600, 0), (0, 0)];
            let points: &[(i32, i32)] = if contour.is_empty() { &usual } else { contour };
            let mut polygon = wp("wrapPolygon").with_attr("edited", "0");
            for (index, place) in points.iter().enumerate() {
                let local = if index == 0 { "start" } else { "lineTo" };
                polygon.push(point(local, *place));
            }
            wp(if *through { "wrapThrough" } else { "wrapTight" })
                .with_attr("wrapText", side.name())
                .with_child(polygon)
        }
    }
}

impl Document {
    /// The drawing at a place.
    pub fn drawing_at(&self, position: &Position) -> Option<&Drawing> {
        let object = self
            .paragraph(position)?
            .object_at(position.offset as usize)?;
        match &**object {
            Object::Drawing(drawing) => Some(drawing),
            _ => None,
        }
    }

    /// The place of the drawing whose text a story is.
    pub fn drawing_of(&self, text: StoryId) -> Option<Position> {
        let has = |(_, object): &(Position, Arc<Object>)| matches!(&**object, Object::Drawing(drawing) if drawing.stories.contains(&text));
        self.stories()
            .filter(|(id, _)| *id != text)
            .find_map(|(id, _)| self.drawings(id).into_iter().find(has))
            .map(|(position, _)| position)
    }

    /// The drawings of a story with their places.
    pub fn drawings(&self, id: StoryId) -> Vec<(Position, Arc<Object>)> {
        let Some(story) = self.story(id) else {
            return Vec::new();
        };
        story
            .paragraphs(&story.first(), &story.last())
            .flat_map(|(path, paragraph)| {
                paragraph
                    .spans()
                    .filter_map(|(start, run)| {
                        let object = run.content.object()?;
                        matches!(**object, Object::Drawing(_))
                            .then(|| (Position::new(id, path.clone(), start), object.clone()))
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }
}

impl Editor {
    /// The place of the object that is selected alone.
    pub fn selected_object(&self) -> Option<Position> {
        let range = self.selection.range();
        let single =
            range.start.path == range.end.path && range.end.offset == range.start.offset + 1;
        (single && self.document.drawing_at(&range.start).is_some()).then_some(range.start)
    }

    pub(super) fn free_drawing(&self) -> u32 {
        self.document
            .shown_stories()
            .into_iter()
            .flat_map(|story| self.document.drawings(story))
            .filter_map(|(_, object)| match &*object {
                Object::Drawing(drawing) => drawing.id(),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            + 1
    }

    fn all_anchors(&self) -> Vec<(Position, u32, bool)> {
        self.document
            .shown_stories()
            .into_iter()
            .flat_map(|story| self.document.drawings(story))
            .filter_map(|(place, object)| match &*object {
                Object::Drawing(drawing) => {
                    let anchor = drawing.anchor.as_ref()?;
                    Some((place, anchor.order, anchor.behind_text))
                }
                _ => None,
            })
            .collect()
    }

    /// Puts a drawing at the caret and selects it. One that floats is anchored to the start of
    /// the paragraph.
    pub fn insert_drawing(&mut self, mut drawing: Drawing, action: Action) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        let id = self.free_drawing();
        drawing.set_id(id);
        // Several that are named by what they are have to be told apart.
        if matches!(&*drawing.name, "Chart" | "Diagram" | "Picture") {
            let name = format!("{} {id}", drawing.name);
            drawing.rename(&name);
        }
        if let Some(anchor) = &drawing.anchor {
            let top = self.all_anchors().iter().map(|(_, order, _)| *order).max();
            let order = top.map_or(anchor.order, |top| top.saturating_add(1024));
            let anchor = Anchor {
                order,
                ..(**anchor).clone()
            };
            drawing.set_anchor(Some(&anchor));
        }
        let props = Arc::new(RunProps {
            no_proof: Some(true),
            ..RunProps::default()
        });
        self.change(action, |editor| {
            let mut at = editor.selection.range().start;
            if drawing.anchor.is_none() {
                editor.delete_selected();
                at = editor.selection.focus.clone();
            }
            let end = editor.put_object(&at, Object::Drawing(drawing), &props);
            editor.selection = Selection::new(at, end);
        });
        true
    }

    /// A size in EMU, made smaller where it is wider than the text at the caret or higher than a
    /// page.
    pub(super) fn fitted(&self, (own_width, own_height): (i64, i64)) -> (i64, i64) {
        let at = self.selection.range().start;
        let room = i64::from(self.text_width(&at)) * EMU_PER_TWIP;
        let section = self.document.section_at(match at.story {
            StoryId::BODY => at.path.block as usize,
            _ => usize::MAX,
        });
        let (size, margins) = (section.size(), section.page_margins());
        let height = size.height - margins.top.abs() - margins.bottom.abs();
        let height = i64::from(height.max(720)) * EMU_PER_TWIP;
        let scale = (room as f64 / own_width.max(1) as f64)
            .min(height as f64 / own_height.max(1) as f64)
            .min(1.0);
        let scaled = |length: i64| (length as f64 * scale).round() as i64;
        (scaled(own_width), scaled(own_height))
    }

    /// Puts a picture at the caret, made smaller where it is wider than the text.
    pub fn insert_picture(&mut self, mut picture: Picture) -> bool {
        (picture.width, picture.height) = self.fitted((picture.width, picture.height));
        self.insert_drawing(Drawing::picture(&picture), Action::InsertPicture)
    }

    /// Adds the data of a picture to the document.
    pub fn add_picture(&mut self, content_type: &str, data: impl Into<Arc<[u8]>>) -> u32 {
        self.document.add_picture(content_type, data)
    }

    /// Adds a part that an object refers to.
    pub fn add_part(
        &mut self,
        relationship: &str,
        stem: &str,
        extension: &str,
        content_type: &str,
        data: impl Into<Arc<[u8]>>,
    ) -> u32 {
        self.document
            .add_part(relationship, stem, extension, content_type, data)
    }

    /// Puts a shape over the text at the paragraph of the caret. A text box gets the caret.
    pub fn insert_shape(
        &mut self,
        geometry: &str,
        size: (i64, i64),
        anchor: &Anchor,
        with_text: bool,
    ) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        let in_box = self.story().kind == StoryKind::TextBox;
        self.change(Action::InsertShape, |editor| {
            let is_line = crate::outline::is_line(geometry);
            let (look, name) = if with_text {
                let story = editor.document.add_story(Story::empty(StoryKind::TextBox));
                (ShapeLook::text_box(story), "Text Box")
            } else if is_line {
                (ShapeLook::line(geometry != "line"), "Connector")
            } else {
                (ShapeLook::accent(), "Shape")
            };
            let preset = if geometry == "lineArrow" {
                "straightConnector1"
            } else {
                geometry
            };
            let number = editor.free_drawing();
            let mut drawing = Drawing::shape(preset, size, &format!("{name} {number}"), &look);
            if !in_box {
                drawing.set_anchor(Some(anchor));
            }
            editor.insert_drawing(drawing, Action::InsertShape);
            if let Some(story) = look.story {
                editor.selection = Selection::at(editor.document.start_of(story));
            }
        });
        true
    }

    /// Gives the shape at a place a text, if it has none, and sets the caret into it. In a group
    /// it is the one that is selected in it.
    pub fn open_shape_text(&mut self, at: &Position) -> bool {
        let Some(drawing) = self.document.drawing_at(at) else {
            return false;
        };
        let member = self.selected_members().filter(|(place, _)| place == at);
        let member = member.and_then(|(_, members)| members.last().cloned());
        let own = match &member {
            Some(path) => drawing.member(path),
            None => Some(drawing.clone()),
        };
        let Some(drawing) = own else { return false };
        if let Some(story) = drawing.stories.first() {
            let start = self.document.start_of(*story);
            self.set_caret(start);
            return true;
        }
        if self.read_only || !drawing.can_have_text() {
            return false;
        }
        self.change(Action::Object, |editor| {
            let story = Story {
                kind: StoryKind::TextBox,
                blocks: vec![Arc::new(Block::Paragraph(Paragraph {
                    props: Arc::new(ParagraphProps {
                        justification: Some(Justification::Center),
                        ..ParagraphProps::default()
                    }),
                    ..Paragraph::default()
                }))],
            };
            let story = editor.document.add_story(story);
            editor.change_drawing(at, |drawing| match member {
                Some(path) => {
                    drawing.change_member(&path, |drawing| drawing.add_text(story));
                }
                None => drawing.add_text(story),
            });
            editor.selection = Selection::at(editor.document.start_of(story));
        });
        true
    }

    /// Changes the drawing at a place.
    pub fn change_drawing(&mut self, at: &Position, change: impl FnOnce(&mut Drawing)) -> bool {
        let range = TextRange {
            start: at.clone(),
            end: at.with_offset(at.offset as usize + 1),
        };
        let Some(mut drawing) = self.document.drawing_at(at).cloned() else {
            return false;
        };
        if self.read_only || !self.can_edit(&range) {
            return false;
        }
        change(&mut drawing);
        let object = Content::Object(Arc::new(Object::Drawing(drawing)));
        let offset = at.offset as usize;
        self.change(Action::Object, |editor| {
            editor.update_paragraph(at.story, &at.path, |paragraph| {
                paragraph.change_runs(offset..offset + 1, &mut |run| {
                    run.content = object.clone();
                });
            });
        });
        true
    }

    /// Lets the drawing at a place float, or puts it into the line, and selects it.
    pub fn set_object_wrap(&mut self, at: &Position, wrap: Option<(TextWrap, bool)>) -> bool {
        let Some(drawing) = self.document.drawing_at(at) else {
            return false;
        };
        let new = wrap.map(|(wrap, behind_text)| {
            let old = drawing.anchor.as_deref().cloned();
            let usual = || Anchor {
                order: self
                    .all_anchors()
                    .iter()
                    .map(|(_, order, _)| *order)
                    .max()
                    .map_or(251_658_240, |order| order.saturating_add(1024)),
                ..Anchor::default()
            };
            Anchor {
                wrap,
                behind_text,
                ..old.unwrap_or_else(usual)
            }
        });
        self.change_drawing(at, |drawing| {
            drawing.set_anchor(new.as_ref());
        })
    }

    /// Moves a floating drawing: to another place of the page, and with `to` into another
    /// paragraph. Returns its new place in the text.
    pub fn move_object(
        &mut self,
        at: &Position,
        to: Option<&Position>,
        horizontal: (HorizontalBase, Place),
        vertical: (VerticalBase, Place),
    ) -> Option<Position> {
        let old = self.document.drawing_at(at)?.anchor.clone()?;
        let anchor = Anchor {
            horizontal,
            vertical,
            ..(*old).clone()
        };
        let moves = to.filter(|to| to.path != at.path && !old.locked);
        if self.read_only || moves.is_some_and(|to| to.story != at.story) {
            return None;
        }
        self.change(Action::Object, |editor| {
            if !editor.change_drawing(at, |drawing| {
                drawing.set_anchor(Some(&anchor));
            }) {
                return None;
            }
            let Some(to) = moves else {
                return Some(at.clone());
            };
            let end = at.with_offset(at.offset as usize + 1);
            let piece = editor
                .paragraph_at(at)?
                .slice(at.offset as usize..end.offset as usize);
            editor.cut(&TextRange {
                start: at.clone(),
                end,
            });
            let start = to.with_offset(0);
            let behind = editor.put_piece(&start, &piece);
            editor.selection = Selection::new(start.clone(), behind);
            Some(start)
        })
    }

    /// Changes which of the floating drawings is over the others.
    pub fn order_object(&mut self, at: &Position, order: ObjectOrder) -> bool {
        let Some(own) = self
            .document
            .drawing_at(at)
            .and_then(|drawing| drawing.anchor.clone())
        else {
            return false;
        };
        let mut others: Vec<(Position, u32)> = self
            .all_anchors()
            .into_iter()
            .filter(|(place, _, behind)| place != at && *behind == own.behind_text)
            .map(|(place, order, _)| (place, order))
            .collect();
        others.sort_by_key(|(_, order)| *order);
        let mut anchor = (*own).clone();
        let mut swap = None;
        match order {
            ObjectOrder::InFrontOfText => anchor.behind_text = false,
            ObjectOrder::BehindText => anchor.behind_text = true,
            ObjectOrder::Front => {
                if let Some((_, top)) = others.last() {
                    anchor.order = anchor.order.max(top.saturating_add(1024));
                }
            }
            ObjectOrder::Back => {
                if let Some((_, low)) = others.first() {
                    anchor.order = anchor.order.min(low.saturating_sub(1024));
                }
            }
            ObjectOrder::Forward => {
                if let Some((place, next)) = others.iter().find(|(_, order)| *order >= own.order) {
                    swap = Some((place.clone(), own.order));
                    anchor.order = (*next).max(own.order + 1);
                }
            }
            ObjectOrder::Backward => {
                let before = others.iter().rev().find(|(_, order)| *order <= own.order);
                if let Some((place, next)) = before {
                    swap = Some((place.clone(), own.order.max(next + 1)));
                    anchor.order = *next;
                }
            }
        }
        if anchor == *own && swap.is_none() {
            return false;
        }
        self.change(Action::Object, |editor| {
            editor.change_drawing(at, |drawing| {
                drawing.set_anchor(Some(&anchor));
            });
            if let Some((place, order)) = swap {
                let other = editor
                    .document
                    .drawing_at(&place)
                    .and_then(|drawing| drawing.anchor.as_deref().cloned());
                if let Some(other) = other {
                    editor.change_drawing(&place, |drawing| {
                        drawing.set_anchor(Some(&Anchor { order, ..other }));
                    });
                }
            }
        });
        true
    }

    /// Shows another picture in the drawing at a place. Its size follows, within the width it
    /// has.
    pub fn replace_picture(&mut self, at: &Position, picture: &Picture) -> bool {
        self.change_chosen(at, |drawing| {
            if drawing.picture_resource().is_none() {
                return;
            }
            let width = drawing.width;
            let height = width as f64 * picture.height as f64 / picture.width.max(1) as f64;
            let height = height as i64;
            drawing.edit(|place| {
                let blip = find_mut(place, &|element| element.is(Ns::A, "blip"));
                if let Some(blip) = blip {
                    blip.set_attr(Ns::R, "embed", picture.resource.to_string());
                    blip.remove_attr(Ns::R, "link");
                    blip.children.clear();
                    if let Some(svg) = picture.svg {
                        set_vector(blip, svg);
                    }
                }
                let fill = find_mut(place, &|element| &*element.local == "blipFill");
                if let Some(fill) = fill {
                    fill.children.retain(|node| {
                        !matches!(node, ferroui_openxml::xml::Node::Element(child)
                            if child.is(Ns::A, "srcRect"))
                    });
                }
            });
            drawing.set_size(width, height.max(EMU_PER_INCH / 100));
        })
    }

    /// Describes the drawing at a place for people who cannot see it. In a group it is what is
    /// selected in it.
    pub fn describe_object(&mut self, at: &Position, text: &str) -> bool {
        self.change_chosen(at, |drawing| {
            let text: Str = text.into();
            drawing.edit(|place| {
                if let Some(props) = place.child_mut(Ns::WP, "docPr") {
                    if text.is_empty() {
                        props.remove_attr(Ns::NONE, "descr");
                    } else {
                        props.set_attr(Ns::NONE, "descr", text.clone());
                    }
                }
            });
        })
    }
}
