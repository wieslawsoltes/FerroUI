//! The look of the characters that are selected, wherever they are: in the text and in shapes, in
//! a part of a chart, in a node of a SmartArt graphic or in an equation.

use crate::colors::Colors;
use crate::look::Kept;
use crate::{charts, diagrams};
use ferroui_controls_office::PaletteColor;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::text::{self as drawn, CharacterProperties, TextFont};
use ferroui_word_layout::equations::{Item, Math, Selection as Part};
use ferroui_word_model::edit::{next_size, Editor, Format, Toggle};
use ferroui_word_model::{
    Document, FontRef, Position, RunProps, ThemeFont, Underline, UnderlineKind, VerticalPosition,
};
use std::sync::Arc;

/// How far text above and below the line is moved, in thousandths of a percent of its size.
const RAISED: i32 = 30_000;
const LOWERED: i32 = -25_000;

/// The lines under text in documents and in drawings.
const LINES: [(UnderlineKind, drawn::UnderlineKind); 18] = [
    (UnderlineKind::None, drawn::UnderlineKind::None),
    (UnderlineKind::Single, drawn::UnderlineKind::Single),
    (UnderlineKind::Words, drawn::UnderlineKind::Words),
    (UnderlineKind::Double, drawn::UnderlineKind::Double),
    (UnderlineKind::Thick, drawn::UnderlineKind::Heavy),
    (UnderlineKind::Dotted, drawn::UnderlineKind::Dotted),
    (
        UnderlineKind::DottedHeavy,
        drawn::UnderlineKind::DottedHeavy,
    ),
    (UnderlineKind::Dash, drawn::UnderlineKind::Dash),
    (UnderlineKind::DashedHeavy, drawn::UnderlineKind::DashHeavy),
    (UnderlineKind::DashLong, drawn::UnderlineKind::DashLong),
    (
        UnderlineKind::DashLongHeavy,
        drawn::UnderlineKind::DashLongHeavy,
    ),
    (UnderlineKind::DotDash, drawn::UnderlineKind::DotDash),
    (
        UnderlineKind::DashDotHeavy,
        drawn::UnderlineKind::DotDashHeavy,
    ),
    (UnderlineKind::DotDotDash, drawn::UnderlineKind::DotDotDash),
    (
        UnderlineKind::DashDotDotHeavy,
        drawn::UnderlineKind::DotDotDashHeavy,
    ),
    (UnderlineKind::Wave, drawn::UnderlineKind::Wavy),
    (UnderlineKind::WavyHeavy, drawn::UnderlineKind::WavyHeavy),
    (UnderlineKind::WavyDouble, drawn::UnderlineKind::WavyDouble),
];

/// What changes the characters of a drawing: it gets what they say themselves, and that with what
/// they inherit.
type Change<'c> = &'c dyn Fn(&mut CharacterProperties, &CharacterProperties);

/// The characters of the selected part of a chart or of a graphic. `None` when neither is
/// selected.
fn drawn_characters(editor: &Editor) -> Option<CharacterProperties> {
    if let Some((space, part)) = charts::formatted_part(editor) {
        return Some(space.characters_of(part));
    }
    let diagram = diagrams::diagram(editor)?;
    let first = || diagram.outline().into_iter().next().map(|entry| entry.id);
    let node = diagrams::node(editor).or_else(first)?;
    let paragraph = diagram.text(&node)?.paragraphs.first()?;
    let run = paragraph.runs.first().map(|run| &run.properties);
    let properties = run.or(paragraph.end.as_ref());
    Some(properties.map_or_else(Default::default, |own| CharacterProperties::clone(own)))
}

/// Changes the characters of the selected part of a chart or of a graphic. `None` when neither is
/// selected.
fn change_drawn(editor: &mut Editor, change: Change<'_>) -> Option<bool> {
    let in_chart = charts::change_part(editor, |chart, space, part| {
        chart.change_characters(space, part, change)
    });
    if in_chart.is_some() {
        return in_chart;
    }
    let all = diagrams::diagram(editor)?.outline();
    let node = diagrams::node(editor);
    let nodes = all
        .into_iter()
        .map(|entry| entry.id)
        .filter(|id| node.as_ref().is_none_or(|node| node == id));
    Some(diagrams::change_diagram(editor, false, |diagram| {
        let mut is_done = false;
        for id in nodes {
            let Some(mut text) = diagram.text(&id).cloned() else {
                continue;
            };
            text.change_characters(text.all(), |own| {
                let known = own.clone();
                change(own, &known);
            });
            is_done |= diagram.set_text_body(&id, text);
        }
        is_done
    }))
}

/// What a font of a document is in a drawing.
fn to_drawn_font(font: &FontRef) -> TextFont {
    let name = match font {
        FontRef::Name(name) => name,
        FontRef::Theme(font) => match font {
            ThemeFont::MajorAscii | ThemeFont::MajorHAnsi => "+mj-lt",
            ThemeFont::MajorEastAsia => "+mj-ea",
            ThemeFont::MajorBidi => "+mj-cs",
            ThemeFont::MinorAscii | ThemeFont::MinorHAnsi => "+mn-lt",
            ThemeFont::MinorEastAsia => "+mn-ea",
            ThemeFont::MinorBidi => "+mn-cs",
        },
    };
    TextFont::new(name)
}

