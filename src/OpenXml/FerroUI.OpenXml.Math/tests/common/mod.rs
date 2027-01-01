//! What the tests have in common.

#![allow(dead_code)] // Each test uses a part of it.

use ferroui_openxml_math::{Alphabet, Argument, Item, Kind, LetterStyle, Run};

/// The structure of an argument in short: the name of each object with its arguments in
/// brackets, and the text between them. Text that is no mathematics is in quotation marks, and
/// upright letters begin with a dot.
pub fn show(argument: &Argument) -> String {
    argument
        .items
        .iter()
        .map(|item| match item {
            Item::Run(run) => show_run(run),
            Item::Other(element) => format!("<{}>", element.local),
            Item::Object(object) => {
                let arguments: Vec<String> = object.arguments.iter().map(show).collect();
                format!("{}[{}]", name(&object.kind), arguments.join("; "))
            }
        })
        .collect()
}

fn show_run(run: &Run) -> String {
    if run.properties.is_normal {
        return format!("\"{}\"", run.text);
    }
    let literal = if run.properties.is_literal { "!" } else { "" };
    let alphabet = match run.properties.alphabet {
        None | Some(Alphabet::Roman) => "",
        Some(Alphabet::Script) => "S",
        Some(Alphabet::Fraktur) => "F",
        Some(Alphabet::DoubleStruck) => "D",
        Some(Alphabet::SansSerif) => "N",
        Some(Alphabet::Monospace) => "M",
    };
    let style = match run.properties.style {
        Some(LetterStyle::Plain) => ".",
        Some(LetterStyle::Bold) => "*.",
        Some(LetterStyle::BoldItalic) => "*",
        _ => "",
    };
    format!("{literal}{alphabet}{style}{}", run.text)
}

pub fn name(kind: &Kind) -> String {
    let sign = |sign: Option<char>| sign.map_or("-".to_owned(), String::from);
    match kind {
        Kind::Accent(accent) => format!("acc {:X}", accent.sign().map_or(0, u32::from)),
        Kind::Bar(_) => "bar".into(),
        Kind::Box(_) => "box".into(),
        Kind::BorderBox(_) => "border".into(),
        Kind::Delimiter(own) => format!("d {}{}", sign(own.open_sign()), sign(own.close_sign())),
        Kind::EquationArray(_) => "eqarr".into(),
        Kind::Fraction(own) => match own.kind {
            None => "f".into(),
            Some(kind) => format!("f {kind:?}"),
        },
        Kind::Function => "func".into(),
        Kind::GroupCharacter(group) => format!("group {}", sign(group.sign())),
        Kind::LowerLimit => "low".into(),
        Kind::UpperLimit => "upp".into(),
        Kind::Matrix(matrix) => format!("m {:?}", matrix.rows),
        Kind::Nary(nary) => format!("nary {}", sign(nary.sign())),
        Kind::Phantom(_) => "phantom".into(),
        Kind::Radical(_) => "rad".into(),
        Kind::PreScript => "pre".into(),
        Kind::Subscript => "sub".into(),
        Kind::SubSuperscript(_) => "subsup".into(),
        Kind::Superscript => "sup".into(),
        Kind::Container(element) => element.local.to_string(),
    }
}
