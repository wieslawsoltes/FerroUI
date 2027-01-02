//! Pictures, shapes and text boxes.

use super::{Destination, Reader};
use crate::content::Place as Spot;
use crate::content::*;
use crate::edit::object::GROUP;
use crate::edit::{Picture, ShapeLook};
use crate::exchange::{bitmap_file, picture_info, placeable_metafile};
use crate::outline::{is_line, Outline};
use crate::props::{AnchorAlign, TextDirection};
use ferroui_openxml::units::{format_hex_color, EMU_PER_TWIP};
use ferroui_openxml::xml::Node;
use ferroui_openxml::{Element, Ns};

/// The data of a picture while it is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Format {
    #[default]
    Unknown,
    /// The data says what it is.
    Known,
    Metafile,
    /// A bitmap without the head of a file.
    Bitmap,
}

#[derive(Debug, Default)]
pub(super) struct PictureEntry {
    format: Format,
    pub data: Vec<u8>,
    /// The first digit of a byte.
    half: Option<u8>,
    size: [i32; 2],
    goal: [i32; 2],
    scale: [Option<i32>; 2],
    /// Twips cut off: left, top, right, bottom.
    crop: [i32; 4],
    pub props: Vec<(String, String)>,
}

/// A picture of the document that has no place yet.
#[derive(Clone, Debug)]
pub(super) struct Loaded {
    resource: u32,
    /// The size of the whole picture in EMU.
    size: [i64; 2],
    /// Thousandths of a percent.
    crop: [i32; 4],
    name: String,
    description: String,
    link: Option<Hyperlink>,
}

/// The link of a shape or a picture that its properties tell.
fn link_of(prop: impl Fn(&str) -> Option<String>) -> Option<Hyperlink> {
    let given = |name: &str| prop(name).filter(|text| !text.trim().is_empty());
    let (target, anchor) = (given("hlsrc"), given("hlloc"));
    (target.is_some() || anchor.is_some()).then(|| Hyperlink {
        target: target.map(Into::into),
        anchor: anchor.map(Into::into),
        tooltip: given("wzTooltip").map(Into::into),
        history: Some(true),
        ..Hyperlink::default()
    })
}

/// A shape while it is read.
#[derive(Debug, Default)]
pub(super) struct ShapeEntry {
    /// Twips from the base: left, top, right, bottom.
    rect: [i32; 4],
    order: i32,
    base: (Option<HorizontalBase>, Option<VerticalBase>),
    wrap: i32,
    wrap_side: i32,
    is_behind: bool,
    is_locked: bool,
    pub props: Vec<(String, String)>,
    pub name: String,
    pub picture: Option<Loaded>,
    pub story: Option<StoryId>,
    pub is_group: bool,
    /// The shapes in a group, with their places in the units of the group.
    children: Vec<([f64; 4], ShapeEntry)>,
}

const MAX_SIZE: i64 = 360_000 * 1000;

/// The digits of data in hexadecimal. Anything else among them is left out.
pub(super) fn add_hex(text: &[u8], half: &mut Option<u8>, data: &mut Vec<u8>) {
    data.reserve(text.len() / 2);
    for byte in text {
        let digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            b'A'..=b'F' => byte - b'A' + 10,
            _ => continue,
        };
        match half.take() {
            Some(high) => data.push(high << 4 | digit),
            None => *half = Some(digit),
        }
    }
}

impl Reader {
    pub(super) fn picture_word(&mut self, word: &str, value: Option<i32>) -> bool {
        let number = value.unwrap_or(0);
        let picture = &mut self.picture;
        let twips = number.clamp(-500_000, 500_000);
        match word {
            "pngblip" | "jpegblip" | "emfblip" => picture.format = Format::Known,
            "wmetafile" => picture.format = Format::Metafile,
            "dibitmap" => picture.format = Format::Bitmap,
            "picw" => picture.size[0] = number.max(0),
            "pich" => picture.size[1] = number.max(0),
            "picwgoal" => picture.goal[0] = twips.max(0),
            "pichgoal" => picture.goal[1] = twips.max(0),
            "picscalex" => picture.scale[0] = Some(number.clamp(1, 100_000)),
            "picscaley" => picture.scale[1] = Some(number.clamp(1, 100_000)),
            "piccropl" => picture.crop[0] = twips,
            "piccropt" => picture.crop[1] = twips,
            "piccropr" => picture.crop[2] = twips,
            "piccropb" => picture.crop[3] = twips,
            _ => return false,
        }
        true
    }

