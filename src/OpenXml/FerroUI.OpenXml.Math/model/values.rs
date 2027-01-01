//! The values of the properties, and the structures that hold them.

use ferroui_openxml::units::on_off;
use ferroui_openxml::{Element, Ns};

/// A value that an element of the markup holds.
pub(crate) trait Value: Sized {
    /// `None` for a value that is not valid. The element is then kept as it is.
    fn read(element: &Element) -> Option<Self>;
    fn write(&self, local: &str) -> Element;
}

pub(crate) fn element(local: &str, value: &str) -> Element {
    Element::new(Ns::M, local).with_attr_ns(Ns::M, "val", value)
}

/// A flag. An element without a value is set.
impl Value for bool {
    fn read(element: &Element) -> Option<Self> {
        Some(on_off(element.attr("val")))
    }

    fn write(&self, local: &str) -> Element {
        element(local, if *self { "1" } else { "0" })
    }
}

/// A count or a length. Files have fractions here as well, which the format does not allow.
impl Value for i32 {
    fn read(element: &Element) -> Option<Self> {
        let text = element.attr("val")?.trim();
        text.parse().ok()
    }

    fn write(&self, local: &str) -> Element {
        element(local, &self.to_string())
    }
}

impl Value for String {
    fn read(element: &Element) -> Option<Self> {
        element.attr("val").map(str::to_owned)
    }

    fn write(&self, local: &str) -> Element {
        element(local, self)
    }
}

/// A character of an operator, a bracket or an accent. An empty value means that there is none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Sign(pub Option<char>);

impl From<char> for Sign {
    fn from(character: char) -> Self {
        Self(Some(character))
    }
}

impl Value for Sign {
    fn read(element: &Element) -> Option<Self> {
        Some(Self(element.attr("val").unwrap_or_default().chars().next()))
    }

    fn write(&self, local: &str) -> Element {
        element(local, &self.0.map(String::from).unwrap_or_default())
    }
}

/// A place where a line is broken by hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Break {
    /// The number of the operator of the first line that the operator behind the break is set
    /// under, counted from 1.
    pub align_at: Option<u8>,
}

impl Value for Break {
    fn read(element: &Element) -> Option<Self> {
        // Word 2007 wrote the number as the value of the element.
        let number = element.attr("alnAt").or_else(|| element.attr("val"));
        Some(Self {
            align_at: number.and_then(|text| text.trim().parse().ok()),
        })
    }

    fn write(&self, local: &str) -> Element {
        let element = Element::new(Ns::M, local);
        match self.align_at {
            Some(number) => element.with_attr_ns(Ns::M, "alnAt", number.to_string()),
            None => element,
        }
    }
}

macro_rules! tokens {
    ($($(#[$doc:meta])* $name:ident { $($(#[$variant_doc:meta])* $variant:ident = $token:literal),* $(,)? })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($(#[$variant_doc])* $variant,)* }

        impl Value for $name {
            fn read(element: &Element) -> Option<Self> {
                match element.attr("val")? {
                    $($token => Some(Self::$variant),)*
                    _ => None,
                }
            }

            fn write(&self, local: &str) -> Element {
                element(local, match self { $(Self::$variant => $token,)* })
            }
        }
    )*};
}

tokens! {
    /// The style of the letters of a run (`m:sty`).
    LetterStyle {
        Plain = "p",
        Bold = "b",
        Italic = "i",
        BoldItalic = "bi",
    }
    /// The alphabet of the letters of a run (`m:scr`).
    Alphabet {
        Roman = "roman",
        Script = "script",
        Fraktur = "fraktur",
        DoubleStruck = "double-struck",
        SansSerif = "sans-serif",
        Monospace = "monospace",
    }
    /// How a fraction is drawn (`m:type`).
    FractionKind {
        Bar = "bar",
        /// The numerator is raised before a slash.
        Skewed = "skw",
        /// Both parts are on the line with a slash between them.
        Linear = "lin",
        /// One part over the other without a bar, as in a binomial coefficient.
        NoBar = "noBar",
    }
    /// The place of a bar or of a group character.
    Side {
        Top = "top",
        Bottom = "bot",
    }
    /// The place of the limits of an operator (`m:limLoc`).
    LimitPlace {
        UnderOver = "undOvr",
        SubSuperscript = "subSup",
    }
    /// What of an array or a matrix is set on the baseline of the text (`m:baseJc`).
    BaseAlignment {
        Top = "top",
        Center = "center",
        Inline = "inline",
        Bottom = "bot",
    }
    /// How brackets grow (`m:shp`).
    BracketShape {
        /// They are as far above the axis of the line as below it.
        Centered = "centered",
        /// They cover their content and no more.
        Match = "match",
    }
    /// The alignment of a column of a matrix (`m:mcJc`).
    ColumnAlignment {
        Left = "left",
        Center = "center",
        Right = "right",
    }
    /// The alignment of equations on lines of their own (`m:jc`).
    Justification {
        Left = "left",
        Right = "right",
        Center = "center",
        /// The equations are aligned at their left edges, and the block of them is centred.
        CenterGroup = "centerGroup",
    }
    /// Where a line is broken at an operator (`m:brkBin`).
    OperatorBreak {
        Before = "before",
        After = "after",
        /// The operator ends the line and begins the next one.
        Repeat = "repeat",
    }
    /// The signs of a subtraction that is broken with [`OperatorBreak::Repeat`] (`m:brkBinSub`).
    SubtractionBreak {
        MinusMinus = "--",
        MinusPlus = "-+",
        PlusMinus = "+-",
    }
}

/// How far the rows or columns of an array are apart: a rule, with a number for some of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spacing {
    /// Multiples of a line, or of an em for columns.
    Lines(f64),
    /// A length in twentieths of a point.
    Exact(i32),
}

