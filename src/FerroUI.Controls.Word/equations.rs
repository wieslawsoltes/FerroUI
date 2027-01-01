//! What an equation can be built of: structures, symbols and whole equations, in groups as the
//! galleries of a ribbon or a pane have them.

use crate::canvas::WordCanvas;
use crate::session::WordSession;
use ferroui_base::media::{Color, DrawingContext};
use ferroui_base::{Matrix, Rect};
use ferroui_controls_office::SceneTarget;
use ferroui_controls_office::{Tile, TileGroup};
use ferroui_drawingml::color::Rgba;
use ferroui_word_layout::equations::{
    BorderBoxProperties, FractionKind, LayoutOptions, Math, MathLayout, RunFormat, Selection, Side,
    Template,
};
use std::cell::OnceCell;
use std::rc::Rc;

/// What goes into the equation when an item is chosen.
#[derive(Clone, Debug, PartialEq)]
pub enum EquationContent {
    /// A structure around what is selected.
    Template(Template),
    /// A sign, or the name of a function.
    Sign(&'static str),
    /// Something that is ready, in the linear format.
    Ready(&'static str),
}

/// Something to choose for an equation.
#[derive(Clone, Debug, PartialEq)]
pub struct EquationItem {
    pub name: &'static str,
    pub content: EquationContent,
}

/// Items that belong together.
#[derive(Clone, Debug, PartialEq)]
pub struct EquationGroup {
    pub name: &'static str,
    pub items: Vec<EquationItem>,
}

fn structure(name: &'static str, template: Template) -> EquationItem {
    EquationItem {
        name,
        content: EquationContent::Template(template),
    }
}

fn ready(name: &'static str, text: &'static str) -> EquationItem {
    EquationItem {
        name,
        content: EquationContent::Ready(text),
    }
}

fn large(name: &'static str, sign: char, has_lower: bool, has_upper: bool) -> EquationItem {
    structure(
        name,
        Template::Nary {
            sign,
            has_lower,
            has_upper,
            limits: None,
        },
    )
}

fn brackets(name: &'static str, open: Option<char>, close: Option<char>) -> EquationItem {
    structure(
        name,
        Template::Delimiter {
            open,
            close,
            parts: 1,
        },
    )
}

fn matrix(
    name: &'static str,
    rows: usize,
    columns: usize,
    brackets: Option<(char, char)>,
) -> EquationItem {
    structure(
        name,
        Template::Matrix {
            rows,
            columns,
            open: brackets.map(|(open, _)| open),
            close: brackets.map(|(_, close)| close),
        },
    )
}

fn group(name: &'static str, items: Vec<EquationItem>) -> EquationGroup {
    EquationGroup { name, items }
}

/// The structures: fractions, scripts, roots and the others.
pub fn equation_structures() -> Vec<EquationGroup> {
    let arrow = |name, sign, side| structure(name, Template::Arrow { sign, side });
    let bracket = |name, sign, side| structure(name, Template::GroupCharacter { sign, side });
    let noted = |name, sign, side| structure(name, Template::GroupWithLimit { sign, side });
    let function = |name: &'static str| structure(name, Template::Function(name.to_owned()));
    let limit = |name: &'static str| structure(name, Template::FunctionWithLimit(name.to_owned()));
    vec![
        group(
            "Fractions",
            vec![
                structure("Stacked fraction", Template::Fraction(FractionKind::Bar)),
                structure("Skewed fraction", Template::Fraction(FractionKind::Skewed)),
                structure("Linear fraction", Template::Fraction(FractionKind::Linear)),
                structure("Stack", Template::Fraction(FractionKind::NoBar)),
                ready("dy over dx", "dy/dx"),
                ready("Partial derivative", "∂y/∂x"),
                ready("Delta y over delta x", "Δy/Δx"),
                ready("Pi over 2", "π/2"),
            ],
        ),
        group(
            "Scripts",
            vec![
                structure("Superscript", Template::Superscript),
                structure("Subscript", Template::Subscript),
                structure("Subscript and superscript", Template::SubSuperscript),
                structure("Scripts in front", Template::PreScript),
                ready("x squared", "x^2"),
                ready("x sub y squared", "x_(y^2)"),
                ready("e to the minus i omega t", "e^(-iωt)"),
            ],
        ),
        group(
            "Roots",
            vec![
                structure("Square root", Template::Radical { has_degree: false }),
                structure("Root with degree", Template::Radical { has_degree: true }),
                ready("Cubic root", "√(3&x)"),
                ready("Root of a sum of squares", "√(a^2+b^2)"),
            ],
        ),
        group(
            "Integrals",
            vec![
                large("Integral", '∫', false, false),
                large("Integral with limits", '∫', true, true),
                large("Double integral", '∬', false, false),
                large("Double integral with limits", '∬', true, true),
                large("Triple integral", '∭', false, false),
                large("Contour integral", '∮', false, false),
                large("Contour integral with limits", '∮', true, true),
                large("Surface integral", '∯', false, false),
                large("Volume integral", '∰', false, false),
            ],
        ),
        group(
            "Large operators",
            vec![
                large("Sum", '∑', false, false),
                large("Sum with limits", '∑', true, true),
                large("Sum with lower limit", '∑', true, false),
                large("Product", '∏', false, false),
                large("Product with limits", '∏', true, true),
                large("Coproduct with limits", '∐', true, true),
                large("Union with limits", '⋃', true, true),
                large("Intersection with limits", '⋂', true, true),
                large("Disjunction with limits", '⋁', true, true),
                large("Conjunction with limits", '⋀', true, true),
            ],
        ),
        group(
            "Brackets",
            vec![
                brackets("Parentheses", Some('('), Some(')')),
                brackets("Square brackets", Some('['), Some(']')),
                brackets("Curly brackets", Some('{'), Some('}')),
                brackets("Angle brackets", Some('⟨'), Some('⟩')),
                brackets("Floor", Some('⌊'), Some('⌋')),
                brackets("Ceiling", Some('⌈'), Some('⌉')),
                brackets("Absolute value", Some('|'), Some('|')),
                brackets("Norm", Some('‖'), Some('‖')),
                brackets("Left curly bracket", Some('{'), None),
                brackets("Right curly bracket", None, Some('}')),
                structure(
                    "Parentheses with separator",
                    Template::Delimiter {
                        open: Some('('),
                        close: Some(')'),
                        parts: 2,
                    },
                ),
                structure(
                    "Angle brackets with separator",
                    Template::Delimiter {
                        open: Some('⟨'),
                        close: Some('⟩'),
                        parts: 2,
                    },
                ),
                structure("Two cases", Template::Cases { rows: 2 }),
                structure("Three cases", Template::Cases { rows: 3 }),
                ready("Binomial coefficient", "(n¦k)"),
            ],
        ),
        group(
            "Functions",
            vec![
                structure("Function", Template::Function(String::new())),
                function("sin"),
                function("cos"),
                function("tan"),
                function("cot"),
                function("sec"),
                function("csc"),
                function("sinh"),
                function("cosh"),
                function("tanh"),
                ready("Inverse sine", "sin^(-1)⁡x"),
                ready("Inverse cosine", "cos^(-1)⁡x"),
                ready("Inverse tangent", "tan^(-1)⁡x"),
            ],
        ),
        group(
            "Limits and logarithms",
            vec![
                function("log"),
                function("ln"),
                limit("lim"),
                limit("min"),
                limit("max"),
                structure("Limit below", Template::LowerLimit),
                structure("Limit above", Template::UpperLimit),
                ready("Exponential limit", "lim┬(n→∞)⁡(1+1/n)^n"),
            ],
        ),
        group(
            "Accents",
            vec![
                structure("Hat", Template::Accent('\u{302}')),
                structure("Check", Template::Accent('\u{30C}')),
                structure("Tilde", Template::Accent('\u{303}')),
                structure("Bar", Template::Accent('\u{305}')),
                structure("Dot", Template::Accent('\u{307}')),
                structure("Two dots", Template::Accent('\u{308}')),
                structure("Three dots", Template::Accent('\u{20DB}')),
                structure("Acute", Template::Accent('\u{301}')),
                structure("Grave", Template::Accent('\u{300}')),
                structure("Breve", Template::Accent('\u{306}')),
                structure("Right arrow above", Template::Accent('\u{20D7}')),
                structure("Left arrow above", Template::Accent('\u{20D6}')),
                structure("Overbar", Template::Bar(Side::Top)),
                structure("Underbar", Template::Bar(Side::Bottom)),
                bracket("Brace above", '⏞', Side::Top),
                bracket("Brace below", '⏟', Side::Bottom),
                noted("Brace above with text", '⏞', Side::Top),
                noted("Brace below with text", '⏟', Side::Bottom),
                structure(
                    "Boxed formula",
                    Template::BorderBox(BorderBoxProperties::default()),
                ),
            ],
        ),
        group(
            "Operators",
            vec![
                ready("Equal by definition", "≝"),
                ready("Colon equal", "≔"),
                ready("Equal with delta", "≜"),
                ready("Measured by", "≞"),
                arrow("Right arrow with text above", '→', Side::Top),
                arrow("Right arrow with text below", '→', Side::Bottom),
                arrow("Left arrow with text above", '←', Side::Top),
                arrow("Left arrow with text below", '←', Side::Bottom),
                arrow("Double right arrow with text above", '⇒', Side::Top),
                arrow("Two-way arrow with text above", '↔', Side::Top),
            ],
        ),
        group(
            "Matrices",
            vec![
                matrix("1 by 2 matrix", 1, 2, None),
                matrix("2 by 1 matrix", 2, 1, None),
                matrix("2 by 2 matrix", 2, 2, None),
                matrix("2 by 3 matrix", 2, 3, None),
                matrix("3 by 2 matrix", 3, 2, None),
                matrix("3 by 3 matrix", 3, 3, None),
                matrix("2 by 2 matrix in parentheses", 2, 2, Some(('(', ')'))),
                matrix("2 by 2 matrix in brackets", 2, 2, Some(('[', ']'))),
                matrix("Determinant", 2, 2, Some(('|', '|'))),
                matrix("Norm of a matrix", 2, 2, Some(('‖', '‖'))),
                ready("Identity matrix, 2 by 2", "(■(1&0@0&1))"),
                ready("Identity matrix, 3 by 3", "(■(1&0&0@0&1&0@0&0&1))"),
                ready("Matrix with dots", "(■(a_11&⋯&a_1n@⋮&⋱&⋮@a_m1&⋯&a_mn))"),
                structure("Aligned equations", Template::EquationArray { rows: 2 }),
            ],
        ),
    ]
}

/// The signs of each group, apart by spaces.
const SIGNS: [(&str, &str); 9] = [
    (
        "Basic Math",
        "± ∞ = ≠ ~ × ÷ ! ∝ < ≪ > ≫ ≤ ≥ ∓ ≅ ≈ ≡ ∀ ∁ ∂ √ ∛ ∜ ∪ ∩ ∅ % ° ℉ ℃ ∆ ∇ ∃ ∄ ∈ ∋ ← ↑ → ↓ ↔ ∴ + − ¬ α β γ δ ε ϵ θ ϑ μ π ρ σ τ φ ω * ∙ ⋮ ⋯ ⋰ ⋱ ℵ ℶ ∎",
    ),
    (
        "Greek Letters",
        "α β γ δ ε ϵ ζ η θ ϑ ι κ λ μ ν ξ ο π ϖ ρ ϱ σ ς τ υ φ ϕ χ ψ ω Α Β Γ Δ Ε Ζ Η Θ Ι Κ Λ Μ Ν Ξ Ο Π Ρ Σ Τ Υ Φ Χ Ψ Ω",
    ),
    (
        "Letter-Like Symbols",
        "∀ ∁ ℂ ∂ ð ℇ Ϝ ℊ ℋ ℌ ℍ ℎ ℏ ℐ ℑ ı ϰ ℒ ℓ ℕ ℘ ℙ ℚ ℛ ℜ ℝ ℤ ℨ Å ℬ ℰ ∃ ∄ ℱ ℳ ℴ ℵ ℶ ℷ ℸ",
    ),
    (
        "Operators",
        "+ − ÷ × ± ∓ ∝ ∕ * ∘ ∙ ⋅ ∩ ∪ ⊎ ⊓ ⊔ ∧ ∨ = ≠ < > ≤ ≥ ≮ ≯ ≰ ≱ ≡ ∼ ≃ ≈ ≅ ≢ ≄ ≉ ≇ ∝ ≪ ≫ ∈ ∋ ∉ ⊂ ⊃ ⊆ ⊇ ≺ ≻ ≼ ≽ ⊏ ⊐ ⊑ ⊒ ∥ ⊥ ⊢ ⊣ ⋈ ≍ ∔ ∸ ⋒ ⋓ ⊞ ⊟ ⊠ ⊡ ⋆ ⋄ ∗ ⊕ ⊖ ⊗ ⊘ ⊙ ⊛ ⊚ † ‡ ⋉ ⋊ ⋋ ⋌ ⋏ ⋎ ∴ ∵ ⋘ ⋙ ≦ ≧ ≲ ≳ ⋖ ⋗ ≶ ⋚ ≷ ⋛ ≑ ≒ ≓ ∽ ≊ ⋍ ≼ ≽ ⋞ ⋟ ≾ ≿ ⋐ ⋑ ⊲ ⊳ ⊴ ⊵ ⊩ ⊪ ⊫ ≏ ≎ ≖ ≗ ≜ ≐ ⋔ ≬ ⊨",
    ),
    (
        "Arrows",
        "← → ↑ ↓ ↔ ↕ ⇐ ⇒ ⇑ ⇓ ⇔ ⇕ ⟵ ⟶ ⟷ ⟸ ⟹ ⟺ ↗ ↖ ↘ ↙ ↚ ↛ ↮ ⇍ ⇏ ⇎ ⇠ ⇢ ↤ ↦ ⟻ ⟼ ↩ ↪ ↼ ↽ ⇀ ⇁ ↿ ↾ ⇃ ⇂ ⇋ ⇌ ⇇ ⇉ ⇈ ⇊ ⇆ ⇄ ↫ ↬ ↢ ↣ ↰ ↱ ↲ ↳ ⇚ ⇛ ↞ ↠ ↶ ↷ ↺ ↻ ⊸ ↭ ↜ ↝ ⇜ ⇝",
    ),
    (
        "Negated Relations",
        "≠ ≮ ≯ ≰ ≱ ≢ ≁ ≄ ≉ ≇ ≭ ≨ ≩ ⊀ ⊁ ⋠ ⋡ ∉ ∌ ⊄ ⊅ ⊈ ⊉ ⊊ ⊋ ⋢ ⋣ ⋤ ⋥ ⋦ ⋧ ⋨ ⋩ ∤ ∦ ⊬ ⊭ ⊮ ⊯ ⋪ ⋫ ⋬ ⋭ ∄",
    ),
    (
        "Scripts",
        "𝒜 ℬ 𝒞 𝒟 ℰ ℱ 𝒢 ℋ ℐ 𝒥 𝒦 ℒ ℳ 𝒩 𝒪 𝒫 𝒬 ℛ 𝒮 𝒯 𝒰 𝒱 𝒲 𝒳 𝒴 𝒵",
    ),
    (
        "Fraktur and Double-Struck",
        "𝔄 𝔅 ℭ 𝔇 𝔈 𝔉 𝔊 ℌ ℑ 𝔍 𝔎 𝔏 𝔐 𝔑 𝔒 𝔓 𝔔 ℜ 𝔖 𝔗 𝔘 𝔙 𝔚 𝔛 𝔜 ℨ 𝔸 𝔹 ℂ 𝔻 𝔼 𝔽 𝔾 ℍ 𝕀 𝕁 𝕂 𝕃 𝕄 ℕ 𝕆 ℙ ℚ ℝ 𝕊 𝕋 𝕌 𝕍 𝕎 𝕏 𝕐 ℤ",
    ),
    (
        "Geometry",
        "∟ ∠ ∡ ∢ ⊾ ⊿ ⋕ ⊥ ∤ ∥ ∦ ∶ ∷ ∴ ∵ ∎",
    ),
];

/// The signs in groups.
pub fn equation_symbols() -> Vec<EquationGroup> {
    let item = |sign: &'static str| EquationItem {
        name: sign,
        content: EquationContent::Sign(sign),
    };
    SIGNS
        .iter()
        .map(|(name, signs)| group(name, signs.split(' ').map(item).collect()))
        .collect()
}

/// Whole equations that many documents have.
pub fn known_equations() -> EquationGroup {
    group(
        "Equations",
        vec![
            ready("Area of a circle", "A=πr^2"),
            ready("Binomial theorem", "(x+a)^n=∑_(k=0)^n▒(n¦k) x^k a^(n-k)"),
            ready("Expansion of a sum", "(1+x)^n=1+nx/1!+(n(n-1) x^2)/2!+⋯"),
            ready(
                "Fourier series",
                "f(x)=a_0+∑_(n=1)^∞▒(a_n cos⁡(nπx/L)+b_n sin⁡(nπx/L))",
            ),
            ready("Pythagorean theorem", "a^2+b^2=c^2"),
            ready("Quadratic formula", "x=(-b±√(b^2-4ac))/2a"),
            ready("Taylor expansion", "e^x=1+x/1!+x^2/2!+x^3/3!+⋯,  -∞<x<∞"),
            ready(
                "Trigonometric identity",
                "sin⁡α±sin⁡β=2 sin⁡(1/2 (α±β)) cos⁡(1/2 (α∓β))",
            ),
        ],
    )
}

impl EquationItem {
    /// The item alone, as a gallery shows it.
    pub fn math(&self) -> Math {
        match &self.content {
            EquationContent::Template(template) => {
                let mut math = Math::default();
                if math.equations.is_empty() {
                    math.equations.push(Default::default());
                }
                math.insert_template(&Selection::default(), template);
                math
            }
            EquationContent::Sign(sign) | EquationContent::Ready(sign) => {
                Math::from_linear(sign, false)
            }
        }
    }

