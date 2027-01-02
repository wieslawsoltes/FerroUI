//! The layouts, styles and colors that a new diagram can have. They have the identifiers and the
//! names of those that come with Office, so that other programs know them, but the definitions are
//! our own.

mod colors;
mod notation;
mod styles;

use crate::model::{ColorsDefinition, LayoutDefinition, StyleDefinition};
use ferroui_openxml::{Element, Ns};

/// The groups that a gallery shows layouts in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayoutCategory {
    List,
    Process,
    Cycle,
    Hierarchy,
    Relationship,
    Matrix,
    Pyramid,
    Picture,
}

impl LayoutCategory {
    pub const ALL: [Self; 8] = [
        Self::List,
        Self::Process,
        Self::Cycle,
        Self::Hierarchy,
        Self::Relationship,
        Self::Matrix,
        Self::Pyramid,
        Self::Picture,
    ];

    /// The name for a gallery, in English.
    pub fn name(self) -> &'static str {
        match self {
            Self::List => "List",
            Self::Process => "Process",
            Self::Cycle => "Cycle",
            Self::Hierarchy => "Hierarchy",
            Self::Relationship => "Relationship",
            Self::Matrix => "Matrix",
            Self::Pyramid => "Pyramid",
            Self::Picture => "Picture",
        }
    }

    /// The name in the files (`dgm:cat`).
    pub fn type_name(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Process => "process",
            Self::Cycle => "cycle",
            Self::Hierarchy => "hierarchy",
            Self::Relationship => "relationship",
            Self::Matrix => "matrix",
            Self::Pyramid => "pyramid",
            Self::Picture => "picture",
        }
    }
}

const LAYOUT: &str = "urn:microsoft.com/office/officeart/2005/8/layout/";
const STYLE: &str = "urn:microsoft.com/office/officeart/2005/8/quickstyle/";
const COLORS: &str = "urn:microsoft.com/office/officeart/2005/8/colors/";

/// The name at the end of an identifier. Files can have `#1` and so on behind it.
fn short_name<'a>(id: &'a str, start: &str) -> Option<&'a str> {
    let name = id.strip_prefix(start)?;
    Some(name.split_once('#').map_or(name, |(name, _)| name))
}

macro_rules! layouts {
    ($($kind:ident $id:literal $name:literal $($category:ident)+;)*) => {
        /// A layout of the gallery.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum LayoutKind {
            $(#[doc = $name] $kind,)*
        }

        impl LayoutKind {
            /// All layouts, in the order of the gallery.
            pub const ALL: &'static [Self] = &[$(Self::$kind,)*];

            /// The last part of the identifier, such as `process1`.
            pub fn short_id(self) -> &'static str {
                match self {
                    $(Self::$kind => $id,)*
                }
            }

            /// The name for a gallery, in English.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$kind => $name,)*
                }
            }

            /// The groups of the gallery that show the layout, with the main one first.
            pub fn categories(self) -> &'static [LayoutCategory] {
                match self {
                    $(Self::$kind => &[$(LayoutCategory::$category),+],)*
                }
            }

            fn text(self) -> &'static str {
                match self {
                    $(Self::$kind => include_str!(concat!("layouts/", $id, ".txt")),)*
                }
            }
        }
    };
}

