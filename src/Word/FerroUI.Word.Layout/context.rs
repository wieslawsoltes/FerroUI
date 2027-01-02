use crate::hyphens::Hyphens;
use crate::node::ParagraphNode;
use crate::units::half_points;
use ferroui_document_text::{Caps, FontSpec, RunStyle, TextContext, TextStyle};
use ferroui_openxml::Element;
use ferroui_word_model::resolve::{ParagraphFormat, Resolver};
use ferroui_word_model::*;
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// How revisions are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Markup {
    /// Inserted and deleted text with the colours of their authors.
    #[default]
    All,
    /// The text as it is when all revisions are accepted.
    Final,
    /// The text as it was before all revisions.
    Original,
}

/// How the text is put on pages.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Arrangement {
    /// As it is printed.
    #[default]
    Print,
    /// One page without an end that is this wide. It is made in parts that lie below each other
    /// without a gap, so that an edit changes only one of them. Notes are at the end of the
    /// document.
    Web { width: f64 },
    /// The text of each printed page in one column, without headers and footers and without what
    /// floats beside the text.
    Draft,
    /// Pages of another size in one column, without headers and footers.
    Read { width: f64, height: f64 },
}

impl Arrangement {
    /// Whether headers, footers and the edges of the paper are shown.
    pub fn has_edges(self) -> bool {
        self == Self::Print
    }

    /// Whether the pages lie below each other without a gap.
    pub fn is_seamless(self) -> bool {
        matches!(self, Self::Web { .. } | Self::Draft)
    }

    pub(crate) fn is_endless(self) -> bool {
        matches!(self, Self::Web { .. })
    }
}

/// What an outline shows of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outlining {
    /// The lowest level of headings that is shown, from 1 to 9, and with it only what is right
    /// under a heading that was unfolded. All text is shown without it.
    pub level: Option<u8>,
    /// Shows only the first line of each paragraph that is no heading.
    pub first_lines: bool,
    /// Shows all text with the same look.
    pub plain: bool,
}

/// What of a document is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Options {
    pub arrangement: Arrangement,
    pub markup: Markup,
    /// Shows hidden text.
    pub hidden_text: bool,
    /// Shows the codes of fields and not their results.
    pub field_codes: bool,
    /// Shows dotted boxes for the empty places of equations.
    pub placeholders: bool,
    /// Shows the body as an outline, where the paragraphs are indented by the level of their
    /// headings. It is for an endless page.
    pub outline: Option<Outlining>,
}

pub(crate) type Rgb = [u8; 3];

/// How a run looks: its fonts, and what is painted beside the glyphs.
pub(crate) struct Look {
    pub props: Arc<RunProps>,
    pub style: Rc<TextStyle>,
    /// Absent for the automatic colour.
    pub color: Option<Rgb>,
    /// The highlight or the shading.
    pub ground: Option<Rgb>,
    pub underline: Option<(UnderlineKind, Option<Rgb>)>,
    pub hidden: bool,
    /// The size of the font before it is made smaller for a superscript.
    pub size: f64,
}

/// What the layout of a document needs everywhere: the document, its effective formatting, the
/// fonts, and what was computed before.
pub(crate) struct Context {
    pub text: Rc<TextContext>,
    pub document: Document,
    pub resolver: Resolver,
    pub options: Options,
    /// The distances of two paragraphs add up.
    pub adds_spaces: bool,
    pub hyphens: Option<Hyphens>,
    looks: RefCell<FxHashMap<usize, Rc<Look>>>,
    shapes: RefCell<VecDeque<(Weak<ParagraphNode>, u64, usize)>>,
    pub stories: crate::page::Stories,
    /// The shapes that are as high as their text, by the address of their element.
    #[allow(clippy::type_complexity)] // The element keeps the address from being used again.
    pub fits: RefCell<FxHashMap<usize, (Arc<Element>, Option<Rc<crate::objects::Fit>>)>>,
    /// How many of them are measured at the moment, one in the other.
    pub fitting: Cell<usize>,
    /// The characters of the shapes that are kept.
    kept: Cell<usize>,
    clock: Cell<u64>,
}

