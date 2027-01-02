//! The parts of the format pane for characters, bullets and paragraphs: what the dialogs "Font",
//! "Bullets and Numbering", "Paragraph" and "Tabs" of PowerPoint have.

use super::form::{Form, Number};
use super::format::{from_inches, inches};
use crate::session::PresentationSession;
use ferroui_controls_office::format::{choose, palette_color};
use ferroui_controls_office::PaletteColor;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::text::{
    Bullet, BulletColor, BulletSize, CharacterProperties, ParagraphProperties, StrikeKind, TabAlignment, TabStop,
    TextAlignment, TextCaps, TextSpacing, UnderlineFill, UnderlineKind,
};
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_presentation::edit::Editor;

/// How many tab stops are shown.
const TABS: usize = 12;

fn has_text(editor: &Editor) -> bool {
    editor.text_format().has_text
}

/// Whether there are paragraphs to format, and not only the text of a chart.
fn has_paragraphs(editor: &Editor) -> bool {
    has_text(editor) && editor.laid_chart().is_none()
}

fn characters(editor: &Editor) -> CharacterProperties {
    editor.text_format().characters
}

fn paragraph(editor: &Editor) -> ParagraphProperties {
    editor.text_format().paragraph
}

fn shown(editor: &Editor, color: &DrawingColor) -> PaletteColor {
    palette_color::<PresentationSession>(editor, color, None)
}

pub(super) fn add_characters(form: &Form) {
    let part = form.section("Font", false, has_text);
    choose::<_, UnderlineKind>(
        &part,
        "Underline",
        |editor| characters(editor).underline,
        |editor, underline| {
            let underline = Some(underline);
            editor.format_characters("Underline", &CharacterProperties { underline, ..Default::default() });
        },
    );
    let lines = part.group(|editor| !matches!(characters(editor).underline, None | Some(UnderlineKind::None)));
    lines.color(
        "Underline color",
        Some("Automatic"),
        |editor| match characters(editor).underline_fill {
            Some(UnderlineFill::Own(Fill::Solid(color))) => Some(shown(editor, &color)),
            _ => Some(PaletteColor::None),
        },
        |editor, color| {
            let fill = color.to_drawing().map_or(UnderlineFill::Text, |color| UnderlineFill::Own(Fill::Solid(color)));
            let underline_fill = Some(fill);
            editor.format_characters("Underline Color", &CharacterProperties { underline_fill, ..Default::default() });
        },
    );
    choose::<_, StrikeKind>(
        &part,
        "Strikethrough",
        |editor| characters(editor).strike,
        |editor, strike| {
            let strike = Some(strike);
            editor.format_characters("Strikethrough", &CharacterProperties { strike, ..Default::default() });
        },
    );
    choose::<_, TextCaps>(
        &part,
        "Capitals",
        |editor| characters(editor).caps,
        |editor, caps| {
            let caps = Some(caps);
            editor.format_characters("Capitals", &CharacterProperties { caps, ..Default::default() });
        },
    );
    part.number(
        "Raised by",
        Number::PERCENT.from(-100.0, 100.0),
        |editor| characters(editor).baseline.map(|baseline| f64::from(baseline) / 1_000.0),
        |editor, percent| {
            let baseline = Some((percent * 1_000.0).round() as i32);
            editor.format_characters("Offset", &CharacterProperties { baseline, ..Default::default() });
        },
    );
    part.number(
        "Character spacing",
        Number::POINTS.from(-100.0, 100.0),
        |editor| characters(editor).spacing.map(|spacing| f64::from(spacing) / 100.0),
        |editor, spacing| {
            let spacing = Some((spacing * 100.0).round() as i32);
            editor.format_characters("Character Spacing", &CharacterProperties { spacing, ..Default::default() });
        },
    );
    part.number(
        "Kerning from",
        Number::POINTS.from(0.0, 4_000.0),
        |editor| Some(f64::from(characters(editor).kerning.unwrap_or(0)) / 100.0),
        |editor, size| {
            let kerning = Some((size * 100.0).round() as i32);
            editor.format_characters("Kerning", &CharacterProperties { kerning, ..Default::default() });
        },
    );
}