layouts! {
    BasicBlockList "default" "Basic Block List" List;
    VerticalBulletList "vList2" "Vertical Bullet List" List;
    VerticalBoxList "list1" "Vertical Box List" List;
    HorizontalBulletList "hList1" "Horizontal Bullet List" List;
    VerticalBlockList "vList5" "Vertical Block List" List;
    GroupedList "lProcess2" "Grouped List" List Relationship;
    VerticalArrowList "vList6" "Vertical Arrow List" List Process;
    TableList "hList3" "Table List" List;
    TrapezoidList "hList6" "Trapezoid List" List Relationship;
    TargetList "target3" "Target List" List Relationship;
    BasicProcess "process1" "Basic Process" Process;
    BasicChevronProcess "chevron1" "Basic Chevron Process" Process;
    ClosedChevronProcess "hChevron3" "Closed Chevron Process" Process;
    VerticalChevronList "chevron2" "Vertical Chevron List" Process List;
    ContinuousBlockProcess "hProcess9" "Continuous Block Process" Process;
    BasicTimeline "hProcess11" "Basic Timeline" Process;
    VerticalProcess "process2" "Vertical Process" Process;
    SegmentedProcess "process4" "Segmented Process" Process List;
    BasicBendingProcess "process5" "Basic Bending Process" Process;
    RepeatingBendingProcess "bProcess3" "Repeating Bending Process" Process;
    StaggeredProcess "vProcess5" "Staggered Process" Process;
    UpwardArrow "arrow2" "Upward Arrow" Process;
    Equation "equation1" "Equation" Process Relationship;
    BasicCycle "cycle2" "Basic Cycle" Cycle;
    TextCycle "cycle1" "Text Cycle" Cycle;
    BlockCycle "cycle5" "Block Cycle" Cycle;
    NondirectionalCycle "cycle6" "Nondirectional Cycle" Cycle;
    MultidirectionalCycle "cycle7" "Multidirectional Cycle" Cycle;
    OrganizationChart "orgChart1" "Organization Chart" Hierarchy;
    Hierarchy "hierarchy1" "Hierarchy" Hierarchy;
    HorizontalHierarchy "hierarchy2" "Horizontal Hierarchy" Hierarchy;
    HierarchyList "hierarchy3" "Hierarchy List" Hierarchy List Relationship;
    LabeledHierarchy "hierarchy6" "Labeled Hierarchy" Hierarchy;
    BasicRadial "radial1" "Basic Radial" Relationship Cycle;
    DivergingRadial "radial5" "Diverging Radial" Relationship Cycle;
    BasicVenn "venn1" "Basic Venn" Relationship;
    LinearVenn "venn3" "Linear Venn" Relationship;
    BasicTarget "target1" "Basic Target" Relationship;
    Balance "balance1" "Balance" Relationship;
    Gear "gear1" "Gear" Relationship Process Cycle;
    BasicMatrix "matrix3" "Basic Matrix" Matrix;
    TitledMatrix "matrix1" "Titled Matrix" Matrix;
    GridMatrix "matrix2" "Grid Matrix" Matrix;
    BasicPyramid "pyramid1" "Basic Pyramid" Pyramid;
    InvertedPyramid "pyramid3" "Inverted Pyramid" Pyramid;
    PyramidList "pyramid2" "Pyramid List" Pyramid List;
    PictureCaptionList "pList1" "Picture Caption List" Picture List;
    VerticalPictureAccentList "vList3" "Vertical Picture Accent List" Picture List;
    VerticalPictureList "vList4" "Vertical Picture List" Picture List;
    ContinuousPictureList "hList7" "Continuous Picture List" Picture List;
}

impl LayoutKind {
    /// The identifier in the files.
    pub fn id(self) -> String {
        format!("{LAYOUT}{}", self.short_id())
    }

    pub fn category(self) -> LayoutCategory {
        self.categories()[0]
    }

    /// The layout that an identifier of a file stands for.
    pub fn from_id(id: &str) -> Option<Self> {
        let name = short_name(id, LAYOUT)?;
        Self::ALL
            .iter()
            .copied()
            .find(|kind| kind.short_id() == name)
    }