    pub(super) fn picture_text(&mut self, text: &[u8]) {
        add_hex(text, &mut self.picture.half, &mut self.picture.data);
    }

    /// Puts the picture that was read into the document.
    pub(super) fn load_picture(&mut self, entry: PictureEntry) -> Option<Loaded> {
        let data = match entry.format {
            Format::Metafile => {
                // Hundredths of a millimetre, where there are no twips.
                let side = |index: usize| match entry.goal[index] {
                    0 => (f64::from(entry.size[index]) * 0.566_93) as i32,
                    goal => goal,
                };
                placeable_metafile(&entry.data, side(0), side(1))
            }
            Format::Bitmap => bitmap_file(&entry.data)?,
            _ => entry.data,
        };
        let info = picture_info(&data)?;
        let natural = [info.width, info.height];
        let size = [0, 1].map(|index| {
            let goal = match entry.goal[index] {
                0 => natural[index],
                goal => i64::from(goal) * EMU_PER_TWIP,
            };
            let scale = i64::from(entry.scale[index].unwrap_or(100));
            (goal * scale / 100).clamp(1, MAX_SIZE)
        });
        // What is cut off is measured before the picture is scaled.
        let crop = [0, 1, 2, 3].map(|side| {
            let goal = match entry.goal[side % 2] {
                0 => natural[side % 2] / EMU_PER_TWIP,
                goal => i64::from(goal),
            };
            let share = i64::from(entry.crop[side]) * 100_000 / goal.max(1);
            share.clamp(-1_000_000, 99_000) as i32
        });
        let prop = |name: &str| {
            let found = entry.props.iter().find(|(known, _)| known == name);
            found.map(|(_, value)| value.clone()).unwrap_or_default()
        };
        let resource = self.document.add_picture(info.content_type, data);
        Some(Loaded {
            resource,
            size,
            crop: valid_crop(crop),
            name: prop("wzName"),
            description: prop("wzDescription"),
            link: link_of(|name| Some(prop(name))),
        })
    }

    /// Adds a picture to the text.
    pub(super) fn add_picture(&mut self, picture: &Loaded) {
        let mut drawing = picture_drawing(picture, None);
        if let Some(link) = &picture.link {
            self.document.link_drawing(&mut drawing, Some(link));
        }
        self.add_object(Object::Drawing(drawing));
    }

    pub(super) fn shape_word(&mut self, word: &str, value: Option<i32>) -> bool {
        let number = value.unwrap_or(0);
        let twips = number.clamp(-500_000, 500_000);
        let Some(shape) = self.shapes.last_mut() else {
            return false;
        };
        match word {
            "shpleft" | "dpx" => shape.rect[0] = twips,
            "shptop" | "dpy" => shape.rect[1] = twips,
            "shpright" => shape.rect[2] = twips,
            "shpbottom" => shape.rect[3] = twips,
            "dpxsize" => shape.rect[2] = shape.rect[0] + twips,
            "dpysize" => shape.rect[3] = shape.rect[1] + twips,
            "shpz" | "dodhgt" => shape.order = number,
            "shpbxpage" | "dobxpage" => shape.base.0 = Some(HorizontalBase::Page),
            "shpbxmargin" | "dobxmargin" => shape.base.0 = Some(HorizontalBase::Margin),
            "shpbxcolumn" | "dobxcolumn" => shape.base.0 = Some(HorizontalBase::Column),
            "shpbypage" | "dobypage" => shape.base.1 = Some(VerticalBase::Page),
            "shpbymargin" | "dobymargin" => shape.base.1 = Some(VerticalBase::Margin),
            "shpbypara" | "dobypara" => shape.base.1 = Some(VerticalBase::Paragraph),
            "shpwr" => shape.wrap = number,
            "shpwrk" => shape.wrap_side = number,
            "shpfblwtxt" => shape.is_behind = number != 0,
            "shplockanchor" => shape.is_locked = true,
            "shpbxignore" | "shpbyignore" | "shpfhdr" | "shplid" => {}
            _ => return false,
        }
        true
    }