pub(super) fn add_bullets(form: &Form) {
    let part = form.section("Bullets and Numbering", false, |editor| {
        has_paragraphs(editor) && !matches!(paragraph(editor).bullet, None | Some(Bullet::None))
    });
    part.number(
        "Bullet size",
        Number::PERCENT.from(25.0, 400.0),
        |editor| match paragraph(editor).bullet_size {
            None | Some(BulletSize::Text) => Some(100.0),
            Some(BulletSize::Percent(percent)) => Some(f64::from(percent) / 1_000.0),
            Some(BulletSize::Points(_)) => None,
        },
        |editor, percent| {
            editor.set_bullet_size((percent * 1_000.0).round() as i32);
        },
    );
    let own = part.group(|editor| !matches!(paragraph(editor).bullet, Some(Bullet::Picture(_))));
    own.color(
        "Bullet color",
        Some("Color of the Text"),
        |editor| match paragraph(editor).bullet_color {
            Some(BulletColor::Own(color)) => Some(shown(editor, &color)),
            _ => Some(PaletteColor::None),
        },
        |editor, color| {
            editor.set_bullet_color(color.to_drawing().as_ref());
        },
    );
    let numbers = part.group(|editor| matches!(paragraph(editor).bullet, Some(Bullet::Auto { .. })));
    numbers.number(
        "Start at",
        Number { minimum: 1.0, maximum: 32_767.0, step: 1.0, format: "0" },
        |editor| match paragraph(editor).bullet {
            Some(Bullet::Auto { start, .. }) => Some(f64::from(start.unwrap_or(1))),
            _ => None,
        },
        |editor, number| {
            editor.start_numbers_at(number as u32);
        },
    );
}

/// The ways lines are spaced, in the order of the list.
const SINGLE: usize = 0;
const DOUBLE: usize = 2;
const EXACTLY: usize = 3;
const MULTIPLE: usize = 4;

fn way_of(spacing: Option<TextSpacing>) -> usize {
    match spacing {
        None | Some(TextSpacing::Percent(100_000)) => SINGLE,
        Some(TextSpacing::Percent(150_000)) => 1,
        Some(TextSpacing::Percent(200_000)) => DOUBLE,
        Some(TextSpacing::Percent(_)) => MULTIPLE,
        Some(TextSpacing::Points(_)) => EXACTLY,
    }
}

fn space_lines(editor: &mut Editor, spacing: TextSpacing) {
    let line_spacing = Some(spacing);
    editor.format_paragraphs("Line Spacing", &ParagraphProperties { line_spacing, ..Default::default() });
}

/// The size of the text, for distances that are given in lines and for lines of a fixed height.
fn size_of(editor: &Editor) -> i32 {
    characters(editor).size.unwrap_or(1_800)
}

/// A distance between paragraphs in points.
fn distance(editor: &Editor, spacing: Option<TextSpacing>) -> f64 {
    match spacing {
        None => 0.0,
        Some(TextSpacing::Points(points)) => f64::from(points) / 100.0,
        Some(TextSpacing::Percent(percent)) => {
            (f64::from(size_of(editor)) * 1.2 * f64::from(percent) / 1_000_000.0).round() / 10.0
        }
    }
}