/// The characters whose glyphs are kept; what is older is shaped again when it is needed.
const KEPT: usize = 1_500_000;

impl Context {
    pub fn new(text: Rc<TextContext>, document: &Document, options: Options) -> Self {
        let resolver = Resolver::new(document);
        Self {
            text,
            adds_spaces: resolver
                .settings()
                .compatibility_flag("doNotUseHTMLParagraphAutoSpacing"),
            hyphens: Hyphens::new(resolver.settings()),
            resolver,
            document: document.clone(),
            options,
            looks: RefCell::default(),
            shapes: RefCell::default(),
            stories: RefCell::default(),
            fits: RefCell::default(),
            fitting: Cell::new(0),
            kept: Cell::new(0),
            clock: Cell::new(0),
        }
    }

    pub fn compatibility_mode(&self) -> u32 {
        self.resolver.settings().compatibility_mode()
    }

    /// The time for the use of a shape.
    pub fn tick(&self) -> u64 {
        self.clock.set(self.clock.get() + 1);
        self.clock.get()
    }

    /// Notes that a paragraph has glyphs now, and drops those that were not used for long.
    pub fn keep(&self, node: &Rc<ParagraphNode>, length: usize) {
        let mut shapes = self.shapes.borrow_mut();
        shapes.push_back((Rc::downgrade(node), self.clock.get(), length));
        self.kept.set(self.kept.get() + length);
        let mut left = shapes.len();
        while self.kept.get() > KEPT && left > 1 {
            left -= 1;
            let Some((weak, time, length)) = shapes.pop_front() else {
                break;
            };
            match weak.upgrade() {
                Some(node) if node.touched.get() > time => {
                    shapes.push_back((weak, node.touched.get(), length));
                }
                node => {
                    self.kept.set(self.kept.get() - length);
                    if let Some(node) = node {
                        node.forget();
                    }
                }
            }
        }
    }

    /// The look of text with these properties in a paragraph.
    pub fn look(&self, props: &Arc<RunProps>, paragraph: &Arc<ParagraphFormat>) -> Rc<Look> {
        let found = self.resolver.run(props, paragraph);
        if self.options.outline.is_some_and(|outline| outline.plain) {
            let plain = Arc::new(RunProps {
                vanish: found.vanish,
                ..RunProps::default()
            });
            return self.look_of(self.resolver.run(&plain, paragraph));
        }
        self.look_of(found)
    }

    /// The look of effective properties.
    pub fn look_of(&self, props: Arc<RunProps>) -> Rc<Look> {
        let key = Arc::as_ptr(&props) as usize;
        if let Some(look) = self.looks.borrow().get(&key) {
            return look.clone();
        }
        let look = Rc::new(self.make_look(props));
        // The look keeps the properties, so their address stays theirs.
        self.looks.borrow_mut().insert(key, look.clone());
        look
    }

