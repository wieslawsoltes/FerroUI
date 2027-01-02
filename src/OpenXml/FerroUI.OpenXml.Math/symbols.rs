//! The names of characters, `\alpha` for α. LaTeX and the linear format have most of them in
//! common.

use std::collections::HashMap;
use std::sync::LazyLock;

/// Each character with its names. The first name is the one that LaTeX is written with.
const COMMON: &[(char, &str)] = &[
    // Greek.
    ('α', "alpha"),
    ('β', "beta"),
    ('γ', "gamma"),
    ('δ', "delta"),
    ('ϵ', "epsilon"),
    ('ε', "varepsilon"),
    ('ζ', "zeta"),
    ('η', "eta"),
    ('θ', "theta"),
    ('ϑ', "vartheta"),
    ('ι', "iota"),
    ('κ', "kappa"),
    ('ϰ', "varkappa"),
    ('λ', "lambda"),
    ('μ', "mu"),
    ('ν', "nu"),
    ('ξ', "xi"),
    ('ο', "omicron"),
    ('π', "pi"),
    ('ϖ', "varpi"),
    ('ρ', "rho"),
    ('ϱ', "varrho"),
    ('σ', "sigma"),
    ('ς', "varsigma"),
    ('τ', "tau"),
    ('υ', "upsilon"),
    ('ϕ', "phi"),
    ('φ', "varphi"),
    ('χ', "chi"),
    ('ψ', "psi"),
    ('ω', "omega"),
    ('Γ', "Gamma"),
    ('Δ', "Delta"),
    ('Θ', "Theta"),
    ('Λ', "Lambda"),
    ('Ξ', "Xi"),
    ('Π', "Pi"),
    ('Σ', "Sigma"),
    ('Υ', "Upsilon"),
    ('Φ', "Phi"),
    ('Ψ', "Psi"),
    ('Ω', "Omega"),
    // Letters and figures.
    ('ℏ', "hbar hslash"),
    ('ℓ', "ell"),
    ('ı', "imath"),
    ('ȷ', "jmath"),
    ('ℜ', "Re"),
    ('ℑ', "Im"),
    ('℘', "wp"),
    ('ℵ', "aleph"),
    ('ℶ', "beth bet"),
    ('ℷ', "gimel"),
    ('ℸ', "daleth dalet"),
    ('℧', "mho"),
    ('∂', "partial"),
    ('∞', "infty"),
    ('∅', "emptyset varnothing"),
    ('∇', "nabla"),
    ('∀', "forall"),
    ('∃', "exists"),
    ('∄', "nexists"),
    ('¬', "neg lnot"),
    ('⊤', "top"),
    ('⊥', "bot perp"),
    ('∠', "angle"),
    ('∡', "measuredangle"),
    ('∢', "sphericalangle"),
    ('△', "triangle bigtriangleup"),
    ('▽', "triangledown bigtriangledown"),
    ('□', "square"),
    ('◊', "lozenge Diamond"),
    ('♭', "flat"),
    ('♮', "natural"),
    ('♯', "sharp"),
    ('♠', "spadesuit"),
    ('♡', "heartsuit"),
    ('♢', "diamondsuit"),
    ('♣', "clubsuit"),
    ('°', "degree"),
    ('′', "prime"),
    ('‵', "backprime"),
    ('…', "ldots dots dotsc"),
    ('⋯', "cdots dotsb dotsm"),
    ('⋮', "vdots"),
    ('⋱', "ddots"),
    ('⋰', "iddots adots rddots"),
    ('§', "S"),
    ('¶', "P"),
    ('£', "pounds"),
    // Operators.
    ('±', "pm"),
    ('∓', "mp"),
    ('×', "times"),
    ('÷', "div"),
    ('⋅', "cdot"),
    ('∗', "ast"),
    ('⋆', "star"),
    ('∘', "circ"),
    ('∙', "bullet"),
    ('⋄', "diamond"),
    ('∩', "cap"),
    ('∪', "cup"),
    ('⊎', "uplus"),
    ('⊓', "sqcap"),
    ('⊔', "sqcup"),
    ('⋒', "Cap"),
    ('⋓', "Cup"),
    ('∧', "wedge land"),
    ('∨', "vee lor"),
    ('⊻', "veebar"),
    ('⊕', "oplus"),
    ('⊖', "ominus"),
    ('⊗', "otimes"),
    ('⊘', "oslash"),
    ('⊙', "odot"),
    ('⊚', "circledcirc"),
    ('⊛', "circledast"),
    ('⊞', "boxplus"),
    ('⊟', "boxminus"),
    ('⊠', "boxtimes"),
    ('⊡', "boxdot"),
    ('∖', "setminus smallsetminus"),
    ('≀', "wr"),
    ('†', "dagger"),
    ('‡', "ddagger"),
    ('⋉', "ltimes"),
    ('⋊', "rtimes"),
    ('⋈', "bowtie"),
    ('∔', "dotplus"),
    ('⊲', "lhd triangleleft"),
    ('⊳', "rhd triangleright"),
    // Relations.
    ('≤', "le leq"),
    ('≥', "ge geq"),
    ('≠', "ne neq"),
    ('≪', "ll"),
    ('≫', "gg"),
    ('⋘', "lll"),
    ('⋙', "ggg"),
    ('≦', "leqq"),
    ('≧', "geqq"),
    ('⩽', "leqslant"),
    ('⩾', "geqslant"),
    ('≲', "lesssim"),
    ('≳', "gtrsim"),
    ('≶', "lessgtr"),
    ('≷', "gtrless"),
    ('≡', "equiv"),
    ('∼', "sim"),
    ('≃', "simeq"),
    ('≈', "approx"),
    ('≅', "cong"),
    ('≍', "asymp"),
    ('≐', "doteq"),
    ('≔', "coloneq coloneqq"),
    ('≕', "eqcolon"),
    ('≜', "triangleq"),
    ('∝', "propto varpropto"),
    ('≺', "prec"),
    ('≻', "succ"),
    ('≼', "preceq preccurlyeq"),
    ('≽', "succeq succcurlyeq"),
    ('⊂', "subset"),
    ('⊃', "supset"),
    ('⊆', "subseteq"),
    ('⊇', "supseteq"),
    ('⊊', "subsetneq"),
    ('⊋', "supsetneq"),
    ('⊄', "nsubset"),
    ('⊈', "nsubseteq"),
    ('⊏', "sqsubset"),
    ('⊐', "sqsupset"),
    ('⊑', "sqsubseteq"),
    ('⊒', "sqsupseteq"),
    ('∈', "in"),
    ('∋', "ni owns"),
    ('∉', "notin"),
    ('⊢', "vdash"),
    ('⊣', "dashv"),
    ('⊨', "models vDash"),
    ('⊩', "Vdash"),
    ('∣', "mid"),
    ('∤', "nmid"),
    ('∥', "parallel"),
    ('∦', "nparallel"),
    ('⌣', "smile"),
    ('⌢', "frown"),
    ('≮', "nless"),
    ('≯', "ngtr"),
    ('≰', "nleq"),
    ('≱', "ngeq"),
    ('≁', "nsim"),
    ('≇', "ncong"),
    ('∴', "therefore"),
    ('∵', "because"),
    ('≬', "between"),
    // Arrows.
    ('→', "to rightarrow"),
    ('←', "gets leftarrow"),
    ('↔', "leftrightarrow"),
    ('⇒', "Rightarrow"),
    ('⇐', "Leftarrow"),
    ('⇔', "Leftrightarrow"),
    ('↑', "uparrow"),
    ('↓', "downarrow"),
    ('↕', "updownarrow"),
    ('⇑', "Uparrow"),
    ('⇓', "Downarrow"),
    ('⇕', "Updownarrow"),
    ('⟶', "longrightarrow"),
    ('⟵', "longleftarrow"),
    ('⟷', "longleftrightarrow"),
    ('⟹', "Longrightarrow implies"),
    ('⟸', "Longleftarrow impliedby"),
    ('⟺', "Longleftrightarrow iff"),
    ('↦', "mapsto"),
    ('⟼', "longmapsto"),
    ('↗', "nearrow"),
    ('↘', "searrow"),
    ('↙', "swarrow"),
    ('↖', "nwarrow"),
    ('↩', "hookleftarrow"),
    ('↪', "hookrightarrow"),
    ('↼', "leftharpoonup"),
    ('↽', "leftharpoondown"),
    ('⇀', "rightharpoonup"),
    ('⇁', "rightharpoondown"),
    ('⇌', "rightleftharpoons"),
    ('⇋', "leftrightharpoons"),
    ('⇄', "rightleftarrows"),
    ('⇆', "leftrightarrows"),
    ('↛', "nrightarrow"),
    ('↚', "nleftarrow"),
    ('⇏', "nRightarrow"),
    ('⇍', "nLeftarrow"),
    ('↝', "rightsquigarrow leadsto"),
    ('↠', "twoheadrightarrow"),
    ('↣', "rightarrowtail"),
    ('↺', "circlearrowleft"),
    ('↻', "circlearrowright"),
    // Large operators.
    ('∑', "sum"),
    ('∏', "prod"),
    ('∐', "coprod amalg"),
    ('∫', "int"),
    ('∬', "iint"),
    ('∭', "iiint"),
    ('⨌', "iiiint"),
    ('∮', "oint"),
    ('∯', "oiint"),
    ('∰', "oiiint"),
    ('∱', "cwint"),
    ('∲', "coint"),
    ('∳', "aoint"),
    ('⋂', "bigcap"),
    ('⋃', "bigcup"),
    ('⋀', "bigwedge"),
    ('⋁', "bigvee"),
    ('⨀', "bigodot"),
    ('⨁', "bigoplus"),
    ('⨂', "bigotimes"),
    ('⨄', "biguplus"),
    ('⨆', "bigsqcup"),
    // Brackets.
    ('⟨', "langle bra"),
    ('⟩', "rangle ket"),
    ('⌈', "lceil"),
    ('⌉', "rceil"),
    ('⌊', "lfloor"),
    ('⌋', "rfloor"),
    ('⟦', "llbracket Lbrack"),
    ('⟧', "rrbracket Rbrack"),
    ('⟪', "lAngle"),
    ('⟫', "rAngle"),
    ('⎰', "lmoustache"),
    ('⎱', "rmoustache"),
    ('‖', "Vert lVert rVert norm"),
];