pub(super) fn add_paragraph(form: &Form) {
    let part = form.section("Paragraph", false, has_paragraphs);
    choose::<_, TextAlignment>(
        &part,
        "Alignment",
        |editor| paragraph(editor).alignment,
        |editor, alignment| {
            editor.align_text(alignment);
        },
    );
    part.number(
        "Before text",
        Number::INCHES.from(0.0, 51.0),
        |editor| Some(inches(paragraph(editor).margin_start?)),
        |editor, length| {
            let margin_start = Some(from_inches(length));
            editor.format_paragraphs("Indent", &ParagraphProperties { margin_start, ..Default::default() });
        },
    );
    let special = |editor: &Editor| {
        Some(match paragraph(editor).indent? {
            0 => 0,
            indent if indent > 0 => 1,
            _ => 2,
        })
    };
    part.choice("Special", &["None", "First line", "Hanging"], special, |editor, index| {
        let now = paragraph(editor).indent.unwrap_or(0).abs();
        let length = if now == 0 { EMU_PER_INCH / 2 } else { now };
        set_indent(editor, [0, length, -length][index.min(2)]);
    });
    let by = part.group(|editor| paragraph(editor).indent.is_some_and(|indent| indent != 0));
    by.number(
        "By",
        Number::INCHES.from(0.0, 51.0),
        |editor| Some(inches(paragraph(editor).indent?.abs())),
        |editor, length| {
            let sign = paragraph(editor).indent.unwrap_or(0).signum();
            set_indent(editor, from_inches(length) * sign);
        },
    );
    part.number(
        "Spacing before",
        Number::POINTS,
        |editor| Some(distance(editor, paragraph(editor).space_before)),
        |editor, points| {
            let space_before = Some(TextSpacing::Points((points * 100.0).round() as i32));
            editor.format_paragraphs("Spacing", &ParagraphProperties { space_before, ..Default::default() });
        },
    );
    part.number(
        "Spacing after",
        Number::POINTS,
        |editor| Some(distance(editor, paragraph(editor).space_after)),
        |editor, points| {
            let space_after = Some(TextSpacing::Points((points * 100.0).round() as i32));
            editor.format_paragraphs("Spacing", &ParagraphProperties { space_after, ..Default::default() });
        },
    );
    part.choice(
        "Line spacing",
        &["Single", "1.5 lines", "Double", "Exactly", "Multiple"],
        |editor| Some(way_of(paragraph(editor).line_spacing)),
        |editor, index| {
            let spacing = match index {
                EXACTLY => TextSpacing::Points(size_of(editor) * 6 / 5),
                // Three lines, as PowerPoint begins with.
                MULTIPLE => TextSpacing::Percent(300_000),
                _ => TextSpacing::Percent(100_000 + 50_000 * index as i32),
            };
            space_lines(editor, spacing);
        },
    );
    let exactly = part.group(|editor| way_of(paragraph(editor).line_spacing) == EXACTLY);
    exactly.number(
        "Height of a line",
        Number::POINTS,
        |editor| match paragraph(editor).line_spacing {
            Some(TextSpacing::Points(points)) => Some(f64::from(points) / 100.0),
            _ => None,
        },
        |editor, points| space_lines(editor, TextSpacing::Points((points * 100.0).round() as i32)),
    );
    let multiple = part.group(|editor| way_of(paragraph(editor).line_spacing) == MULTIPLE);
    multiple.number(
        "Lines",
        Number { minimum: 0.0, maximum: 9.99, step: 0.1, format: "0.##" },
        |editor| match paragraph(editor).line_spacing {
            Some(TextSpacing::Percent(percent)) => Some(f64::from(percent) / 100_000.0),
            _ => None,
        },
        |editor, lines| space_lines(editor, TextSpacing::Percent((lines * 100_000.0).round() as i32)),
    );
    add_tabs(&part);
}

fn set_indent(editor: &mut Editor, indent: i64) {
    let indent = Some(indent);
    editor.format_paragraphs("Indent", &ParagraphProperties { indent, ..Default::default() });
}

fn tab_of(editor: &Editor, index: usize) -> Option<TabStop> {
    paragraph(editor).tabs?.get(index).copied()
}

fn add_tabs(part: &Form) {
    part.heading("Tab Stops");
    part.number(
        "Default",
        Number::INCHES.from(0.01, 51.0),
        |editor| Some(inches(paragraph(editor).default_tab.unwrap_or(EMU_PER_INCH))),
        |editor, length| {
            let default_tab = Some(from_inches(length));
            editor.format_paragraphs("Tabs", &ParagraphProperties { default_tab, ..Default::default() });
        },
    );
    for index in 0..TABS {
        let tab = part.group(move |editor| tab_of(editor, index).is_some());
        tab.number(
            &format!("Tab stop {}", index + 1),
            Number::INCHES.from(0.0, 51.0),
            move |editor| Some(inches(tab_of(editor, index)?.position)),
            move |editor, length| {
                if let Some(tab) = tab_of(editor, index) {
                    editor.change_tab(Some(tab.position), Some(TabStop { position: from_inches(length), ..tab }));
                }
            },
        );
        let all = [TabAlignment::Left, TabAlignment::Center, TabAlignment::Right, TabAlignment::Decimal];
        tab.choice(
            "Text at it",
            &["Starts there", "Is centered", "Ends there", "Has its decimal point there", "(No tab stop)"],
            move |editor| all.iter().position(|one| Some(*one) == tab_of(editor, index).map(|tab| tab.alignment)),
            move |editor, chosen| {
                let Some(tab) = tab_of(editor, index) else { return };
                let changed = all.get(chosen).map(|alignment| TabStop { alignment: *alignment, ..tab });
                editor.change_tab(Some(tab.position), changed);
            },
        );
    }
    part.action("Add Tab Stop", |editor| {
        let paragraph = paragraph(editor);
        let step = paragraph.default_tab.filter(|step| *step > 0).unwrap_or(EMU_PER_INCH);
        let last = paragraph.tabs.as_deref().and_then(<[TabStop]>::last).map_or(0, |tab| tab.position);
        editor.change_tab(None, Some(TabStop { position: last + step, alignment: TabAlignment::Left }));
    });
}