    /// Puts a shape where it belongs: into its group or into the text.
    pub(super) fn end_shape(&mut self) {
        let Some(shape) = self.shapes.pop() else {
            return;
        };
        if self.in_background {
            if let Some(color) = shape.color("fillColor") {
                let color = format_hex_color(color);
                let element = Element::new(Ns::W, "background").with_attr_ns(Ns::W, "color", color);
                self.document.background = Some(element.into());
                self.settings().set_flag("displayBackgroundShape", true);
            }
            return;
        }
        if let Some(group) = self.shapes.last_mut().filter(|parent| parent.is_group) {
            let place = ["relLeft", "relTop", "relRight", "relBottom"];
            let place = place.map(|name| shape.number(name).unwrap_or(0) as f64);
            if group.children.len() < 10_000 {
                group.children.push((place, shape));
            }
            return;
        }
        if !matches!(self.state.place, Destination::Text) {
            return;
        }
        let link = link_of(|name| shape.prop(name).map(str::to_owned));
        if let Some(mut drawing) = shape.whole_drawing() {
            if let Some(link) = &link {
                self.document.link_drawing(&mut drawing, Some(link));
            }
            self.add_object(Object::Drawing(drawing));
        }
    }
}

/// Keeps a part of the picture, however much a file cuts off.
fn valid_crop(mut crop: [i32; 4]) -> [i32; 4] {
    for side in [0, 1] {
        if i64::from(crop[side]) + i64::from(crop[side + 2]) > 99_000 {
            (crop[side], crop[side + 2]) = (0, 0);
        }
    }
    crop
}

/// A picture in the line. `size` is the one of the part that is left of it.
fn picture_drawing(picture: &Loaded, size: Option<[i64; 2]>) -> Drawing {
    let whole = match size {
        Some(size) => [0, 1].map(|side| {
            let left = 100_000 - i64::from(picture.crop[side] + picture.crop[side + 2]);
            (size[side] * 100_000 / left.max(1000)).clamp(1, MAX_SIZE)
        }),
        None => picture.size,
    };
    let mut drawing = Drawing::picture(&Picture {
        resource: picture.resource,
        svg: None,
        width: whole[0],
        height: whole[1],
        name: if picture.name.is_empty() {
            "Picture".into()
        } else {
            picture.name.clone()
        },
        description: picture.description.clone(),
    });
    if picture.crop != [0; 4] {
        drawing.set_crop(picture.crop);
    }
    drawing
}

/// Puts drawings into one. The places are those of their corners in the group.
fn group_drawing(
    name: &str,
    description: &str,
    size: [i64; 2],
    turn: i32,
    parts: Vec<([i64; 2], Drawing)>,
) -> Drawing {
    let a = |local: &str| Element::new(Ns::A, local);
    let wpg = |local: &str| Element::new(Ns::WPG, local);
    let pair = |local: &str, names: [&str; 2], values: [i64; 2]| {
        a(local)
            .with_attr(names[0], values[0].to_string())
            .with_attr(names[1], values[1].to_string())
    };
    let place = a("xfrm")
        .with_child(pair("off", ["x", "y"], [0, 0]))
        .with_child(pair("ext", ["cx", "cy"], size))
        .with_child(pair("chOff", ["x", "y"], [0, 0]))
        .with_child(pair("chExt", ["cx", "cy"], size));
    let mut group = wpg("wgp")
        .with_child(wpg("cNvGrpSpPr"))
        .with_child(wpg("grpSpPr").with_child(place));
    let mut stories = Vec::new();
    for (index, (at, drawing)) in parts.into_iter().enumerate() {
        let Some(mut part) = drawing.graphic_content().cloned() else {
            continue;
        };
        let transform = part
            .elements_mut()
            .find(|child| &*child.local == "spPr")
            .and_then(|props| props.child_mut(Ns::A, "xfrm"));
        if let Some(corner) = transform.and_then(|transform| transform.child_mut(Ns::A, "off")) {
            *corner = pair("off", ["x", "y"], at);
        }
        if part.is(Ns::WPS, "wsp") {
            let names = Element::new(Ns::WPS, "cNvPr")
                .with_attr("id", (index + 1).to_string())
                .with_attr("name", &*drawing.name);
            part.children.insert(0, Node::Element(names));
        }
        stories.extend(drawing.stories);
        group.push(part);
    }
    let size = (size[0], size[1]);
    let mut drawing = Drawing::graphic(name, description, size, GROUP, group, stories);
    if turn != 0 {
        drawing.set_rotation(turn);
    }
    drawing
}