/// Names that only the linear format has: its operators, spaces and marks.
const LINEAR: &[(char, &str)] = &[
    ('√', "sqrt"),
    ('∛', "cbrt"),
    ('∜', "qdrt"),
    ('/', "over"),
    ('¦', "atop"),
    ('⒞', "choose"),
    ('∕', "ldiv ldivide"),
    ('⁄', "sdiv sdivide"),
    ('⊘', "ndiv"),
    ('■', "matrix"),
    ('█', "eqarray"),
    ('Ⓒ', "cases"),
    ('⒨', "pmatrix"),
    ('⒱', "vmatrix"),
    ('⒩', "Vmatrix"),
    ('ⓢ', "bmatrix"),
    ('Ⓢ', "Bmatrix"),
    ('▒', "of naryand"),
    ('├', "open left"),
    ('┤', "close right"),
    ('〖', "begin"),
    ('〗', "end"),
    ('│', "vbar"),
    ('{', "lbrace"),
    ('}', "rbrace"),
    ('[', "lbrack"),
    (']', "rbrack"),
    ('┴', "above"),
    ('┬', "below"),
    ('^', "sup"),
    ('_', "sub"),
    ('□', "box"),
    ('▭', "rect"),
    ('⟡', "phantom"),
    ('⬄', "hphantom"),
    ('⇳', "vphantom"),
    ('⬍', "smash"),
    ('⬆', "asmash"),
    ('⬇', "dsmash"),
    ('⬌', "hsmash"),
    ('¯', "overbar"),
    ('▁', "underbar"),
    ('⏞', "overbrace"),
    ('⏟', "underbrace"),
    ('⏜', "overparen"),
    ('⏝', "underparen"),
    ('⎴', "overbracket"),
    ('⎵', "underbracket"),
    ('⏠', "overshell"),
    ('⏡', "undershell"),
    ('\u{302}', "hat"),
    ('\u{303}', "tilde"),
    ('\u{304}', "bar"),
    ('\u{305}', "Bar"),
    ('\u{306}', "breve"),
    ('\u{307}', "dot"),
    ('\u{308}', "ddot"),
    ('\u{20DB}', "dddot"),
    ('\u{20DC}', "ddddot"),
    ('\u{30C}', "check"),
    ('\u{301}', "acute"),
    ('\u{300}', "grave"),
    ('\u{30A}', "ring"),
    ('\u{20D7}', "vec tvec"),
    ('\u{20D1}', "rhvec"),
    ('\u{20D6}', "lvec"),
    ('\u{20D0}', "lhvec"),
    ('\u{332}', "ubar"),
    ('″', "pprime"),
    ('‴', "ppprime"),
    ('⁗', "pppprime"),
    ('ⅅ', "Dd"),
    ('ⅆ', "dd"),
    ('ⅇ', "ee"),
    ('ⅈ', "ii"),
    ('ⅉ', "jj"),
    ('Å', "Angstrom"),
    ('∆', "inc"),
    ('⊥', "bot"),
    ('\u{2061}', "funcapply"),
    ('\u{2062}', "itimes"),
    ('\u{200B}', "zwsp"),
    ('\u{200A}', "hairsp"),
    ('\u{2009}', "thinsp"),
    ('\u{205F}', "medsp"),
    ('\u{2005}', "thicksp"),
    ('\u{2004}', "vthicksp"),
    ('\u{2002}', "ensp"),
    ('\u{2003}', "emsp quad"),
    ('\u{A0}', "nbsp"),
    ('\u{2007}', "numsp"),
];