/// Lays properties of text in a document on those of characters in a drawing.
fn apply(own: &mut CharacterProperties, over: &RunProps, colors: &Colors) {
    if let Some(size) = over.size {
        own.size = Some(size * 50);
    }
    own.bold = over.bold.or(own.bold);
    own.italic = over.italic.or(own.italic);
    if let Some(line) = over.underline {
        let known = LINES.iter().find(|(kind, _)| *kind == line.kind);
        own.underline = known.map(|(_, kind)| *kind);
    }
    match (over.strike, over.double_strike) {
        (Some(true), _) => own.strike = Some(drawn::StrikeKind::Single),
        (_, Some(true)) => own.strike = Some(drawn::StrikeKind::Double),
        (None, None) => {}
        _ => own.strike = Some(drawn::StrikeKind::None),
    }
    match (over.caps, over.small_caps) {
        (Some(true), _) => own.caps = Some(drawn::TextCaps::All),
        (_, Some(true)) => own.caps = Some(drawn::TextCaps::Small),
        (None, None) => {}
        _ => own.caps = Some(drawn::TextCaps::None),
    }
    if let Some(vertical) = over.vertical {
        own.baseline = Some(match vertical {
            VerticalPosition::Baseline => 0,
            VerticalPosition::Superscript => RAISED,
            VerticalPosition::Subscript => LOWERED,
        });
    }
    if let Some(spacing) = over.spacing {
        own.spacing = Some(spacing * 5);
    }
    if let Some(from) = over.kern {
        own.kerning = Some(from * 50);
    }
    if let Some(color) = &over.color {
        own.fill = colors.to_palette(color).to_drawing().map(Fill::Solid);
    }
    if let Some(highlight) = over.highlight {
        own.highlight = highlight
            .rgb()
            .map(|[r, g, b]| DrawingColor::rgb(u32::from_be_bytes([0, r, g, b])));
    }
    let fonts = [
        (over.font_ascii.as_ref(), &mut own.latin),
        (over.font_east_asia.as_ref(), &mut own.east_asian),
        (over.font_complex.as_ref(), &mut own.complex),
    ];
    for (font, place) in fonts {
        if let Some(font) = font {
            *place = Some(to_drawn_font(font));
        }
    }
    if let Some(language) = &over.language {
        own.language = Some(language.as_str().into());
    }
    own.no_proof = over.no_proof.or(own.no_proof);
}

/// What characters in a drawing look like, as properties of text in a document.
fn to_format(characters: &CharacterProperties, editor: &Editor) -> Format {
    let colors = Colors::of_document(editor.document());
    let mut run = RunProps::usual();
    (run.size, run.size_complex) = (None, None);
    if let Some(size) = characters.size {
        run.set_size(size / 50);
    }
    run.bold = Some(characters.bold == Some(true));
    run.italic = Some(characters.italic == Some(true));
    let line = characters.underline.and_then(|line| {
        let known = LINES.iter().find(|(_, kind)| *kind == line);
        known.map(|(kind, _)| *kind)
    });
    run.underline = Some(Underline {
        kind: line.unwrap_or(UnderlineKind::None),
        color: None,
    });
    run.strike = Some(characters.strike == Some(drawn::StrikeKind::Single));
    run.double_strike = Some(characters.strike == Some(drawn::StrikeKind::Double));
    run.caps = Some(characters.caps == Some(drawn::TextCaps::All));
    run.small_caps = Some(characters.caps == Some(drawn::TextCaps::Small));
    run.vertical = Some(match characters.baseline.unwrap_or(0) {
        0 => VerticalPosition::Baseline,
        1.. => VerticalPosition::Superscript,
        _ => VerticalPosition::Subscript,
    });
    run.spacing = Some(characters.spacing.unwrap_or(0) / 5);
    run.kern = Some(characters.kerning.unwrap_or(0) / 50);
    if let Some(Fill::Solid(color)) = &characters.fill {
        let palette = PaletteColor::from_drawing(color).unwrap_or_else(|| {
            let seen = colors.rgba(color).to_color();
            PaletteColor::Rgb(u32::from_be_bytes([0, seen.r, seen.g, seen.b]))
        });
        run.color = Some(colors.to_model(palette));
    }
    run.language = characters.language.as_deref().map(Into::into);
    run.no_proof = Some(characters.no_proof == Some(true));
    let theme = &editor.document().theme;
    let name = |font: Option<&TextFont>, usual: &str| {
        let name = font.map_or(usual, |font| &font.typeface);
        match name {
            "+mj-lt" => theme.major.latin.clone(),
            "+mn-lt" => theme.minor.latin.clone(),
            "+mj-ea" => theme.major.east_asian.clone(),
            "+mn-ea" => theme.minor.east_asian.clone(),
            name => name.into(),
        }
    };
    let font = name(characters.latin.as_ref(), "+mn-lt");
    let font_east_asia = name(characters.east_asian.as_ref(), "+mn-ea");
    run.font_ascii = Some(FontRef::Name(font.clone()));
    run.font_high_ansi = run.font_ascii.clone();
    Format {
        run,
        font: Some(font),
        font_east_asia: Some(font_east_asia),
        ..Format::default()
    }
}