    /// A tile with the item for a gallery. `color` is the one of its text.
    pub fn tile(&self, session: &Rc<WordSession>, color: Color) -> Tile {
        let (session, math) = (Rc::downgrade(session), self.math());
        let known: OnceCell<Option<MathLayout>> = OnceCell::new();
        Tile::new(self.name, move |context, area| {
            let layout = known.get_or_init(|| {
                let session = session.upgrade()?;
                let fonts = session.layout(|layout, _| layout.math_fonts());
                let color = Rgba::from_rgb(color.to_uint32() & 0x00FF_FFFF);
                let options = LayoutOptions::new(RunFormat::new(16.0, color, ""));
                Some(fonts.lay_out(&math, &options))
            });
            if let Some(layout) = layout {
                draw(layout, context, area);
            }
        })
    }
}

/// Draws an equation into the middle of an area, smaller where it is too large for it.
fn draw(layout: &MathLayout, context: &mut DrawingContext, area: Rect) {
    let area = area.inflate(-3.0);
    let bounds = layout.bounds();
    if bounds.width <= 0.0 || bounds.height <= 0.0 {
        return;
    }
    let scale = (area.width / bounds.width)
        .min(area.height / bounds.height)
        .min(1.0);
    let center = bounds.center();
    let middle = area.center();
    let matrix = Matrix::create_translation(-center.x, -center.y)
        * Matrix::create_scale(scale, scale)
        * Matrix::create_translation(middle.x, middle.y);
    let state = context.push_transform(matrix);
    layout.scene().draw(&mut SceneTarget::new(context));
    context.pop(state);
}

/// The tiles of a group for a gallery.
pub fn equation_tiles(group: &EquationGroup, session: &Rc<WordSession>, color: Color) -> TileGroup {
    let tiles = group.items.iter();
    TileGroup::new(
        group.name,
        tiles.map(|item| item.tile(session, color)).collect(),
    )
}

impl WordCanvas {
    /// Puts an item at the caret of an equation. Outside of an equation it begins one.
    pub fn insert_equation_item(&self, item: &EquationItem) -> bool {
        match &item.content {
            EquationContent::Template(template) => self.insert_template(template),
            EquationContent::Sign(sign) => self.insert_sign(sign),
            EquationContent::Ready(_) => self.insert_equation(Some(item.math())),
        }
    }
}
