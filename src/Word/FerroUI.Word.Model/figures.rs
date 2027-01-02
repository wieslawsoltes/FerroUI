//! What the drawings of a document show, for formats that know pictures and simple shapes only.

use crate::content::*;
use crate::docx::{drawing_content, VmlStyle};
use crate::outline::{is_line, Outline};
use crate::props::*;
use crate::resolve::{from_hsl, to_hsl, Resolver};
use crate::{Document, Str};
use ferroui_openxml::units::hex_color;
use ferroui_openxml::{Element, Ns};

/// Groups in groups deeper than this are left out.
const MAX_DEPTH: usize = 20;
/// The most figures of one drawing.
const MAX_FIGURES: usize = 2000;

/// One picture or shape of a drawing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Figure {
    /// Left, top, width and height in EMU from the corner of the drawing.
    pub rect: [i64; 4],
    /// 60000ths of a degree.
    pub rotation: i32,
    pub flip: (bool, bool),
    pub kind: FigureKind,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FigureKind {
    Picture {
        resource: u32,
        /// Thousandths of a percent cut off: left, top, right, bottom.
        crop: [i32; 4],
    },
    Shape(Box<Shape>),
    /// A chart or something else nobody can draw from here.
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Shape {
    /// The name of the form.
    pub geometry: Str,
    /// The form of a shape without a name for it.
    pub outline: Option<Outline>,
    pub fill: Option<[u8; 3]>,
    pub line: Option<Line>,
    pub story: Option<StoryId>,
    /// The text of a shape in a diagram, which is no story.
    pub lines: Vec<TextLine>,
    /// The room between the edge and the text: left, top, right, bottom.
    pub margins: [i64; 4],
    /// 0 at the top, 1 in the middle, 2 at the bottom.
    pub anchor: u8,
    /// The shape is as high as its text.
    pub fits_text: bool,
    pub wraps: bool,
    /// Where the lines of the text go, if not across.
    pub direction: Option<TextDirection>,
}

/// The names shapes have for the directions of text.
pub(crate) const DIRECTIONS: [(&str, TextDirection); 4] = [
    ("vert", TextDirection::TbRl),
    ("vert270", TextDirection::BtLr),
    ("eaVert", TextDirection::TbRlV),
    ("mongolianVert", TextDirection::TbLrV),
];

/// Gives the text of a shape another direction.
pub(crate) fn set_direction(drawing: &mut Drawing, direction: TextDirection) {
    if let Some((name, _)) = DIRECTIONS.iter().find(|(_, known)| *known == direction) {
        drawing.edit_part("bodyPr", |body| body.set_attr(Ns::NONE, "vert", *name));
    }
}

/// A paragraph of the text of a diagram.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TextLine {
    pub text: String,
    /// Half points.
    pub size: Option<i32>,
    pub is_bold: bool,
    pub color: Option<[u8; 3]>,
    /// `l`, `ctr`, `r` or `just`.
    pub alignment: Str,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    /// EMU.
    pub width: i64,
    pub color: [u8; 3],
    pub dash: Str,
    /// The ends have arrows.
    pub arrows: [bool; 2],
}

/// From the units of a group to EMU in the drawing.
#[derive(Clone, Copy)]
struct Frame {
    scale: [f64; 2],
    offset: [f64; 2],
}

impl Frame {
    const WHOLE: Self = Self {
        scale: [1.0; 2],
        offset: [0.0; 2],
    };

    fn rect(&self, at: [f64; 2], size: [f64; 2]) -> [i64; 4] {
        let limit = |value: f64| value.clamp(-1e12, 1e12) as i64;
        [
            limit(at[0] * self.scale[0] + self.offset[0]),
            limit(at[1] * self.scale[1] + self.offset[1]),
            limit((size[0] * self.scale[0]).abs()),
            limit((size[1] * self.scale[1]).abs()),
        ]
    }

    /// The frame of a group that shows the part of its units from `from` in `rect`.
    fn inner(rect: [i64; 4], from: [f64; 2], size: [f64; 2]) -> Self {
        let scale = [0, 1].map(|side| {
            if size[side] == 0.0 {
                1.0
            } else {
                rect[side + 2] as f64 / size[side]
            }
        });
        Self {
            scale,
            offset: [0, 1].map(|side| rect[side] as f64 - from[side] * scale[side]),
        }
    }
}

