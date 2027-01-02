//! Ink: drawings with the strokes of a pen, each in a part of its own (InkML).

use super::fragment::shifted;
use super::group::{pair, Bounds};
use super::{Action, Editor};
use crate::content::*;
use crate::{Document, Position, Resource, TextRange};
use ferroui_openxml::ink::{self, Ink, InkPoint, InkShape, InkStroke, InkTip, EMU_PER_INK_UNIT};
use ferroui_openxml::{compatibility, ct, rel, Element, Ns};

/// The most strokes that new ones are added to. Every change writes all strokes of its drawing.
pub const MOST_STROKES: usize = 64;

/// How far to the right, or down, a place moves with the drawing, in units of ink.
fn units(emu: i64) -> i32 {
    (emu as f64 / EMU_PER_INK_UNIT as f64).round() as i32
}

/// The place of ink in its frame (`w14:xfrm`).
fn bounds_of(content: &Element) -> Bounds {
    let transform = content.child(Ns::W14, "xfrm");
    transform.map(Bounds::read).unwrap_or_default()
}

impl Drawing {
    /// Ink in the line from the index of its part.
    pub fn ink(resource: u32, size: (i64, i64), name: &str) -> Self {
        let w14 = |local: &str| Element::new(Ns::W14, local);
        let names = w14("nvContentPartPr").with_children([
            w14("cNvPr").with_attr("id", "0").with_attr("name", ""),
            w14("cNvContentPartPr"),
        ]);
        let frame = w14("xfrm").with_children([
            pair("off", ["x", "y"], [0, 0]),
            pair("ext", ["cx", "cy"], [size.0, size.1]),
        ]);
        let content = w14("contentPart")
            .with_attr("bwMode", "auto")
            .with_attr_ns(Ns::R, "id", resource.to_string())
            .with_children([names, frame]);
        let needs = ink::requirement();
        Self::graphic(name, "", size, &needs.uri(), content, Vec::new()).as_ink()
    }

    /// The drawing in a choice for the programs that know ink.
    pub(super) fn as_ink(&self) -> Self {
        let drawing = (*self.element).clone();
        let element = compatibility::alternate(ink::requirement(), drawing, None);
        Self::from_element(element, Vec::new())
    }

    fn ink_content(&self) -> Option<&Element> {
        let content = self.graphic_content()?;
        content.is(Ns::W14, "contentPart").then_some(content)
    }

    /// Whether it shows the strokes of a pen.
    pub fn is_ink(&self) -> bool {
        self.ink_content().is_some()
    }
}

impl Document {
    /// The strokes of the part that a `w14:contentPart` leads to.
    pub fn ink_of(&self, content: &Element) -> Option<Ink> {
        let resource = content.attr_ns(Ns::R, "id")?.parse().ok()?;
        let (data, _) = self.resource_data(resource)?;
        Ink::read(&Element::parse_bytes(&data).ok()?)
    }

    /// The strokes of a drawing as they are seen, with places from the corner of its frame on.
    pub fn ink_in(&self, drawing: &Drawing) -> Option<Ink> {
        let content = drawing.ink_content()?;
        let mut ink = self.ink_of(content)?;
        let ([left, top, ..], own) = ink.bounds().zip(ink.size())?;
        let frame = Bounds {
            rect: [0.0, 0.0, drawing.width as f64, drawing.height as f64],
            ..bounds_of(content)
        };
        let scale = (frame.rect[2] / own.0 as f64, frame.rect[3] / own.1 as f64);
        let (middle, unit) = (frame.middle(), EMU_PER_INK_UNIT as f64);
        let (sin, cos) = (f64::from(frame.rotation) / 60_000.0)
            .to_radians()
            .sin_cos();
        let flip = |by: f64, is_flipped: bool| if is_flipped { -by } else { by };
        let place = |point: &InkPoint| {
            let x = f64::from(point.x - left) * unit * scale.0 - middle.0;
            let y = f64::from(point.y - top) * unit * scale.1 - middle.1;
            let (x, y) = (flip(x, frame.flips.0), flip(y, frame.flips.1));
            let (x, y) = (x * cos - y * sin, x * sin + y * cos);
            InkPoint {
                x: ((x + middle.0) / unit).round() as i32,
                y: ((y + middle.1) / unit).round() as i32,
                ..*point
            }
        };
        for stroke in &mut ink.strokes {
            stroke.points = stroke.points.iter().map(place).collect();
        }
        Some(ink)
    }

    fn add_ink(&mut self, ink: &Ink) -> u32 {
        let package = self.package_mut();
        let uri = package.free_uri("/word/ink/ink", "xml");
        package.add_part(&uri, ct::INK, ink.to_element().to_part());
        self.add_resource(Resource {
            relationship: rel::CUSTOM_XML.into(),
            target: uri.into(),
            external: false,
        })
    }