// ----- Equations -----

/// The equation with the caret: where it is, what is in it, and the part that is selected.
fn equation(editor: &Editor) -> Option<(Position, Math, Part)> {
    let known = Kept::of(editor)?.equation.borrow();
    let (at, part) = known.as_ref()?;
    let selection = editor.selection();
    if !selection.is_caret() || selection.focus != *at {
        return None;
    }
    let math = Math::read(&editor.document().equation_at(at)?.element);
    Some((at.clone(), math, part.clone()))
}

fn apply_to_equation(
    math: &mut Math,
    part: &Part,
    document: &Document,
    change: &dyn Fn(&mut RunProps),
) {
    math.change_formats(part, &mut |known| {
        let mut props = known.map(RunProps::read).unwrap_or_default();
        change(&mut props);
        props.to_element(document)
    });
}

/// Changes the selected part of the equation with the caret, or all of it when nothing of it is
/// selected.
fn change_equation(editor: &mut Editor, change: &dyn Fn(&mut RunProps)) -> Option<bool> {
    let (at, mut math, part) = equation(editor)?;
    let part = if part.is_empty() {
        Part {
            anchor: math.start(),
            focus: math.end(),
        }
    } else {
        part
    };
    apply_to_equation(&mut math, &part, editor.document(), change);
    Some(editor.set_equation(&at, Arc::new(math.to_element()), None))
}

/// Types a sign at the caret, in an equation or in the text.
pub(crate) fn insert_sign(editor: &mut Editor, sign: &str) -> bool {
    let Some((at, mut math, part)) = equation(editor) else {
        return editor.insert_text(sign);
    };
    let caret = math.insert_text(&part, sign);
    let element = math.to_element();
    if let Some(kept) = Kept::of(editor) {
        // The canvas goes on from here.
        *kept.equation.borrow_mut() = Some((at.clone(), caret.into()));
    }
    editor.set_equation(&at, Arc::new(element), None)
}

// ----- Commands -----

/// The look of what is selected.
pub(crate) fn format(editor: &mut Editor) -> Format {
    if let Some(characters) = drawn_characters(editor) {
        let drawn = to_format(&characters, editor);
        let around = editor.format();
        return Format {
            paragraph: around.paragraph,
            paragraph_style: around.paragraph_style,
            list: around.list,
            ..drawn
        };
    }
    let mut format = editor.format();
    if let Some((_, math, part)) = equation(editor) {
        let here = part.range().start;
        let run = math.argument(&here).and_then(|argument| {
            let (index, _) = argument.item_at(here.offset)?;
            match &argument.items[index] {
                Item::Run(run) => run.format.as_deref().map(RunProps::read),
                _ => None,
            }
        });
        if let Some(run) = run {
            format.run.apply(&run);
        }
    }
    format
}

/// Gives what is selected properties of text.
pub(crate) fn format_text(editor: &mut Editor, over: &RunProps) -> bool {
    if charts::formatted_part(editor).is_some() || diagrams::diagram(editor).is_some() {
        let colors = Colors::of_document(editor.document());
        return change_drawn(editor, &|own, _| apply(own, over, &colors)) == Some(true);
    }
    let in_equation = change_equation(editor, &|props| props.apply(over));
    in_equation.unwrap_or_else(|| editor.format_text(over))
}

/// Turns a property on, or off where all that is selected has it.
pub(crate) fn toggle(editor: &mut Editor, toggle: Toggle) -> bool {
    let is_on = format(editor).has(toggle);
    format_text(editor, &toggle.props(!is_on))
}

/// Makes the characters larger or smaller, as [`next_size`] says.
pub(crate) fn grow(editor: &mut Editor, larger: bool, fine: bool) -> bool {
    let resize = |size: i32| next_size(size, larger, fine);
    let in_drawing = change_drawn(editor, &|own, known| {
        if let Some(size) = known.size {
            own.size = Some(resize(size / 50) * 50);
        }
    });
    let usual = editor.format().run.size.unwrap_or(22);
    in_drawing
        .or_else(|| {
            change_equation(editor, &|props| {
                props.set_size(resize(props.size.unwrap_or(usual)));
            })
        })
        .unwrap_or_else(|| editor.grow_text(larger, fine))
}

/// Takes the own look of the characters away.
pub(crate) fn clear(editor: &mut Editor) -> bool {
    let in_drawing = change_drawn(editor, &|own, _| {
        *own = CharacterProperties {
            language: own.language.take(),
            alternative_language: own.alternative_language.take(),
            click: own.click.take(),
            hover: own.hover.take(),
            ..CharacterProperties::default()
        };
    });
    in_drawing.unwrap_or_else(|| editor.clear_text_format())
}

/// Whether the characters are those of the document, which have more properties than others.
pub(crate) fn is_text(editor: &Editor) -> bool {
    drawn_characters(editor).is_none() && equation(editor).is_none()
}