struct Finder<'d> {
    document: &'d Document,
    resolver: &'d Resolver,
    figures: Vec<Figure>,
}

/// The pictures and shapes of a drawing in the order they lie over each other.
pub(crate) fn figures(document: &Document, resolver: &Resolver, drawing: &Drawing) -> Vec<Figure> {
    let mut finder = Finder {
        document,
        resolver,
        figures: Vec::new(),
    };
    let size = [drawing.width, drawing.height];
    if let Some(content) = drawing_content(&drawing.element) {
        if &*content.local == "drawing" {
            if let Some(content) = drawing.graphic_content() {
                finder.graphic(content, size);
            }
        } else {
            for shape in content.elements().filter(|child| child.ns == Ns::V) {
                finder.vml(shape, size);
            }
        }
    }
    finder.figures
}

impl Finder<'_> {
    fn graphic(&mut self, content: &Element, size: [i64; 2]) {
        let whole = [0, 0, size[0], size[1]];
        match &*content.local {
            "wgp" | "wpc" | "lockedCanvas" => {
                let frame = group_frame(content, whole);
                self.group(content, frame, 0);
            }
            "relIds" => {
                let shapes = self.document.diagram_shapes(content);
                let Some((_, shapes)) = shapes else {
                    return self.unknown(whole);
                };
                for tree in shapes.elements() {
                    self.group(tree, Frame::WHOLE, 0);
                }
            }
            "pic" | "wsp" => {
                let first = self.figures.len();
                self.single(content, Frame::WHOLE);
                // The drawing says how big its only figure is.
                for figure in &mut self.figures[first..] {
                    figure.rect = whole;
                }
            }
            _ => self.unknown(whole),
        }
    }

    fn unknown(&mut self, rect: [i64; 4]) {
        self.figures.push(Figure {
            rect,
            rotation: 0,
            flip: (false, false),
            kind: FigureKind::Unknown,
        });
    }

    fn group(&mut self, group: &Element, frame: Frame, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for child in group.elements() {
            match &*child.local {
                "grpSp" | "wgp" => {
                    let rect = child
                        .child_local("grpSpPr")
                        .and_then(|props| props.child(Ns::A, "xfrm"))
                        .and_then(|transform| place_of(transform, "off", "ext"))
                        .map(|(at, size)| frame.rect(at, size));
                    if let Some(rect) = rect {
                        self.group(child, group_frame(child, rect), depth + 1);
                    }
                }
                "sp" | "wsp" | "pic" | "cxnSp" => self.single(child, frame),
                "graphicFrame" | "contentPart" => {
                    let place = child
                        .child_local("xfrm")
                        .and_then(|transform| place_of(transform, "off", "ext"));
                    if let Some((at, size)) = place {
                        self.unknown(frame.rect(at, size));
                    }
                }
                _ => {}
            }
        }
    }

    fn single(&mut self, element: &Element, frame: Frame) {
        if self.figures.len() >= MAX_FIGURES {
            return;
        }
        let Some(props) = element.child_local("spPr") else {
            return;
        };
        let transform = props.child(Ns::A, "xfrm");
        let (at, size) = transform
            .and_then(|transform| place_of(transform, "off", "ext"))
            .unwrap_or_default();
        let flag = |name: &str| {
            transform
                .and_then(|transform| transform.attr(name))
                .is_some_and(|value| matches!(value, "1" | "true"))
        };
        let blip_fill = element
            .child_local("blipFill")
            .or_else(|| props.child_local("blipFill"));
        let has_text = element.child_local("txbx").is_some();
        let picture = blip_fill.filter(|_| !has_text).and_then(|fill| {
            let blip = fill.child(Ns::A, "blip")?;
            let resource = blip
                .attr_ns(Ns::R, "embed")
                .or_else(|| blip.attr_ns(Ns::R, "link"))?;
            let rect = fill.child(Ns::A, "srcRect");
            Some(FigureKind::Picture {
                resource: resource.parse().ok()?,
                crop: ["l", "t", "r", "b"].map(|name| {
                    rect.and_then(|rect| rect.attr(name)?.parse().ok())
                        .unwrap_or(0)
                }),
            })
        });
        let kind = match picture {
            Some(picture) => picture,
            None => FigureKind::Shape(Box::new(self.shape(element, props))),
        };
        self.figures.push(Figure {
            rect: frame.rect(at, size),
            rotation: transform
                .and_then(|transform| transform.attr("rot")?.parse().ok())
                .unwrap_or(0),
            flip: (flag("flipH"), flag("flipV")),
            kind,
        });
    }

    fn shape(&self, element: &Element, props: &Element) -> Shape {
        let geometry = match props.child(Ns::A, "prstGeom") {
            Some(preset) => preset.attr("prst").unwrap_or("rect"),
            None => "rect",
        };
        let style = element.child_local("style");
        let reference = |name: &str| {
            let reference = style?.child_local(name)?;
            let index: u32 = reference.attr("idx")?.parse().ok()?;
            (index > 0).then_some((index, self.color_in(reference)?))
        };
        let usual_line = reference("lnRef");
        let line = props.child(Ns::A, "ln");
        let is_line = is_line(geometry);
        let text_body = element
            .child_local("txBody")
            .or_else(|| element.child_local("txSp")?.child_local("txBody"));
        let body = element
            .child_local("bodyPr")
            .or_else(|| text_body?.child_local("bodyPr"));
        let margin = |name: &str, usual: i64| {
            body.and_then(|body| body.attr(name)?.parse().ok())
                .unwrap_or(usual)
        };
        let story = element
            .child_local("txbx")
            .and_then(|text| text.descendant(Ns::W, "txbxContent"))
            .and_then(|content| content.elements().find_map(element_story));
        Shape {
            geometry: geometry.into(),
            outline: props
                .child(Ns::A, "custGeom")
                .and_then(Outline::of_geometry),
            fill: match self.fill(props) {
                _ if is_line => None,
                Some(fill) => fill,
                None => reference("fillRef").map(|(_, color)| color),
            },
            line: match line.and_then(|line| self.fill(line)) {
                Some(None) => None,
                Some(Some(color)) => Some((1, color)),
                None => usual_line,
            }
            .map(|(index, color)| Line {
                width: line
                    .and_then(|line| line.attr("w")?.parse().ok())
                    .unwrap_or(6350 * i64::from(index.min(4))),
                color,
                dash: line
                    .and_then(|line| line.child(Ns::A, "prstDash")?.attr("val"))
                    .unwrap_or("solid")
                    .into(),
                arrows: ["headEnd", "tailEnd"].map(|name| {
                    line.and_then(|line| line.child(Ns::A, name)?.attr("type"))
                        .is_some_and(|kind| kind != "none")
                }),
            }),
            story,
            lines: if story.is_none() {
                let usual = style
                    .and_then(|style| style.child_local("fontRef"))
                    .and_then(|font| self.color_in(font));
                text_body.map_or_else(Vec::new, |body| self.lines_of(body, usual))
            } else {
                Vec::new()
            },
            margins: [
                margin("lIns", 91_440),
                margin("tIns", 45_720),
                margin("rIns", 91_440),
                margin("bIns", 45_720),
            ],
            anchor: match body.and_then(|body| body.attr("anchor")) {
                Some("ctr") => 1,
                Some("b") => 2,
                _ => 0,
            },
            fits_text: body.is_some_and(|body| body.child(Ns::A, "spAutoFit").is_some()),
            wraps: body.and_then(|body| body.attr("wrap")) != Some("none"),
            direction: body
                .and_then(|body| body.attr("vert"))
                .and_then(|name| DIRECTIONS.iter().find(|(known, _)| *known == name))
                .map(|(_, direction)| *direction),
        }
    }

    /// The paragraphs of text that is in the form of other programs. What stands out in the
    /// first part of a paragraph counts for all of it.
    fn lines_of(&self, body: &Element, usual: Option<[u8; 3]>) -> Vec<TextLine> {
        let mut lines = Vec::new();
        for paragraph in body.children_named(Ns::A, "p") {
            let mut text = String::new();
            paragraph.visit(&mut |element| {
                if element.is(Ns::A, "t") {
                    text.push_str(&element.text());
                }
            });
            if text.trim().is_empty() {
                continue;
            }
            let own = paragraph.child(Ns::A, "pPr");
            let run = paragraph
                .child(Ns::A, "r")
                .and_then(|run| run.child(Ns::A, "rPr"));
            lines.push(TextLine {
                text,
                size: run
                    .and_then(|run| run.attr("sz")?.parse::<i32>().ok())
                    .map(|size| (size / 50).clamp(2, 3276)),
                is_bold: run
                    .and_then(|run| run.attr("b"))
                    .is_some_and(|bold| matches!(bold, "1" | "true")),
                color: run
                    .and_then(|run| self.fill(run))
                    .unwrap_or_default()
                    .or(usual),
                alignment: own.and_then(|own| own.attr("algn")).unwrap_or("l").into(),
            });
        }
        lines
    }

    /// The colour of a fill. The outer value is absent where the element states no fill.
    fn fill(&self, element: &Element) -> Option<Option<[u8; 3]>> {
        element.elements().find_map(|child| {
            if child.ns != Ns::A {
                return None;
            }
            match &*child.local {
                "noFill" => Some(None),
                "solidFill" => Some(self.color_in(child)),
                "gradFill" => {
                    let stop = child.child(Ns::A, "gsLst")?.elements().next();
                    Some(stop.and_then(|stop| self.color_in(stop)))
                }
                "pattFill" => {
                    let back = child.child(Ns::A, "bgClr");
                    Some(back.and_then(|back| self.color_in(back)))
                }
                _ => None,
            }
        })
    }

    /// The colour in an element; nothing for one that cannot be seen.
    fn color_in(&self, element: &Element) -> Option<[u8; 3]> {
        element.elements().find_map(|color| self.color(color))
    }

    fn color(&self, element: &Element) -> Option<[u8; 3]> {
        let name = element.attr("val").unwrap_or_default();
        let mut rgb = match &*element.local {
            "srgbClr" => hex_color(name)?,
            "sysClr" => hex_color(element.attr("lastClr")?)?,
            "schemeClr" => {
                let color = match name {
                    "tx1" => ThemeColor::Text1,
                    "bg1" => ThemeColor::Background1,
                    "tx2" => ThemeColor::Text2,
                    "bg2" => ThemeColor::Background2,
                    "dk1" => ThemeColor::Dark1,
                    "lt1" => ThemeColor::Light1,
                    "dk2" => ThemeColor::Dark2,
                    "lt2" => ThemeColor::Light2,
                    "hlink" => ThemeColor::Hyperlink,
                    "folHlink" => ThemeColor::FollowedHyperlink,
                    name => ThemeColor::parse(name)?,
                };
                self.resolver.rgb(&Color::Theme {
                    color,
                    tint: None,
                    shade: None,
                    rgb: [0; 3],
                })?
            }
            "prstClr" => crate::html::named_color(name).or_else(|| {
                let (short, rest) = name.split_at_checked(2)?;
                let long = match short {
                    "dk" => "dark",
                    "lt" => "light",
                    _ => name.strip_prefix("med").map(|_| "medium")?,
                };
                let rest = name.strip_prefix("med").unwrap_or(rest);
                crate::html::named_color(&format!("{long}{rest}"))
            })?,
            _ => return None,
        };
        for change in element.elements() {
            let part = change
                .attr("val")
                .and_then(|value| value.parse::<f64>().ok());
            let Some(part) = part.map(|value| value / 100_000.0) else {
                continue;
            };
            let in_light = |rgb, change: &dyn Fn(f64) -> f64| {
                let (hue, saturation, light) = to_hsl(rgb);
                from_hsl(hue, saturation, change(light).clamp(0.0, 1.0))
            };
            rgb = match &*change.local {
                "lumMod" => in_light(rgb, &|light| light * part),
                "lumOff" => in_light(rgb, &|light| light + part),
                "shade" => rgb.map(|own| (f64::from(own) * part).clamp(0.0, 255.0) as u8),
                "tint" => {
                    rgb.map(|own| (255.0 - (255.0 - f64::from(own)) * part).clamp(0.0, 255.0) as u8)
                }
                "alpha" if part < 0.02 => return None,
                _ => rgb,
            };
        }
        Some(rgb)
    }

    /// A shape in the form of older programs that is as big as the drawing.
    fn vml(&mut self, shape: &Element, size: [i64; 2]) {
        let rect = [0, 0, size[0], size[1]];
        match &*shape.local {
            "shapetype" | "background" => {}
            "group" => self.vml_group(shape, rect, 0),
            _ => self.vml_shape(shape, rect),
        }
    }

    fn vml_group(&mut self, group: &Element, rect: [i64; 4], depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        let pair = |name: &str, usual: f64| {
            let mut parts = group
                .attr(name)
                .unwrap_or_default()
                .split(',')
                .map(|part| part.trim().parse::<f64>().unwrap_or(usual));
            [parts.next().unwrap_or(usual), parts.next().unwrap_or(usual)]
        };
        let frame = Frame::inner(rect, pair("coordorigin", 0.0), pair("coordsize", 1000.0));
        for child in group.elements().filter(|child| child.ns == Ns::V) {
            let style = VmlStyle::new(child.attr("style").unwrap_or_default());
            let number = |name: &str| {
                style
                    .get(name)
                    .and_then(|value| value.parse::<f64>().ok())
                    .unwrap_or(0.0)
            };
            let at = [number("left"), number("top")];
            let rect = frame.rect(at, [number("width"), number("height")]);
            match &*child.local {
                "shapetype" => {}
                "group" => self.vml_group(child, rect, depth + 1),
                _ => self.vml_shape(child, rect),
            }
        }
    }

    fn vml_shape(&mut self, element: &Element, rect: [i64; 4]) {
        if self.figures.len() >= MAX_FIGURES {
            return;
        }
        let style = VmlStyle::new(element.attr("style").unwrap_or_default());
        let flip = style.get("flip").unwrap_or_default();
        let rotation = style
            .get("rotation")
            .and_then(|angle| angle.parse::<f64>().ok())
            .map_or(0, |angle| (angle * 60_000.0) as i32);
        let picture = element.child(Ns::V, "imagedata").and_then(|data| {
            let resource = data
                .attr_ns(Ns::R, "id")
                .or_else(|| data.attr_ns(Ns::R, "pict"))?;
            // Shares are written as `12345f`, 65536ths, or as numbers.
            let share = |name: &str| {
                let value = data.attr(name)?;
                let share = match value.strip_suffix('f') {
                    Some(parts) => parts.parse::<f64>().ok()? / 65_536.0,
                    None => value.parse().ok()?,
                };
                Some((share * 100_000.0).clamp(-1e6, 99_000.0) as i32)
            };
            Some(FigureKind::Picture {
                resource: resource.parse().ok()?,
                crop: ["cropleft", "croptop", "cropright", "cropbottom"]
                    .map(|name| share(name).unwrap_or(0)),
            })
        });
        let kind = picture.unwrap_or_else(|| {
            let is_on = |name: &str| !matches!(element.attr(name), Some("f" | "false"));
            let color = |name: &str| {
                let value = element.attr(name)?;
                let value = value.split_whitespace().next()?;
                let digits = value.strip_prefix('#').unwrap_or(value);
                let short = digits.len() == 3 && digits.bytes().all(|b| b.is_ascii_hexdigit());
                if short {
                    let long: String = digits.chars().flat_map(|digit| [digit, digit]).collect();
                    return hex_color(&long);
                }
                hex_color(digits).or_else(|| crate::html::named_color(value))
            };
            let stroke = element.child(Ns::V, "stroke");
            let geometry = match &*element.local {
                "roundrect" => "roundRect",
                "oval" => "ellipse",
                "line" => "line",
                // The names of the usual types end with their number.
                "shape" => element
                    .attr("type")
                    .and_then(|name| name.rsplit_once("_t")?.1.parse().ok())
                    .and_then(crate::rtf::shape_name)
                    .unwrap_or("rect"),
                _ => "rect",
            };
            let is_line = is_line(geometry);
            let pair = |name: &str, usual: f64| {
                let value = element.attr(name).unwrap_or_default();
                let mut sides = value.split(',').map(|side| side.trim().parse().ok());
                [0, 1].map(|_| sides.next().flatten().unwrap_or(usual))
            };
            let outline = element
                .attr("path")
                .filter(|_| element.attr("type").is_none() && &*element.local == "shape")
                .and_then(|path| {
                    let origin = pair("coordorigin", 0.0);
                    Outline::of_path(path, origin, pair("coordsize", 1000.0))
                });
            let is_text_art = element.child(Ns::V, "textpath").is_some();
            let text_box = element.child(Ns::V, "textbox");
            let story = text_box
                .and_then(|text| text.descendant(Ns::W, "txbxContent"))
                .and_then(|content| content.elements().find_map(element_story));
            let has_line = is_on("stroked") && !is_text_art;
            FigureKind::Shape(Box::new(Shape {
                geometry: geometry.into(),
                outline,
                fill: (is_on("filled") && !is_line && !is_text_art)
                    .then(|| color("fillcolor").unwrap_or([255; 3])),
                line: has_line.then(|| Line {
                    width: element
                        .attr("strokeweight")
                        .and_then(|width| VmlStyle::new(&format!("w:{width}")).length("w"))
                        .unwrap_or(9525),
                    color: color("strokecolor").unwrap_or([0; 3]),
                    dash: stroke
                        .and_then(|stroke| stroke.attr("dashstyle"))
                        .unwrap_or("solid")
                        .into(),
                    arrows: ["startarrow", "endarrow"]
                        .map(|name| stroke.is_some_and(|stroke| stroke.attr(name).is_some())),
                }),
                story,
                lines: element
                    .child(Ns::V, "textpath")
                    .and_then(|path| path.attr("string"))
                    .map(|text| TextLine {
                        text: text.to_owned(),
                        alignment: "ctr".into(),
                        ..TextLine::default()
                    })
                    .into_iter()
                    .collect(),
                margins: {
                    let inset = text_box.and_then(|text| text.attr("inset"));
                    let mut sides = inset.unwrap_or_default().split(',');
                    [91_440, 45_720, 91_440, 45_720].map(|usual| {
                        let side = sides.next().filter(|side| !side.trim().is_empty());
                        side.and_then(|side| VmlStyle::new(&format!("w:{side}")).length("w"))
                            .unwrap_or(usual)
                    })
                },
                anchor: match style.get("v-text-anchor") {
                    Some("middle") => 1,
                    Some("bottom") => 2,
                    _ => 0,
                },
                fits_text: text_box
                    .and_then(|text| text.attr("style"))
                    .is_some_and(|style| style.contains("mso-fit-shape-to-text:t")),
                wraps: true,
                direction: text_box.and_then(|text| {
                    let style = VmlStyle::new(text.attr("style")?);
                    match style.get("layout-flow")? {
                        "vertical-ideographic" => Some(TextDirection::TbRlV),
                        "vertical" => Some(match style.get("mso-layout-flow-alt") {
                            Some("bottom-to-top") => TextDirection::BtLr,
                            _ => TextDirection::TbRl,
                        }),
                        _ => None,
                    }
                }),
            }))
        });
        self.figures.push(Figure {
            rect,
            rotation,
            flip: (flip.contains('x'), flip.contains('y')),
            kind,
        });
    }
}

fn place_of(transform: &Element, at: &str, size: &str) -> Option<([f64; 2], [f64; 2])> {
    let pair = |local: &str, names: [&str; 2]| {
        let element = transform.child(Ns::A, local)?;
        let number = |name: &str| element.attr(name)?.parse::<f64>().ok();
        Some([number(names[0])?, number(names[1])?])
    };
    Some((pair(at, ["x", "y"])?, pair(size, ["cx", "cy"])?))
}

/// The frame of the figures in a group that is shown in `rect`.
fn group_frame(group: &Element, rect: [i64; 4]) -> Frame {
    let inner = group
        .child_local("grpSpPr")
        .and_then(|props| props.child(Ns::A, "xfrm"))
        .and_then(|transform| place_of(transform, "chOff", "chExt"));
    match inner {
        Some((from, size)) => Frame::inner(rect, from, size),
        None => Frame::WHOLE,
    }
}