    /// The places of all drawings that are ink.
    fn inks(&self) -> Vec<Position> {
        let stories = self.shown_stories().into_iter();
        let drawings = stories.flat_map(|story| self.drawings(story));
        let inks = drawings.filter(
            |(_, object)| matches!(&**object, Object::Drawing(drawing) if drawing.is_ink()),
        );
        inks.map(|(at, _)| at).collect()
    }

    /// Ink for programs that do not know it: a shape for each stroke, in the markup of Word 97.
    pub(crate) fn ink_for_older(&self, drawing: &Drawing) -> Option<Element> {
        let ink = self.ink_in(drawing)?;
        let v = |local: &str| Element::new(Ns::V, local);
        let points = |emu: i64| format!("{:.2}pt", emu as f64 / 12_700.0);
        let (width, height) = (units(drawing.width).max(1), units(drawing.height).max(1));
        let size = format!("{width},{height}");
        let shapes = ink.strokes.iter().map(|stroke| {
            let brush = &*stroke.brush;
            let [red, green, blue] = brush.color;
            let color = format!("#{red:02x}{green:02x}{blue:02x}");
            // Without a way to mix the colors, a text marker is pale.
            let opacity = brush.opacity * if brush.is_highlighter { 0.5 } else { 1.0 };
            let shape = v("shape")
                .with_attr(
                    "style",
                    format!("position:absolute;left:0;top:0;width:{width};height:{height}"),
                )
                .with_attr("coordsize", size.as_str())
                .with_attr("path", path_of(stroke));
            if stroke_is_line(stroke) {
                let mut line = v("stroke").with_attr("endcap", "round");
                if opacity < 1.0 {
                    line.set_attr(Ns::NONE, "opacity", format!("{opacity:.2}"));
                }
                let width = brush.width.max(brush.height).round() as i64 * EMU_PER_INK_UNIT;
                shape
                    .with_attr("filled", "f")
                    .with_attr("strokecolor", color)
                    .with_attr("strokeweight", points(width))
                    .with_child(line)
            } else {
                let shape = shape
                    .with_attr("fillcolor", color)
                    .with_attr("stroked", "f");
                match opacity < 1.0 {
                    true => {
                        shape.with_child(v("fill").with_attr("opacity", format!("{opacity:.2}")))
                    }
                    false => shape,
                }
            }
        });
        let style = format!(
            "width:{};height:{}",
            points(drawing.width),
            points(drawing.height)
        );
        let group = v("group")
            .with_attr(
                "id",
                format!("Ink {}", drawing.name.trim_start_matches("Ink ")),
            )
            .with_attr("style", style)
            .with_attr("coordorigin", "0,0")
            .with_attr("coordsize", size.as_str())
            .with_children(shapes);
        let mut older =
            Drawing::from_element(Element::new(Ns::W, "pict").with_child(group), Vec::new());
        if let Some(anchor) = &drawing.anchor {
            older.set_anchor(Some(anchor));
        }
        Some((*older.element).clone())
    }
}

fn stroke_is_line(stroke: &InkStroke) -> bool {
    stroke.brush.tip == InkTip::Ellipse
}

/// The path of a stroke in the markup of Word 97.
fn path_of(stroke: &InkStroke) -> String {
    use std::fmt::Write;
    let mut path = String::new();
    if stroke_is_line(stroke) {
        for (index, point) in stroke.points.iter().enumerate() {
            let command = match index {
                0 => "m",
                1 => "l",
                _ => ",",
            };
            _ = write!(path, "{command}{},{}", point.x, point.y);
        }
        if let [only] = &stroke.points[..] {
            _ = write!(path, "l{},{}", only.x, only.y);
        }
        path.push('e');
        return path;
    }
    let areas = match stroke.shape() {
        InkShape::Areas(areas) => areas,
        InkShape::Line { points, .. } => vec![points],
    };
    for area in areas {
        for (index, (x, y)) in area.iter().enumerate() {
            let command = match index {
                0 => "m",
                1 => "l",
                _ => ",",
            };
            _ = write!(path, "{command}{},{}", x.round(), y.round());
        }
        path.push('x');
    }
    path.push('e');
    path
}

