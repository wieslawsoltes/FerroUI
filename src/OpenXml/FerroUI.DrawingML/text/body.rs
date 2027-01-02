//! The body of a text: how it stands in its shape, and its paragraphs.

use super::{inherit_fields, ListStyle, Paragraph};
use crate::geometry::TextWarp;
use crate::three_d::{Scene3D, Shape3D};
use crate::xml::{a, named_enum, ElementExt};
use ferroui_openxml::{Element, Ns, SmallStr};
use std::sync::Arc;

named_enum! {
    /// Where the text stands between the top and the bottom.
    pub enum TextAnchor { Top = "t", Center = "ctr", Bottom = "b", Justify = "just", Distribute = "dist" }
}

named_enum! {
    pub enum TextOverflow { Overflow = "overflow", Ellipsis = "ellipsis", Clip = "clip" }
}

named_enum! {
    pub enum TextWrap { None = "none", Square = "square" }
}

named_enum! {
    /// The direction of the lines (`ST_TextVerticalType`).
    #[derive(Default)]
    pub enum VerticalText {
        #[default]
        Horizontal = "horz",
        /// Turned clockwise: lines from top to bottom, the next one to the left.
        Rotated90 = "vert",
        /// Turned counterclockwise: lines from bottom to top, the next one to the right.
        Rotated270 = "vert270",
        /// Upright letters under each other.
        Stacked = "wordArtVert",
        /// As `Rotated90`, with upright East Asian characters.
        EastAsian = "eaVert",
        /// As `EastAsian`, the next line to the right.
        Mongolian = "mongolianVert",
        StackedRightToLeft = "wordArtVertRtl",
    }
}

/// What happens when the text does not fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Autofit {
    /// It runs over the edge.
    None,
    /// The text gets smaller. Both values are thousandths of a percent: the size of the fonts, and
    /// how much of the line spacing is taken away.
    Shrink { font_scale: i32, line_reduction: i32 },
    /// The shape gets as high as its text.
    Shape,
}

impl Autofit {
    /// Text that shrinks and does not have to yet.
    pub const SHRINK: Self = Autofit::Shrink { font_scale: 100_000, line_reduction: 0 };
}

/// A form that text is bent into (`a:prstTxWarp`).
#[derive(Clone, Debug, PartialEq)]
pub struct WarpReference {
    /// `None` for a text that is not bent, whatever it would inherit.
    pub warp: Option<TextWarp>,
    pub adjusts: Vec<(SmallStr, f64)>,
}

impl WarpReference {
    pub fn new(warp: Option<TextWarp>) -> Self {
        Self { warp, adjusts: Vec::new() }
    }
}

/// The name of the form of a text that is not bent.
const NOT_BENT: &str = "textNoShape";

/// `a:bodyPr`. What is `None` is inherited.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyProperties {
    /// The rotation of the text beside the one of its shape, in 60,000ths of a degree.
    pub rotation: Option<i32>,
    /// The space before the first and after the last paragraph counts.
    pub outer_spacing: Option<bool>,
    pub vertical_overflow: Option<TextOverflow>,
    pub horizontal_overflow: Option<TextOverflow>,
    pub vertical: Option<VerticalText>,
    pub wrap: Option<TextWrap>,
    /// The distances from the edges, in EMU.
    pub left: Option<i64>,
    pub top: Option<i64>,
    pub right: Option<i64>,
    pub bottom: Option<i64>,
    pub columns: Option<i32>,
    pub column_spacing: Option<i64>,
    pub right_to_left_columns: Option<bool>,
    pub from_word_art: Option<bool>,
    pub anchor: Option<TextAnchor>,
    /// The widest line stands in the middle.
    pub is_centered: Option<bool>,
    pub force_antialiasing: Option<bool>,
    /// The text stays upright when the shape is turned.
    pub upright: Option<bool>,
    pub compatible_spacing: Option<bool>,
    pub warp: Option<Arc<WarpReference>>,
    pub autofit: Option<Autofit>,
    pub scene: Option<Arc<Scene3D>>,
    pub shape: Option<Arc<Shape3D>>,
    /// `a:flatTx` and the extension list.
    pub other: Vec<Arc<Element>>,
}