    fn make_look(&self, props: Arc<RunProps>) -> Look {
        let resolver = &self.resolver;
        let size = half_points(props.size.unwrap_or(20)).max(0.5);
        let complex_size = half_points(props.size_complex.or(props.size).unwrap_or(20)).max(0.5);
        let on = |value: Option<bool>| value.unwrap_or(false);
        let vertical = props.vertical.unwrap_or(VerticalPosition::Baseline);
        let (factor, lift) = match vertical {
            VerticalPosition::Baseline => (1.0, 0.0),
            VerticalPosition::Superscript => (0.65, 0.34),
            VerticalPosition::Subscript => (0.65, -0.14),
        };
        let family = |font: &Option<FontRef>, other: &Option<FontRef>| -> Arc<str> {
            let name = font
                .as_ref()
                .or(other.as_ref())
                .map(|font| resolver.font(font))
                .unwrap_or_default();
            if name.is_empty() {
                Arc::from("Times New Roman")
            } else {
                Arc::from(&*name)
            }
        };
        let font = |font: &Option<FontRef>, complex: bool| FontSpec {
            family: family(font, if complex { &None } else { &props.font_ascii }),
            size: (factor * if complex { complex_size } else { size }) as f32,
            weight: if on(if complex {
                props.bold_complex
            } else {
                props.bold
            }) {
                700
            } else {
                400
            },
            italic: on(if complex {
                props.italic_complex
            } else {
                props.italic
            }),
        };
        let complex = on(props.complex) || on(props.right_to_left);
        let ligatures = props.ligatures.unwrap_or(Ligatures::None);
        let style = RunStyle {
            fonts: [
                font(&props.font_ascii, false),
                font(&props.font_high_ansi, false),
                font(&props.font_east_asia, false),
                font(&props.font_complex, true),
            ],
            east_asian_hint: props.font_hint == Some(FontHint::EastAsia),
            complex,
            right_to_left: on(props.right_to_left),
            caps: if on(props.caps) {
                Caps::All
            } else if on(props.small_caps) {
                Caps::Small
            } else {
                Caps::None
            },
            spacing: props.spacing.unwrap_or(0) as f32 / 15.0,
            scale: props.scale.unwrap_or(100).clamp(1, 600) as f32 / 100.0,
            rise: (half_points(props.position.unwrap_or(0)) + lift * size) as f32,
            kerning: props
                .kern
                .is_some_and(|least| least > 0 && props.size.unwrap_or(20) >= least),
            ligatures: matches!(ligatures, Ligatures::All)
                || ligatures.name().to_ascii_lowercase().contains("standard"),
            contextual: complex || on(props.contextual_alternates),
            features: features(&props, ligatures),
            language: match (complex, props.font_hint) {
                (true, _) => &props.language_complex,
                (_, Some(FontHint::EastAsia)) => &props.language_east_asia,
                _ => &props.language,
            }
            .as_ref()
            .map(|language| Arc::from(&**language)),
        };
        let highlight = props.highlight.and_then(Highlight::rgb);
        Look {
            style: self.text.style(&style),
            color: props.color.as_ref().and_then(|color| resolver.rgb(color)),
            ground: highlight.or_else(|| {
                props
                    .shading
                    .as_ref()
                    .and_then(|shading| resolver.shade(shading))
            }),
            underline: props
                .underline
                .filter(|line| line.kind != UnderlineKind::None)
                .map(|line| {
                    (
                        line.kind,
                        line.color.as_ref().and_then(|color| resolver.rgb(color)),
                    )
                }),
            hidden: on(props.vanish) || on(props.special_vanish),
            size: size.max(if complex { complex_size } else { size }),
            props,
        }
    }

    /// Whether a character style is the one of links.
    pub fn is_hyperlink(&self, style: &str) -> bool {
        let style = self.resolver.styles().get(style);
        style.is_some_and(|style| style.name.eq_ignore_ascii_case("hyperlink"))
    }

    /// The style of a look with another font.
    pub fn with_font(&self, look: &Look, family: &str) -> Rc<TextStyle> {
        let mut style = look.style.style().clone();
        let family: Arc<str> = Arc::from(family);
        for font in &mut style.fonts {
            font.family = family.clone();
        }
        self.text.style(&style)
    }
}

fn features(
    props: &RunProps,
    ligatures: Ligatures,
) -> Vec<ferroui_rendering_contracts::media::FontFeature> {
    use ferroui_rendering_contracts::media::FontFeature;
    let mut names: Vec<String> = Vec::new();
    let ligatures = ligatures.name().to_ascii_lowercase();
    if ligatures == "all" || ligatures.contains("discretional") {
        names.push("dlig".into());
    }
    if ligatures == "all" || ligatures.contains("historical") {
        names.push("hlig".into());
    }
    match props.number_form {
        Some(NumberForm::Lining) => names.push("lnum".into()),
        Some(NumberForm::OldStyle) => names.push("onum".into()),
        _ => {}
    }
    match props.number_spacing {
        Some(NumberSpacing::Proportional) => names.push("pnum".into()),
        Some(NumberSpacing::Tabular) => names.push("tnum".into()),
        _ => {}
    }
    names.extend(
        props
            .stylistic_sets
            .iter()
            .flatten()
            .map(|set| format!("ss{set:02}")),
    );
    names.iter().map(|name| FontFeature::parse(name)).collect()
}