impl Spacing {
    /// The spacing of `m:rSpRule` with `m:rSp`, or of `m:cGpRule` with `m:cGp`.
    pub(crate) fn of(rule: Option<i32>, amount: Option<i32>) -> Self {
        let amount = amount.unwrap_or(0).clamp(0, 31_680);
        match rule.unwrap_or(0) {
            1 => Self::Lines(1.5),
            2 => Self::Lines(2.0),
            3 => Self::Exact(amount),
            4 => Self::Lines(f64::from(amount) / 2.0),
            _ => Self::Lines(1.0),
        }
    }
}

macro_rules! properties {
    ($($(#[$doc:meta])* $name:ident { $($(#[$field_doc:meta])* $field:ident: $type:ty = $local:literal),* $(,)? })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct $name { $($(#[$field_doc])* pub $field: Option<$type>,)* }

        impl $name {
            /// Takes a child of the properties element. `false` when it is not one of these.
            pub(crate) fn take(&mut self, child: &Element) -> bool {
                match child.local.as_str() {
                    $($local => match Value::read(child) {
                        Some(value) => self.$field = Some(value),
                        None => return false,
                    },)*
                    _ => return false,
                }
                true
            }

            pub(crate) fn write(&self, out: &mut Element) {
                $(if let Some(value) = &self.$field {
                    out.push(value.write($local));
                })*
            }
        }
    )*};
}

properties! {
    /// An accent over its base (`m:accPr`).
    AccentProperties {
        /// A circumflex when the file says nothing.
        character: Sign = "chr",
    }
    /// A bar over or under its base (`m:barPr`).
    BarProperties {
        /// Under it when the file says nothing.
        side: Side = "pos",
    }
    /// A box that groups its content without drawing anything (`m:boxPr`).
    BoxProperties {
        /// The content has the room and the breaks of an operator.
        operator: bool = "opEmu",
        /// No line is broken inside.
        no_break: bool = "noBreak",
        /// The content is a differential, with room before it.
        differential: bool = "diff",
        line_break: Break = "brk",
        align: bool = "aln",
    }
    /// A box with borders and lines through its content (`m:borderBoxPr`).
    BorderBoxProperties {
        hide_top: bool = "hideTop",
        hide_bottom: bool = "hideBot",
        hide_left: bool = "hideLeft",
        hide_right: bool = "hideRight",
        strike_horizontal: bool = "strikeH",
        strike_vertical: bool = "strikeV",
        /// From the bottom left to the top right.
        strike_up: bool = "strikeBLTR",
        /// From the top left to the bottom right.
        strike_down: bool = "strikeTLBR",
    }
    /// Brackets around one or more arguments (`m:dPr`).
    DelimiterProperties {
        /// A left parenthesis when the file says nothing.
        open: Sign = "begChr",
        /// A vertical line when the file says nothing.
        separator: Sign = "sepChr",
        close: Sign = "endChr",
        /// They grow when the file says nothing.
        grow: bool = "grow",
        shape: BracketShape = "shp",
    }
    /// Equations under each other (`m:eqArrPr`).
    EquationArrayProperties {
        base: BaseAlignment = "baseJc",
        /// The array is as wide as the room for it, which puts equation numbers at the margin.
        full_width: bool = "maxDist",
        object_distance: bool = "objDist",
        row_rule: i32 = "rSpRule",
        row_spacing: i32 = "rSp",
    }
    /// A fraction (`m:fPr`).
    FractionProperties {
        kind: FractionKind = "type",
    }
    /// A character that is stretched over or under its base (`m:groupChrPr`).
    GroupCharacterProperties {
        /// A brace when the file says nothing.
        character: Sign = "chr",
        /// The side of the character. Under the base when the file says nothing.
        side: Side = "pos",
        /// Which of the two parts is on the baseline, the upper or the lower one. The upper one
        /// when the file says nothing.
        baseline: Side = "vertJc",
    }
    /// A matrix without its columns (`m:mPr`).
    MatrixSpacing {
        base: BaseAlignment = "baseJc",
        /// Empty cells show no placeholder.
        hide_placeholders: bool = "plcHide",
        row_rule: i32 = "rSpRule",
        column_rule: i32 = "cGpRule",
        row_spacing: i32 = "rSp",
        /// The least width of a column in twentieths of a point.
        column_width: i32 = "cSp",
        column_gap: i32 = "cGp",
    }
    /// A sum, an integral or another large operator with limits (`m:naryPr`).
    NaryProperties {
        /// An integral when the file says nothing.
        character: Sign = "chr",
        limits: LimitPlace = "limLoc",
        /// The operator is as high as its operand.
        grow: bool = "grow",
        hide_lower: bool = "subHide",
        hide_upper: bool = "supHide",
    }
    /// A base that is only partly there (`m:phantPr`).
    PhantomProperties {
        /// It is drawn when the file says nothing.
        show: bool = "show",
        zero_width: bool = "zeroWid",
        zero_ascent: bool = "zeroAsc",
        zero_descent: bool = "zeroDesc",
        /// The room around it is that of its content.
        transparent: bool = "transp",
    }
    /// A root (`m:radPr`).
    RadicalProperties {
        hide_degree: bool = "degHide",
    }
    /// A base with a subscript and a superscript (`m:sSubSupPr`).
    SubSuperscriptProperties {
        /// Both scripts begin at one place, and the superscript is not moved for a slanted base.
        align_scripts: bool = "alnScr",
    }
    /// The settings of a document for all its equations (`m:mathPr`).
    MathDefaults {
        font: String = "mathFont",
        operator_break: OperatorBreak = "brkBin",
        subtraction_break: SubtractionBreak = "brkBinSub",
        /// Fractions of equations on lines of their own are as small as those in text.
        small_fractions: bool = "smallFrac",
        /// Equations on lines of their own use the large forms.
        display: bool = "dispDef",
        /// The lengths are in twentieths of a point.
        left_margin: i32 = "lMargin",
        right_margin: i32 = "rMargin",
        justification: Justification = "defJc",
        space_before: i32 = "preSp",
        space_after: i32 = "postSp",
        /// Between equations of one paragraph.
        space_between: i32 = "interSp",
        /// Between the lines of one equation.
        space_within: i32 = "intraSp",
        /// How far the lines of an equation after the first one are moved in.
        wrap_indent: i32 = "wrapIndent",
        /// They are at the right margin instead.
        wrap_right: bool = "wrapRight",
        integral_limits: LimitPlace = "intLim",
        nary_limits: LimitPlace = "naryLim",
    }
}

impl MathDefaults {
    /// Reads `m:mathPr` of the settings of a document.
    pub fn read(element: &Element) -> Self {
        let mut defaults = Self::default();
        for child in element.elements() {
            defaults.take(child);
        }
        defaults
    }

    /// The settings as `m:mathPr`.
    pub fn to_element(&self) -> Element {
        let mut element = Element::new(Ns::M, "mathPr");
        self.write(&mut element);
        element
    }
}