impl BodyProperties {
    /// The distance from the left and the right edge, and from the top and the bottom one, where
    /// nothing says them: 0.1 and 0.05 inches.
    pub const INSETS: (i64, i64) = (91_440, 45_720);

    pub fn read(element: &Element) -> Self {
        let mut properties = Self {
            rotation: element.int("rot"),
            outer_spacing: element.flag("spcFirstLastPara"),
            vertical_overflow: element.named("vertOverflow"),
            horizontal_overflow: element.named("horzOverflow"),
            vertical: element.named("vert"),
            wrap: element.named("wrap"),
            left: element.emu("lIns"),
            top: element.emu("tIns"),
            right: element.emu("rIns"),
            bottom: element.emu("bIns"),
            columns: element.int("numCol"),
            column_spacing: element.emu("spcCol"),
            right_to_left_columns: element.flag("rtlCol"),
            from_word_art: element.flag("fromWordArt"),
            anchor: element.named("anchor"),
            is_centered: element.flag("anchorCtr"),
            force_antialiasing: element.flag("forceAA"),
            upright: element.flag("upright"),
            compatible_spacing: element.flag("compatLnSpc"),
            ..Self::default()
        };
        for child in element.elements() {
            match &*child.local {
                "prstTxWarp" => {
                    let guides = child.child_local("avLst").into_iter().flat_map(Element::elements);
                    let adjusts = guides.filter_map(|guide| {
                        let value = guide.attr("fmla")?.trim().strip_prefix("val")?.trim().parse().ok()?;
                        Some((SmallStr::new(guide.attr("name")?), value))
                    });
                    let name = child.attr("prst").unwrap_or_default();
                    let warp = TextWarp::from_name(name);
                    if warp.is_some() || name == NOT_BENT {
                        properties.warp = Some(Arc::new(WarpReference { warp, adjusts: adjusts.collect() }));
                    }
                }
                "noAutofit" => properties.autofit = Some(Autofit::None),
                "normAutofit" => {
                    properties.autofit = Some(Autofit::Shrink {
                        font_scale: child.percent("fontScale").unwrap_or(100_000),
                        line_reduction: child.percent("lnSpcReduction").unwrap_or(0),
                    });
                }
                "spAutoFit" => properties.autofit = Some(Autofit::Shape),
                "scene3d" => properties.scene = Some(Arc::new(Scene3D::read(child))),
                "sp3d" => properties.shape = Some(Arc::new(Shape3D::read(child))),
                _ => properties.other.push(Arc::new(child.clone())),
            }
        }
        properties
    }

    pub fn write(&self) -> Element {
        let mut element = a("bodyPr");
        element.put("rot", self.rotation);
        element.put_flag("spcFirstLastPara", self.outer_spacing);
        element.put_named("vertOverflow", self.vertical_overflow);
        element.put_named("horzOverflow", self.horizontal_overflow);
        element.put_named("vert", self.vertical);
        element.put_named("wrap", self.wrap);
        element.put("lIns", self.left);
        element.put("tIns", self.top);
        element.put("rIns", self.right);
        element.put("bIns", self.bottom);
        element.put("numCol", self.columns);
        element.put("spcCol", self.column_spacing);
        element.put_flag("rtlCol", self.right_to_left_columns);
        element.put_flag("fromWordArt", self.from_word_art);
        element.put_named("anchor", self.anchor);
        element.put_flag("anchorCtr", self.is_centered);
        element.put_flag("forceAA", self.force_antialiasing);
        element.put_flag("upright", self.upright);
        element.put_flag("compatLnSpc", self.compatible_spacing);
        element.push_some(self.warp.as_ref().map(|reference| {
            a("prstTxWarp").with_attr("prst", reference.warp.map_or(NOT_BENT, TextWarp::name)).with_child(
                a("avLst").with_children(reference.adjusts.iter().map(|(name, value)| {
                    a("gd").with_attr("name", name.clone()).with_attr("fmla", format!("val {}", value.round() as i64))
                })),
            )
        }));
        element.push_some(self.autofit.map(|autofit| match autofit {
            Autofit::None => a("noAutofit"),
            Autofit::Shape => a("spAutoFit"),
            Autofit::Shrink { font_scale, line_reduction } => {
                let mut element = a("normAutofit");
                element.put("fontScale", (font_scale != 100_000).then_some(font_scale));
                element.put("lnSpcReduction", (line_reduction != 0).then_some(line_reduction));
                element
            }
        }));
        element.push_some(self.scene.as_ref().map(|scene| scene.write()));
        element.push_some(self.shape.as_ref().map(|shape| shape.write()));
        element.with_children(self.other.iter().map(|other| Element::clone(other)))
    }