impl ShapeEntry {
    fn prop(&self, name: &str) -> Option<&str> {
        self.props
            .iter()
            .rev()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.trim())
    }

    fn number(&self, name: &str) -> Option<i64> {
        let number = self.prop(name)?.parse::<i64>().ok()?;
        Some(number.clamp(-MAX_SIZE * 4, MAX_SIZE * 4))
    }

    fn flag(&self, name: &str) -> Option<bool> {
        self.number(name).map(|number| number != 0)
    }

    /// A colour, whose lowest part is the red.
    fn color(&self, name: &str) -> Option<[u8; 3]> {
        let number = self.number(name)?;
        let part = |shift: u32| (number >> shift & 0xFF) as u8;
        Some([part(0), part(8), part(16)])
    }

    /// The drawing of the shape. A group is one drawing with the shapes of all groups in it.
    fn whole_drawing(self) -> Option<Drawing> {
        let limit = MAX_SIZE as f64;
        let rect = self.rect.map(|side| f64::from(side) * EMU_PER_TWIP as f64);
        let [left, top, right, bottom] = rect.map(|side| side.clamp(-limit, limit) as i64);
        let size = [(right - left).max(0), (bottom - top).max(0)];
        let anchor = self.anchor().map(|mut anchor| {
            if let Spot::Offset(offset) = &mut anchor.horizontal.1 {
                *offset = left;
            }
            if let Spot::Offset(offset) = &mut anchor.vertical.1 {
                *offset = top;
            }
            anchor
        });
        let mut drawing = if self.is_group {
            let name = self.prop("wzName").unwrap_or("Group").to_owned();
            let text = self.prop("wzDescription").unwrap_or_default().to_owned();
            let turn = self.turn();
            let parts = self.parts([0.0, 0.0, size[0] as f64, size[1] as f64]);
            if parts.is_empty() {
                return None;
            }
            group_drawing(&name, &text, size, turn, parts)
        } else {
            self.drawing(size)?
        };
        if let Some(anchor) = &anchor {
            drawing.set_anchor(Some(anchor));
        }
        Some(drawing)
    }

    /// 60000ths of a degree; a shape has 65536ths.
    fn turn(&self) -> i32 {
        let turn = self.number("rotation").unwrap_or(0);
        (turn * 60_000 / 65_536 % 21_600_000) as i32
    }

    /// The shapes of a group, each with its place in EMU.
    fn parts(self, rect: [f64; 4]) -> Vec<([i64; 2], Drawing)> {
        let mut parts = Vec::new();
        let mut open = vec![(rect, self)];
        while let Some((rect, mut shape)) = open.pop() {
            if shape.is_group {
                let names = ["groupLeft", "groupTop", "groupRight", "groupBottom"];
                let inner = names.map(|name| shape.number(name).unwrap_or(0) as f64);
                let scale = |side: usize| {
                    let size = inner[side + 2] - inner[side];
                    if size == 0.0 {
                        1.0
                    } else {
                        (rect[side + 2] - rect[side]) / size
                    }
                };
                let scales = [scale(0), scale(1)];
                for (place, child) in shape.children.drain(..).rev() {
                    let place = [0, 1, 2, 3].map(|side| {
                        rect[side % 2] + (place[side] - inner[side % 2]) * scales[side % 2]
                    });
                    open.push((place, child));
                }
                continue;
            }
            let limit = MAX_SIZE as f64;
            let rect = rect.map(|side| side.clamp(-limit, limit) as i64);
            let size = [rect[2] - rect[0], rect[3] - rect[1]].map(|side| side.max(0));
            if let Some(drawing) = shape.drawing(size) {
                parts.push(([rect[0], rect[1]], drawing));
            }
        }
        parts
    }

    fn drawing(&self, size: [i64; 2]) -> Option<Drawing> {
        let (width, height) = (size[0], size[1]);
        let mut drawing = if let Some(picture) = &self.picture {
            let mut picture = picture.clone();
            let crop = |name: &str| {
                let part = self.number(name).unwrap_or(0) as f64 / 65_536.0;
                (part * 100_000.0).clamp(-1_000_000.0, 99_000.0) as i32
            };
            let crop = [
                "cropFromLeft",
                "cropFromTop",
                "cropFromRight",
                "cropFromBottom",
            ]
            .map(crop);
            if crop != [0; 4] {
                picture.crop = valid_crop(crop);
            }
            if let Some(text) = self.prop("wzDescription") {
                picture.description = text.to_owned();
            }
            if let Some(name) = self.prop("wzName") {
                picture.name = name.to_owned();
            }
            let size = (width > 0 && height > 0).then_some(size);
            picture_drawing(&picture, size)
        } else {
            let geometry = shape_name(self.number("shapeType").unwrap_or(0));
            let outline = match geometry {
                Some(_) => None,
                None => self.outline(),
            };
            let free = self.story.is_some() || outline.is_some();
            let geometry = geometry.or(free.then_some("rect"))?;
            let name = self.prop("wzName").unwrap_or(match self.story {
                Some(_) => "Text Box",
                None => "Shape",
            });
            let look = ShapeLook {
                props: self.look(is_line(geometry)),
                style: None,
                story: self.story,
                fits_text: self.flag("fFitShapeToText") == Some(true),
                wraps: self.number("WrapText") != Some(2),
                centered: self.number("anchorText") == Some(1),
            };
            let mut drawing = Drawing::shape(geometry, (width, height), name, &look);
            self.set_margins(&mut drawing);
            let direction = match self.number("txflTextFlow") {
                Some(1) => Some(TextDirection::TbRlV),
                Some(2) => Some(TextDirection::BtLr),
                Some(3 | 5) => Some(TextDirection::TbRl),
                _ => None,
            };
            if let Some(direction) = direction {
                crate::figures::set_direction(&mut drawing, direction);
            }
            if let Some(outline) = outline {
                drawing.edit_part("spPr", |props| {
                    if let Some(known) = props.child_mut(Ns::A, "prstGeom") {
                        *known = outline.to_geometry();
                    }
                });
            }
            drawing
        };
        let turn = self.turn();
        if turn != 0 {
            drawing.set_rotation(turn);
        }
        for (name, horizontal) in [("fFlipH", true), ("fFlipV", false)] {
            if self.flag(name) == Some(true) {
                drawing.flip(horizontal);
            }
        }
        Some(drawing)
    }

    /// The form of a shape that is drawn freely.
    fn outline(&self) -> Option<Outline> {
        let side = |name: &str, usual: i64| self.number(name).unwrap_or(usual);
        let origin = [side("geoLeft", 0), side("geoTop", 0)];
        let size = [
            side("geoRight", 21_600).saturating_sub(origin[0]),
            side("geoBottom", 21_600).saturating_sub(origin[1]),
        ];
        let points = self.prop("pVerticies")?;
        let parts = self.prop("pSegmentInfo").unwrap_or_default();
        Outline::of_numbers(size, origin, points, parts)
    }

    /// The room between the edge of a box and its text.
    fn set_margins(&self, drawing: &mut Drawing) {
        let names = [
            ("dxTextLeft", "lIns"),
            ("dyTextTop", "tIns"),
            ("dxTextRight", "rIns"),
            ("dyTextBottom", "bIns"),
        ];
        let own: Vec<_> = names
            .into_iter()
            .filter_map(|(name, attribute)| Some((attribute, self.number(name)?)))
            .collect();
        let is_low = self.number("anchorText") == Some(2);
        if !own.is_empty() || is_low {
            drawing.edit_part("bodyPr", |props| {
                if is_low {
                    props.set_attr(Ns::NONE, "anchor", "b");
                }
                for (attribute, value) in own {
                    props.set_attr(Ns::NONE, attribute, value.to_string());
                }
            });
        }
    }

    /// The fill and the outline.
    fn look(&self, is_line: bool) -> Vec<Element> {
        let a = |local: &str| Element::new(Ns::A, local);
        let solid = |color: [u8; 3]| {
            let color = a("srgbClr").with_attr("val", format_hex_color(color));
            a("solidFill").with_child(color)
        };
        let mut look = Vec::new();
        if !is_line {
            look.push(if self.flag("fFilled") == Some(false) {
                a("noFill")
            } else {
                solid(self.color("fillColor").unwrap_or([255; 3]))
            });
        }
        let width = self
            .number("lineWidth")
            .unwrap_or(9525)
            .clamp(0, 20_116_800);
        let mut line = a("ln").with_attr("w", width.to_string());
        if self.flag("fLine") == Some(false) {
            line = a("ln").with_child(a("noFill"));
        } else {
            line.push(solid(self.color("lineColor").unwrap_or([0; 3])));
            let dashes = [
                "solid",
                "sysDash",
                "sysDot",
                "sysDashDot",
                "sysDashDotDot",
                "dot",
                "dash",
                "lgDash",
                "dashDot",
                "lgDashDot",
                "lgDashDotDot",
            ];
            let dash = self.number("lineDashing").unwrap_or(0);
            if let Some(name) = usize::try_from(dash).ok().and_then(|dash| dashes.get(dash)) {
                if dash != 0 {
                    line.push(a("prstDash").with_attr("val", *name));
                }
            }
            for (name, end) in [
                ("lineStartArrowhead", "headEnd"),
                ("lineEndArrowhead", "tailEnd"),
            ] {
                let kinds = ["none", "triangle", "stealth", "diamond", "oval", "arrow"];
                let kind = self.number(name).unwrap_or(0);
                let kind = usize::try_from(kind).ok().and_then(|kind| kinds.get(kind));
                if let Some(kind) = kind.filter(|kind| **kind != "none") {
                    line.push(a(end).with_attr("type", *kind));
                }
            }
        }
        look.push(line);
        look
    }

    /// Where the shape floats; nothing for one in the line.
    fn anchor(&self) -> Option<Anchor> {
        if self.flag("fPseudoInline") == Some(true) {
            return None;
        }
        let side = match self.wrap_side {
            1 => WrapSide::Left,
            2 => WrapSide::Right,
            3 => WrapSide::Largest,
            _ => WrapSide::Both,
        };
        let horizontal = match (self.base.0, self.number("posrelh")) {
            (_, Some(0)) => HorizontalBase::Margin,
            (_, Some(1)) => HorizontalBase::Page,
            (_, Some(2)) => HorizontalBase::Column,
            (_, Some(3)) => HorizontalBase::Character,
            (_, Some(4)) => HorizontalBase::LeftMargin,
            (_, Some(5)) => HorizontalBase::RightMargin,
            (_, Some(6)) => HorizontalBase::InsideMargin,
            (_, Some(7)) => HorizontalBase::OutsideMargin,
            (base, _) => base.unwrap_or(HorizontalBase::Column),
        };
        let vertical = match (self.base.1, self.number("posrelv")) {
            (_, Some(0)) => VerticalBase::Margin,
            (_, Some(1)) => VerticalBase::Page,
            (_, Some(2)) => VerticalBase::Paragraph,
            (_, Some(3)) => VerticalBase::Line,
            (_, Some(4)) => VerticalBase::TopMargin,
            (_, Some(5)) => VerticalBase::BottomMargin,
            (_, Some(6)) => VerticalBase::InsideMargin,
            (_, Some(7)) => VerticalBase::OutsideMargin,
            (base, _) => base.unwrap_or(VerticalBase::Paragraph),
        };
        // Thousandths, which are ten times as many as the document has.
        let share = |name: &str| {
            let share = self
                .number(name)
                .filter(|share| *share != 0 && *share > -10_000)?;
            Some((share * 100).clamp(-10_000_000, 10_000_000) as i32)
        };
        let size = |share_name: &str, base: &str| {
            let base = match self.number(base) {
                Some(0) => "margin",
                _ => "page",
            };
            Some((base.into(), share(share_name)?))
        };
        let across = match self.number("posh") {
            Some(1) => Spot::Align(AnchorAlign::Left),
            Some(2) => Spot::Align(AnchorAlign::Center),
            Some(3) => Spot::Align(AnchorAlign::Right),
            Some(4) => Spot::Align(AnchorAlign::Inside),
            Some(5) => Spot::Align(AnchorAlign::Outside),
            _ => share("pctHorizPos").map_or(Spot::Offset(0), Spot::Percent),
        };
        let down = match self.number("posv") {
            Some(1) => Spot::Align(AnchorAlign::Top),
            Some(2) => Spot::Align(AnchorAlign::Center),
            Some(3) => Spot::Align(AnchorAlign::Bottom),
            Some(4) => Spot::Align(AnchorAlign::Inside),
            Some(5) => Spot::Align(AnchorAlign::Outside),
            _ => share("pctVertPos").map_or(Spot::Offset(0), Spot::Percent),
        };
        let distance = [
            ("dxWrapDistLeft", 114_300),
            ("dyWrapDistTop", 0),
            ("dxWrapDistRight", 114_300),
            ("dyWrapDistBottom", 0),
        ];
        let contour = || [(0, 0), (0, 21_600), (21_600, 21_600), (21_600, 0), (0, 0)].into();
        Some(Anchor {
            behind_text: self.is_behind || self.flag("fBehindDocument") == Some(true),
            order: u32::try_from(self.order).unwrap_or(0),
            locked: self.is_locked,
            in_cell: self.flag("fLayoutInCell") != Some(false),
            allow_overlap: self.flag("fAllowOverlap") != Some(false),
            horizontal: (horizontal, across),
            vertical: (vertical, down),
            wrap: match self.wrap {
                1 => TextWrap::TopBottom,
                2 => TextWrap::Square(side),
                4 | 5 => TextWrap::Tight {
                    side,
                    through: self.wrap == 5,
                    contour: contour(),
                },
                _ => TextWrap::None,
            },
            distance: distance.map(|(name, usual)| self.number(name).unwrap_or(usual)),
            relative_width: size("pctHoriz", "sizerelh"),
            relative_height: size("pctVert", "sizerelv"),
        })
    }
}