/// Functions whose names are set upright. Those with limits under them are marked.
const FUNCTIONS: &[(&str, bool)] = &[
    ("sin", false),
    ("cos", false),
    ("tan", false),
    ("cot", false),
    ("sec", false),
    ("csc", false),
    ("sinh", false),
    ("cosh", false),
    ("tanh", false),
    ("coth", false),
    ("sech", false),
    ("csch", false),
    ("arcsin", false),
    ("arccos", false),
    ("arctan", false),
    ("arccot", false),
    ("arcsec", false),
    ("arccsc", false),
    ("arsinh", false),
    ("arcosh", false),
    ("artanh", false),
    ("arg", false),
    ("deg", false),
    ("dim", false),
    ("exp", false),
    ("hom", false),
    ("ker", false),
    ("lg", false),
    ("ln", false),
    ("log", false),
    ("erf", false),
    ("sgn", false),
    ("tr", false),
    ("det", true),
    ("gcd", true),
    ("inf", true),
    ("lim", true),
    ("limsup", true),
    ("liminf", true),
    ("max", true),
    ("min", true),
    ("sup", true),
    ("Pr", true),
];

struct Table {
    characters: HashMap<&'static str, char>,
    names: HashMap<char, &'static str>,
    linear: HashMap<&'static str, char>,
    functions: HashMap<&'static str, bool>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let pairs = |list: &'static [(char, &'static str)]| {
        list.iter()
            .flat_map(|(character, names)| names.split(' ').map(move |name| (name, *character)))
    };
    let first = |(character, names): &(char, &'static str)| {
        (*character, names.split(' ').next().unwrap_or(names))
    };
    Table {
        characters: pairs(COMMON).collect(),
        names: COMMON.iter().map(first).collect(),
        linear: pairs(LINEAR).collect(),
        functions: FUNCTIONS.iter().copied().collect(),
    }
});