    /// Takes from `base` what these properties do not say.
    pub fn inherit(&mut self, base: &Self) {
        inherit_fields!(self, base;
            rotation, outer_spacing, vertical_overflow, horizontal_overflow, vertical, wrap, left, top, right,
            bottom, columns, column_spacing, right_to_left_columns, from_word_art, anchor, is_centered,
            force_antialiasing, upright, compatible_spacing, warp, autofit, scene, shape,
        );
    }

    /// The form that the text is bent into.
    pub fn bent(&self) -> Option<&Arc<WarpReference>> {
        self.warp.as_ref().filter(|reference| reference.warp.is_some())
    }

    pub fn vertical(&self) -> VerticalText {
        self.vertical.unwrap_or(VerticalText::Horizontal)
    }

    pub fn anchor(&self) -> TextAnchor {
        self.anchor.unwrap_or(TextAnchor::Top)
    }

    pub fn wraps(&self) -> bool {
        self.wrap != Some(TextWrap::None)
    }
}

/// `p:txBody` and its like.
#[derive(Clone, Debug, PartialEq)]
pub struct TextBody {
    pub properties: Arc<BodyProperties>,
    pub list_style: Arc<ListStyle>,
    /// At least one.
    pub paragraphs: Vec<Arc<Paragraph>>,
}

impl Default for TextBody {
    /// A text with one empty paragraph.
    fn default() -> Self {
        Self { properties: Arc::default(), list_style: Arc::default(), paragraphs: vec![Arc::default()] }
    }
}

impl TextBody {
    /// A text with nothing but a field, such as the number of the slide.
    pub fn of_field(id: &str, kind: &str, text: &str) -> Self {
        let field = super::Field { id: id.into(), kind: Some(kind.into()), paragraph: None };
        let run = super::Run {
            content: super::RunContent::Field(Arc::new(field)),
            text: text.into(),
            properties: Arc::default(),
        };
        let mut body = Self::new("");
        body.paragraphs = vec![Arc::new(super::Paragraph { runs: vec![run], ..super::Paragraph::default() })];
        body
    }

    pub fn new(text: &str) -> Self {
        Self { paragraphs: text.lines().map(|line| Arc::new(Paragraph::new(line))).collect(), ..Self::default() }
            .completed()
    }

    fn completed(mut self) -> Self {
        if self.paragraphs.is_empty() {
            self.paragraphs.push(Arc::default());
        }
        self
    }

    pub fn read(element: &Element) -> Self {
        Self {
            properties: Arc::new(element.child_local("bodyPr").map(BodyProperties::read).unwrap_or_default()),
            list_style: Arc::new(element.child_local("lstStyle").map(ListStyle::read).unwrap_or_default()),
            paragraphs: element
                .elements()
                .filter(|child| child.local == "p")
                .map(|paragraph| Arc::new(Paragraph::read(paragraph)))
                .collect(),
        }
        .completed()
    }

    /// Writes the text as an element of a name, such as `p:txBody`.
    pub fn write(&self, ns: Ns, local: &str) -> Element {
        Element::new(ns, local)
            .with_child(self.properties.write())
            .with_child(self.list_style.write(Ns::A, "lstStyle"))
            .with_children(self.paragraphs.iter().map(|paragraph| paragraph.write()))
    }

    /// The text, a line for each paragraph.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for (index, paragraph) in self.paragraphs.iter().enumerate() {
            if index > 0 {
                text.push('\n');
            }
            text.push_str(&paragraph.text());
        }
        text
    }

    pub fn is_empty(&self) -> bool {
        self.paragraphs.len() < 2 && self.paragraphs.iter().all(|paragraph| paragraph.is_empty())
    }
}
