//! Formatting in words, for tips and for the list of tracked changes.

use crate::dialogs::measure::Unit;
use ferroui_word_model::resolve::Resolver;
use ferroui_word_model::*;

/// What formatting of text says, one thing after the other.
pub(crate) fn describe_run(props: &RunProps, resolver: &Resolver) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let font = props.font_ascii.as_ref().or(props.font_high_ansi.as_ref());
    if let Some(font) = font {
        words.push(format!("Font: {}", resolver.font(font)));
    }
    let points = |half: i32| format!("{} pt", f64::from(half) / 2.0);
    if let Some(size) = props.size {
        words.push(points(size));
    }
    let mut flag = |value: Option<bool>, name: &str| match value {
        Some(true) => words.push(name.to_owned()),
        Some(false) => words.push(format!("Not {}", name.to_lowercase())),
        None => {}
    };
    flag(props.bold, "Bold");
    flag(props.italic, "Italic");
    flag(props.strike, "Strikethrough");
    flag(props.double_strike, "Double strikethrough");
    flag(props.small_caps, "Small caps");
    flag(props.caps, "All caps");
    flag(props.outline, "Outline");
    flag(props.shadow, "Shadow");
    flag(props.emboss, "Emboss");
    flag(props.imprint, "Engrave");
    flag(props.vanish, "Hidden");
    if let Some(underline) = props.underline {
        words.push(match underline.kind {
            UnderlineKind::None => "No underline".to_owned(),
            UnderlineKind::Single => "Underline".to_owned(),
            kind => format!("Underline: {}", spaced(kind.name())),
        });
    }
    if let Some(color) = props.color {
        words.push(format!("Font color: {}", color_name(&color)));
    }
    if let Some(highlight) = props.highlight {
        words.push(match highlight.name() {
            "none" => "No highlight".to_owned(),
            name => format!("Highlight: {}", spaced(name)),
        });
    }
    match props.vertical {
        Some(VerticalPosition::Superscript) => words.push("Superscript".to_owned()),
        Some(VerticalPosition::Subscript) => words.push("Subscript".to_owned()),
        Some(_) => words.push("Not superscript or subscript".to_owned()),
        None => {}
    }
    if let Some(spacing) = props.spacing {
        words.push(match spacing {
            0 => "Normal character spacing".to_owned(),
            spacing => format!(
                "{} by {} pt",
                if spacing > 0 { "Expanded" } else { "Condensed" },
                f64::from(spacing.abs()) / 20.0
            ),
        });
    }
    if let Some(scale) = props.scale {
        words.push(format!("Character scale: {scale}%"));
    }
    if let Some(position) = props.position.filter(|position| *position != 0) {
        words.push(format!(
            "{} by {}",
            if position > 0 { "Raised" } else { "Lowered" },
            points(position.abs())
        ));
    }
    if props.border.is_some() {
        words.push("Border".to_owned());
    }
    if props.shading.is_some() {
        words.push("Shading".to_owned());
    }
    if let Some(language) = &props.language {
        words.push(format!("Language: {language}"));
    }
    words
}

/// What formatting of paragraphs says.
pub(crate) fn describe_paragraph(props: &ParagraphProps, metric: bool) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let length = Unit::length(metric, 1440.0, -31_680.0, 31_680.0);
    let length = |twips: i32| length.format(f64::from(twips));
    let points = |twips: i32| format!("{} pt", f64::from(twips) / 20.0);
    if let Some(justification) = props.justification {
        words.push(match justification {
            Justification::Start => "Left".to_owned(),
            Justification::Center => "Centered".to_owned(),
            Justification::End => "Right".to_owned(),
            Justification::Both => "Justified".to_owned(),
            other => format!("Alignment: {}", spaced(other.name())),
        });
    }
    if let Some(indent) = props.indent_start {
        words.push(format!("Indent before text: {}", length(indent)));
    }
    if let Some(indent) = props.indent_end {
        words.push(format!("Indent after text: {}", length(indent)));
    }
    if let Some(first) = props.first_line {
        words.push(match first {
            0 => "No first line indent".to_owned(),
            first if first > 0 => format!("First line: {}", length(first)),
            first => format!("Hanging: {}", length(-first)),
        });
    }
    if let Some(before) = props.before {
        words.push(format!("Space before: {}", points(before)));
    }
    if let Some(after) = props.after {
        words.push(format!("Space after: {}", points(after)));
    }
    if let Some(line) = props.line {
        words.push(match props.line_rule {
            Some(LineRule::Exact) => format!("Line spacing: exactly {}", points(line)),
            Some(LineRule::AtLeast) => format!("Line spacing: at least {}", points(line)),
            _ => match line {
                240 => "Single spacing".to_owned(),
                line => {
                    let lines = (f64::from(line) / 2.4).round() / 100.0;
                    format!("Line spacing: {lines} lines")
                }
            },
        });
    }
    let mut flag = |value: Option<bool>, name: &str| match value {
        Some(true) => words.push(name.to_owned()),
        Some(false) => words.push(format!("Not {}", name.to_lowercase())),
        None => {}
    };
    flag(props.keep_next, "Keep with next");
    flag(props.keep_lines, "Keep lines together");
    flag(props.page_break_before, "Page break before");
    flag(props.widow_control, "Widow/orphan control");
    flag(
        props.contextual_spacing,
        "No space between paragraphs of the same style",
    );
    flag(props.right_to_left, "Right-to-left");
    if let Some(level) = props.outline_level {
        words.push(match level {
            9.. => "Body text".to_owned(),
            level => format!("Level {}", level + 1),
        });
    }
    if let Some(list) = props.list {
        words.push(match (list.list, list.level) {
            (Some(0), _) => "No list".to_owned(),
            (_, Some(level)) => format!("List, level {}", level + 1),
            _ => "List".to_owned(),
        });
    }
    if let Some(tabs) = &props.tabs {
        let stops = tabs.iter().map(|tab| length(tab.position));
        words.push(format!(
            "Tab stops: {}",
            stops.collect::<Vec<_>>().join(", ")
        ));
    }
    if props.borders.is_some() {
        words.push("Borders".to_owned());
    }
    if props.shading.is_some() {
        words.push("Shading".to_owned());
    }
    words
}

fn color_name(color: &Color) -> String {
    match color {
        Color::Auto => "automatic".to_owned(),
        Color::Rgb([red, green, blue]) => format!("#{red:02X}{green:02X}{blue:02X}"),
        _ => "from the theme".to_owned(),
    }
}

/// A name such as `dashLongHeavy` as words.
fn spaced(name: &str) -> String {
    let mut words = String::new();
    for char in name.chars() {
        if char.is_ascii_uppercase() && !words.is_empty() {
            words.push(' ');
        }
        words.extend(char.to_lowercase());
    }
    words
}