/// The character of a name in LaTeX.
pub(crate) fn latex_character(name: &str) -> Option<char> {
    TABLE.characters.get(name).copied()
}

/// The name that LaTeX is written with.
pub(crate) fn latex_name(character: char) -> Option<&'static str> {
    TABLE.names.get(&character).copied()
}

/// The character of a name in the linear format. Letters of an alphabet have names as
/// `\doubleR`, `\scriptL` and `\frakturg`.
pub(crate) fn linear_character(name: &str) -> Option<char> {
    use crate::model::{Alphabet, LetterStyle};
    if let Some(character) = TABLE
        .linear
        .get(name)
        .or_else(|| TABLE.characters.get(name))
    {
        return Some(*character);
    }
    let alphabets = [
        ("double", Alphabet::DoubleStruck),
        ("script", Alphabet::Script),
        ("fraktur", Alphabet::Fraktur),
    ];
    alphabets.into_iter().find_map(|(prefix, alphabet)| {
        let mut letters = name.strip_prefix(prefix)?.chars();
        match (letters.next(), letters.next()) {
            (Some(letter), None) if letter.is_ascii_alphabetic() => Some(crate::alphabet::styled(
                letter,
                Some(alphabet),
                Some(LetterStyle::Plain),
            )),
            _ => None,
        }
    })
}

/// Whether a word is the name of a function, and whether limits go under it.
pub(crate) fn function(name: &str) -> Option<bool> {
    TABLE.functions.get(name).copied()
}

/// Upper case Greek letters are upright where an equation is typed.
pub(crate) fn is_upright_greek(character: char) -> bool {
    matches!(character, 'Α'..='Ω' | 'ϴ')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stand_for_one_character() {
        for list in [COMMON, LINEAR] {
            let mut known = HashMap::new();
            for (character, names) in list {
                for name in names.split(' ') {
                    assert!(
                        name.chars().all(|letter| letter.is_ascii_alphabetic()),
                        "{name}"
                    );
                    assert_eq!(known.insert(name, character), None, "{name}");
                }
            }
        }
        assert_eq!(latex_character("alpha"), Some('α'));
        assert_eq!(latex_name('≤'), Some("le"));
        assert_eq!(linear_character("box"), Some('□'));
        assert_eq!(linear_character("Gamma"), Some('Γ'));
        assert_eq!(linear_character("doubleR"), Some('ℝ'));
        assert_eq!(linear_character("doubleRR"), None);
        assert_eq!(function("lim"), Some(true));
        assert_eq!(function("sin"), Some(false));
        assert_eq!(function("sinn"), None);
    }
}