    /// The levels of the nodes that a new diagram has, which are empty.
    pub fn usual_levels(self) -> &'static [usize] {
        use LayoutKind as L;
        match self {
            L::OrganizationChart => &[0, 1, 1, 1],
            L::Hierarchy | L::HorizontalHierarchy | L::LabeledHierarchy => &[0, 1, 2, 2, 1, 2],
            L::HierarchyList => &[0, 1, 1, 0, 1, 1],
            L::TitledMatrix | L::BasicRadial | L::DivergingRadial => &[0, 1, 1, 1, 1],
            L::BasicMatrix | L::GridMatrix => &[0, 0, 0, 0],
            L::BasicBlockList
            | L::BasicCycle
            | L::TextCycle
            | L::BlockCycle
            | L::NondirectionalCycle
            | L::BasicBendingProcess
            | L::RepeatingBendingProcess => &[0, 0, 0, 0, 0],
            _ => &[0, 0, 0],
        }
    }

    /// The layout definition.
    pub fn definition(self) -> LayoutDefinition {
        let build = || {
            let mut root = Element::new(Ns::DGM, "layoutDef")
                .with_declaration(Ns::DGM)
                .with_declaration(Ns::A)
                .with_declaration(Ns::R)
                .with_attr("uniqueId", self.id());
            root.push(Element::new(Ns::DGM, "title").with_attr("val", self.name()));
            root.push(Element::new(Ns::DGM, "desc").with_attr("val", ""));
            let place = Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0);
            let categories = self.categories().iter().map(|category| {
                Element::new(Ns::DGM, "cat")
                    .with_attr("type", category.type_name())
                    .with_attr("pri", (1_000 * (place + 1)).to_string())
            });
            root.push(Element::new(Ns::DGM, "catLst").with_children(categories));
            root.push(notation::layout_node(self.text())?);
            LayoutDefinition::read(root).ok()
        };
        // The texts are a part of the program, and a test reads all of them.
        build().unwrap_or_else(|| unreachable!("the layout {} can be read", self.short_id()))
    }
}

macro_rules! styles {
    ($($kind:ident $id:literal $name:literal;)*) => {
        /// A style of the gallery.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum StyleKind {
            $(#[doc = $name] $kind,)*
        }

        impl StyleKind {
            /// All styles, in the order of the gallery.
            pub const ALL: &'static [Self] = &[$(Self::$kind,)*];

            fn short_id(self) -> &'static str {
                match self {
                    $(Self::$kind => $id,)*
                }
            }

            /// The name for a gallery, in English.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$kind => $name,)*
                }
            }
        }
    };
}

styles! {
    Simple "simple1" "Simple Fill";
    WhiteOutline "simple2" "White Outline";
    Subtle "simple3" "Subtle Effect";
    Moderate "simple4" "Moderate Effect";
    Intense "simple5" "Intense Effect";
    Polished "3d1" "Polished";
    Inset "3d2" "Inset";
    Cartoon "3d3" "Cartoon";
    Powder "3d4" "Powder";
    BrickScene "3d5" "Brick Scene";
    FlatScene "3d6" "Flat Scene";
    MetallicScene "3d7" "Metallic Scene";
    SunsetScene "3d8" "Sunset Scene";
    BirdsEyeScene "3d9" "Bird's Eye Scene";
}

impl StyleKind {
    /// The identifier in the files.
    pub fn id(self) -> String {
        format!("{STYLE}{}", self.short_id())
    }

    /// Whether the shapes look solid.
    pub fn is_solid(self) -> bool {
        self.short_id().starts_with("3d")
    }

    fn category(self) -> &'static str {
        if self.is_solid() {
            "3D"
        } else {
            "simple"
        }
    }

    fn priority(self) -> u32 {
        let number = self
            .short_id()
            .bytes()
            .last()
            .map_or(0, |digit| u32::from(digit - b'0'));
        (if self.is_solid() { 11_000 } else { 10_000 }) + number * 100
    }

    pub fn from_id(id: &str) -> Option<Self> {
        let name = short_name(id, STYLE)?;
        Self::ALL
            .iter()
            .copied()
            .find(|kind| kind.short_id() == name)
    }

    /// The style definition.
    pub fn definition(self) -> StyleDefinition {
        // The reader only refuses elements with another name.
        styles::style(self).unwrap_or_else(|| unreachable!("the style {} can be read", self.name()))
    }
}