impl Editor {
    /// Puts ink over the text at the paragraph of a place, and returns where it is then. `corner`
    /// is the place of its first unit from the start of the column and of the paragraph, in EMU.
    /// The selection stays as it is.
    pub fn insert_ink(&mut self, at: &Position, corner: (i64, i64), ink: &Ink) -> Option<Position> {
        let start = at.with_offset(0);
        if !self.can_edit(&TextRange::new(start.clone(), start.clone())) {
            return None;
        }
        let ([left, top, ..], size) = ink.bounds().zip(ink.size())?;
        let offset =
            |corner: i64, first: i32| Place::Offset(corner + i64::from(first) * EMU_PER_INK_UNIT);
        let anchor = Anchor {
            horizontal: (HorizontalBase::Column, offset(corner.0, left)),
            vertical: (VerticalBase::Paragraph, offset(corner.1, top)),
            wrap: TextWrap::None,
            ..Anchor::default()
        };
        let selection = self.selection.clone();
        self.change(Action::Ink, |editor| {
            let resource = editor.document.add_ink(ink);
            let name = format!("Ink {}", editor.free_drawing());
            let mut drawing = Drawing::ink(resource, size, &name);
            drawing.set_anchor(Some(&anchor));
            editor.selection = super::Selection::at(start.clone());
            editor.insert_drawing(drawing, Action::Ink);
            let moved =
                |place: &Position| match place.path == start.path && place.story == start.story {
                    true => place.with_offset(place.offset as usize + 1),
                    false => place.clone(),
                };
            let (anchor, focus) = (moved(&selection.anchor), moved(&selection.focus));
            editor.selection = super::Selection::new(anchor, focus);
        });
        Some(start)
    }

    /// Gives the drawing at a place other strokes, with places from the corner of its frame on. The
    /// frame gets their size. Without strokes the drawing goes.
    pub fn set_ink(&mut self, at: &Position, ink: &Ink) -> bool {
        let range = TextRange {
            start: at.clone(),
            end: at.with_offset(at.offset as usize + 1),
        };
        let drawing = self
            .document
            .drawing_at(at)
            .filter(|drawing| drawing.is_ink());
        let Some(drawing) = drawing.cloned().filter(|_| self.can_edit(&range)) else {
            return false;
        };
        let Some(([left, top, ..], size)) = ink.bounds().zip(ink.size()) else {
            return self.change(Action::Ink, |editor| {
                let left = editor.cut(&range);
                let place = |place: &Position| match place.story == at.story {
                    true => shifted(place, &range, &left),
                    false => place.clone(),
                };
                let selection = &editor.selection;
                let (anchor, focus) = (place(&selection.anchor), place(&selection.focus));
                editor.selection = super::Selection::new(anchor, focus);
                true
            });
        };
        self.change(Action::Ink, |editor| {
            let resource = editor.document.add_ink(ink);
            let name = drawing.name.clone();
            let mut new = Drawing::ink(resource, size, &name);
            let anchor = drawing.anchor.as_deref().map(|anchor| {
                let moved = |place: Place, by: i32| match place {
                    Place::Offset(offset) => {
                        Place::Offset(offset + i64::from(by) * EMU_PER_INK_UNIT)
                    }
                    place => place,
                };
                Anchor {
                    horizontal: (anchor.horizontal.0, moved(anchor.horizontal.1, left)),
                    vertical: (anchor.vertical.0, moved(anchor.vertical.1, top)),
                    ..anchor.clone()
                }
            });
            new.set_anchor(anchor.as_ref());
            let names = drawing
                .place()
                .and_then(|place| place.child(Ns::WP, "docPr"));
            new.edit(|place| {
                if let Some((own, names)) = place.child_mut(Ns::WP, "docPr").zip(names) {
                    own.clone_from(names);
                }
            });
            editor.change_drawing(at, |old| *old = new);
            true
        })
    }

    /// Erases in the ink at a place: whole strokes, or the parts of them in a circle. The middle
    /// of the circle counts from the corner of the frame, and all is in units of ink. What is erased
    /// one after another is one step to undo, until [`end_typing`](Self::end_typing).
    pub fn erase_ink(
        &mut self,
        at: &Position,
        middle: (f64, f64),
        radius: f64,
        is_whole: bool,
    ) -> bool {
        let drawing = self.document.drawing_at(at);
        let ink = drawing.and_then(|drawing| self.document.ink_in(drawing));
        let Some(mut ink) = ink else { return false };
        ink.erase(middle, radius, is_whole)
            && self.change(Action::Ink, |editor| {
                let is_changed = editor.set_ink(at, &ink);
                if let Some(step) = editor.open.as_mut().filter(|_| is_changed) {
                    step.join(0, false);
                }
                is_changed
            })
    }

    /// Takes all ink out of the document, and returns how many drawings went.
    pub fn delete_ink(&mut self) -> usize {
        let inks = self.document.inks();
        if inks.is_empty() || self.read_only {
            return 0;
        }
        self.change(Action::Ink, |editor| {
            // From the end, so that the places of the others stay.
            let gone = inks
                .iter()
                .rev()
                .filter(|at| editor.set_ink(at, &Ink::default()));
            gone.count()
        })
    }

    pub fn has_ink(&self) -> bool {
        !self.document.inks().is_empty()
    }

    pub(super) fn count_ink(&self) -> usize {
        self.document.inks().len()
    }
}