/// The name of a shape by its number.
pub(crate) fn shape_name(number: i64) -> Option<&'static str> {
    SHAPES
        .iter()
        .find(|(known, _)| i64::from(*known) == number)
        .map(|(_, name)| *name)
}

/// The number of a shape by its name.
pub(in crate::rtf) fn shape_number(name: &str) -> Option<u16> {
    SHAPES
        .iter()
        .find(|(_, known)| *known == name)
        .map(|(number, _)| *number)
}

const SHAPES: [(u16, &str); 144] = [
    (1, "rect"),
    (2, "roundRect"),
    (3, "ellipse"),
    (4, "diamond"),
    (5, "triangle"),
    (6, "rtTriangle"),
    (7, "parallelogram"),
    (8, "trapezoid"),
    (9, "hexagon"),
    (10, "octagon"),
    (11, "plus"),
    (12, "star5"),
    (13, "rightArrow"),
    (15, "homePlate"),
    (16, "cube"),
    (19, "arc"),
    (20, "line"),
    (21, "plaque"),
    (22, "can"),
    (23, "donut"),
    (32, "straightConnector1"),
    (33, "bentConnector2"),
    (34, "bentConnector3"),
    (35, "bentConnector4"),
    (36, "bentConnector5"),
    (37, "curvedConnector2"),
    (38, "curvedConnector3"),
    (39, "curvedConnector4"),
    (40, "curvedConnector5"),
    (41, "callout1"),
    (42, "callout2"),
    (43, "callout3"),
    (44, "accentCallout1"),
    (45, "accentCallout2"),
    (46, "accentCallout3"),
    (47, "borderCallout1"),
    (48, "borderCallout2"),
    (49, "borderCallout3"),
    (50, "accentBorderCallout1"),
    (51, "accentBorderCallout2"),
    (52, "accentBorderCallout3"),
    (53, "ribbon"),
    (54, "ribbon2"),
    (55, "chevron"),
    (56, "pentagon"),
    (57, "noSmoking"),
    (58, "star8"),
    (59, "star16"),
    (60, "star32"),
    (61, "wedgeRectCallout"),
    (62, "wedgeRoundRectCallout"),
    (63, "wedgeEllipseCallout"),
    (64, "wave"),
    (65, "foldedCorner"),
    (66, "leftArrow"),
    (67, "downArrow"),
    (68, "upArrow"),
    (69, "leftRightArrow"),
    (70, "upDownArrow"),
    (71, "irregularSeal1"),
    (72, "irregularSeal2"),
    (73, "lightningBolt"),
    (74, "heart"),
    (76, "quadArrow"),
    (77, "leftArrowCallout"),
    (78, "rightArrowCallout"),
    (79, "upArrowCallout"),
    (80, "downArrowCallout"),
    (81, "leftRightArrowCallout"),
    (82, "upDownArrowCallout"),
    (83, "quadArrowCallout"),
    (84, "bevel"),
    (85, "leftBracket"),
    (86, "rightBracket"),
    (87, "leftBrace"),
    (88, "rightBrace"),
    (89, "leftUpArrow"),
    (90, "bentUpArrow"),
    (91, "bentArrow"),
    (92, "star24"),
    (93, "stripedRightArrow"),
    (94, "notchedRightArrow"),
    (95, "blockArc"),
    (96, "smileyFace"),
    (97, "verticalScroll"),
    (98, "horizontalScroll"),
    (99, "circularArrow"),
    (101, "uturnArrow"),
    (102, "curvedRightArrow"),
    (103, "curvedLeftArrow"),
    (104, "curvedUpArrow"),
    (105, "curvedDownArrow"),
    (106, "cloudCallout"),
    (107, "ellipseRibbon"),
    (108, "ellipseRibbon2"),
    (109, "flowChartProcess"),
    (110, "flowChartDecision"),
    (111, "flowChartInputOutput"),
    (112, "flowChartPredefinedProcess"),
    (113, "flowChartInternalStorage"),
    (114, "flowChartDocument"),
    (115, "flowChartMultidocument"),
    (116, "flowChartTerminator"),
    (117, "flowChartPreparation"),
    (118, "flowChartManualInput"),
    (119, "flowChartManualOperation"),
    (120, "flowChartConnector"),
    (121, "flowChartPunchedCard"),
    (122, "flowChartPunchedTape"),
    (123, "flowChartSummingJunction"),
    (124, "flowChartOr"),
    (125, "flowChartCollate"),
    (126, "flowChartSort"),
    (127, "flowChartExtract"),
    (128, "flowChartMerge"),
    (129, "flowChartOfflineStorage"),
    (130, "flowChartOnlineStorage"),
    (131, "flowChartMagneticTape"),
    (132, "flowChartMagneticDisk"),
    (133, "flowChartMagneticDrum"),
    (134, "flowChartDisplay"),
    (135, "flowChartDelay"),
    (176, "flowChartAlternateProcess"),
    (177, "flowChartOffpageConnector"),
    (182, "leftRightUpArrow"),
    (183, "sun"),
    (184, "moon"),
    (185, "bracketPair"),
    (186, "bracePair"),
    (187, "star4"),
    (188, "doubleWave"),
    (189, "actionButtonBlank"),
    (190, "actionButtonHome"),
    (191, "actionButtonHelp"),
    (192, "actionButtonInformation"),
    (193, "actionButtonForwardNext"),
    (194, "actionButtonBackPrevious"),
    (195, "actionButtonEnd"),
    (196, "actionButtonBeginning"),
    (197, "actionButtonReturn"),
    (198, "actionButtonDocument"),
    (199, "actionButtonSound"),
    (200, "actionButtonMovie"),
    (202, "rect"),
];