/// The colors of the gallery: three that only use the text colors of the theme, five for each
/// accent, and five with several accents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ColorsKind {
    /// 0 for the text colors, 1 to 6 for an accent and 7 for several ones.
    group: u8,
    /// From 1.
    variant: u8,
}

impl ColorsKind {
    /// The colors of a new diagram: fills of the first accent.
    pub const DEFAULT: Self = Self {
        group: 1,
        variant: 2,
    };

    /// All colors, in the order of the gallery.
    pub fn all() -> impl Iterator<Item = Self> {
        [0, 7, 1, 2, 3, 4, 5, 6].into_iter().flat_map(|group| {
            let count = if group == 0 { 3 } else { 5 };
            (1..=count).map(move |variant| Self { group, variant })
        })
    }

    fn parts(self) -> (u8, u8) {
        (self.group, self.variant)
    }

    fn short_id(self) -> String {
        match self.group {
            7 => format!("colorful{}", self.variant),
            group => format!("accent{group}_{}", self.variant),
        }
    }

    /// The identifier in the files.
    pub fn id(self) -> String {
        format!("{COLORS}{}", self.short_id())
    }

    pub fn from_id(id: &str) -> Option<Self> {
        let name = short_name(id, COLORS)?;
        Self::all().find(|kind| kind.short_id() == name)
    }

    /// The accent of the theme that the colors are made from, when it is a single one.
    pub fn accent(self) -> Option<u8> {
        (1..=6).contains(&self.group).then_some(self.group)
    }

    /// The name for a gallery, in English.
    pub fn name(self) -> String {
        let (group, variant) = self.parts();
        match (group, variant) {
            (0, 1) => "Dark 1 Outline".to_owned(),
            (0, 2) => "Dark 2 Outline".to_owned(),
            (0, _) => "Dark 2 Fill".to_owned(),
            (7, 1) => "Colorful - Accent Colors".to_owned(),
            (7, _) => format!(
                "Colorful Range - Accent Colors {variant} to {}",
                variant + 1
            ),
            (_, 1) => format!("Colored Outline - Accent {group}"),
            (_, 2) => format!("Colored Fill - Accent {group}"),
            (_, 3) => format!("Gradient Range - Accent {group}"),
            (_, 4) => format!("Gradient Loop - Accent {group}"),
            (_, _) => format!("Transparent Gradient Range - Accent {group}"),
        }
    }

    fn category(self) -> &'static str {
        const NAMES: [&str; 8] = [
            "mainScheme",
            "accent1",
            "accent2",
            "accent3",
            "accent4",
            "accent5",
            "accent6",
            "colorful",
        ];
        NAMES[usize::from(self.group)]
    }

    fn priority(self) -> u32 {
        10_000 + 1_000 * u32::from(self.group % 7) + 100 * u32::from(self.variant)
    }

    /// The color definition.
    pub fn definition(self) -> ColorsDefinition {
        // The reader only refuses elements with another name.
        colors::colors(self)
            .unwrap_or_else(|| unreachable!("the colors {} can be read", self.name()))
    }
}

impl Default for ColorsKind {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The start of a definition of a style or of colors.
fn definition_root(name: &str, id: &str, category: &str, priority: u32) -> Element {
    let category = Element::new(Ns::DGM, "cat")
        .with_attr("type", category)
        .with_attr("pri", priority.to_string());
    Element::new(Ns::DGM, name)
        .with_declaration(Ns::DGM)
        .with_declaration(Ns::A)
        .with_attr("uniqueId", id)
        .with_child(Element::new(Ns::DGM, "title").with_attr("val", ""))
        .with_child(Element::new(Ns::DGM, "desc").with_attr("val", ""))
        .with_child(Element::new(Ns::DGM, "catLst").with_child(category))
}
