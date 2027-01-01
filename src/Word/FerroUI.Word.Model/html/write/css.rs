//! Style sheets: how text, paragraphs and borders are written in them.

use crate::props::*;
use crate::resolve::Resolver;
use crate::Str;
use std::fmt::Write;

/// Declarations, each with its semicolon behind it but the last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Css(pub String);

impl Css {
    pub(super) fn add(&mut self, name: &str, value: &str) {
        self.name(name);
        self.0.push_str(value);
    }

    /// The name of a property whose value is added next.
    pub(super) fn name(&mut self, name: &str) {
        if !self.0.is_empty() {
            self.0.push(';');
        }
        self.0.push_str(name);
        self.0.push(':');
    }

    pub(super) fn points(&mut self, name: &str, twips: i32) {
        self.name(name);
        points(&mut self.0, f64::from(twips) / 20.0);
    }

    pub(super) fn color(&mut self, name: &str, rgb: [u8; 3]) {
        self.name(name);
        color(&mut self.0, rgb);
    }

    /// Where the lines of text go, where that is not across.
    pub(super) fn direction(&mut self, direction: Option<TextDirection>, plain: bool) {
        let (mode, flow) = match direction {
            Some(TextDirection::TbRl) => ("vertical-rl", "top-to-bottom"),
            Some(TextDirection::BtLr) => ("sideways-lr", "bottom-to-top"),
            Some(TextDirection::TbRlV) => ("vertical-rl", "vertical-ideographic"),
            Some(TextDirection::TbLrV) => ("vertical-lr", "vertical-lr"),
            _ => return,
        };
        self.add("writing-mode", mode);
        if !plain {
            self.add("mso-layout-flow-alt", flow);
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn extend(&mut self, other: &str) {
        if !self.0.is_empty() && !other.is_empty() {
            self.0.push(';');
        }
        self.0.push_str(other);
    }
}

/// A length without zeros at its end. LibreOffice does not know lengths without a unit, not even
/// nothing.
pub(super) fn points(out: &mut String, points: f64) {
    let hundredths = (points * 100.0).round() as i64;
    if hundredths < 0 {
        out.push('-');
    }
    let hundredths = hundredths.abs();
    let _ = write!(out, "{}", hundredths / 100);
    let rest = hundredths % 100;
    if rest != 0 {
        let _ = if rest % 10 == 0 {
            write!(out, ".{}", rest / 10)
        } else {
            write!(out, ".{rest:02}")
        };
    }
    out.push_str("pt");
}

pub(super) fn color(out: &mut String, [red, green, blue]: [u8; 3]) {
    match [red, green, blue] {
        [0, 0, 0] => out.push_str("black"),
        [255, 255, 255] => out.push_str("white"),
        [255, 0, 0] => out.push_str("red"),
        _ => {
            let _ = write!(out, "#{red:02X}{green:02X}{blue:02X}");
        }
    }
}

/// The name of a font, in quotes where it is more than one word.
fn font_name(out: &mut String, name: &str) {
    let is_word = name
        .bytes()
        .all(|byte| byte.is_ascii_alphabetic() || byte == b'-')
        && !matches!(
            &*name.to_ascii_lowercase(),
            "serif" | "sans-serif" | "monospace" | "cursive" | "fantasy" | "inherit" | "initial"
        );
    if is_word && !name.is_empty() {
        out.push_str(name);
        return;
    }
    out.push('\'');
    out.extend(
        name.chars()
            .filter(|char| !matches!(char, '\'' | '"' | '\\' | '\n' | '\r' | '<' | '>')),
    );
    out.push('\'');
}

/// The kind of a font for systems that do not have it.
fn family(name: &str) -> &'static str {
    let name = name.to_ascii_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    if has(&["courier", "consolas", "mono", "typewriter", "menlo"]) {
        "monospace"
    } else if has(&["sans", "gothic", "gill"]) {
        "sans-serif"
    } else if has(&[
        "times",
        "serif",
        "georgia",
        "cambria",
        "garamond",
        "book",
        "mincho",
        "song",
        "simsun",
        "batang",
        "ming",
        "palatino",
        "roman",
        "baskerville",
        "bodoni",
        "century",
        "didot",
        "caslon",
        "minion",
        "constantia",
        "antiqua",
        "david",
        "fangsong",
        "kaiti",
    ]) {
        "serif"
    } else {
        "sans-serif"
    }
}

/// The fonts of some text.
pub(super) struct Fonts {
    pub ascii: Option<Str>,
    pub high_ansi: Option<Str>,
    pub east_asia: Option<Str>,
    pub complex: Option<Str>,
}

type FontOf = fn(&Fonts) -> &Option<Str>;

impl Fonts {
    pub(super) fn of(resolver: &Resolver, run: &RunProps) -> Self {
        let name = |font: &Option<FontRef>| {
            font.as_ref()
                .map(|font| resolver.font(font))
                .filter(|name| !name.is_empty())
        };
        Self {
            ascii: name(&run.font_ascii),
            high_ansi: name(&run.font_high_ansi),
            east_asia: name(&run.font_east_asia),
            complex: name(&run.font_complex),
        }
    }

    /// Writes the fonts that are not the same in `others`; without any all of them.
    fn write(&self, css: &mut Css, others: &[Self], is_plain: bool) {
        let usual: Str = "Times New Roman".into();
        let ascii = self.ascii.as_ref().unwrap_or(&usual);
        let is_new = others.is_empty()
            || others.iter().any(|other| {
                other.ascii != self.ascii || is_plain && other.east_asia != self.east_asia
            });
        if is_new {
            css.name("font-family");
            font_name(&mut css.0, ascii);
            let has_signs = |name: &&Str| *name != ascii && **name != usual;
            if let Some(name) = self.east_asia.as_ref().filter(has_signs) {
                css.0.push(',');
                font_name(&mut css.0, name);
            }
            css.0.push(',');
            css.0.push_str(family(ascii));
        }
        if is_plain {
            return;
        }
        let value: [(&str, FontOf); 3] = [
            ("mso-hansi-font-family", |fonts| &fonts.high_ansi),
            ("mso-fareast-font-family", |fonts| &fonts.east_asia),
            ("mso-bidi-font-family", |fonts| &fonts.complex),
        ];
        for (name, font_of) in value {
            let font = font_of(self).as_ref().unwrap_or(&usual);
            let is_same = if is_new {
                font == ascii
            } else {
                others
                    .iter()
                    .all(|other| font_of(other).as_ref().unwrap_or(&usual) == font)
            };
            if !is_same {
                css.name(name);
                font_name(&mut css.0, font);
            }
        }
    }
}

fn is_on(value: Option<bool>) -> bool {
    value == Some(true)
}

/// The looks of the text of a paragraph that its inner elements get from it. Lines through or
/// under it are not among them: nothing in it could take them away. What only `usual` has, the
/// text of the style, is taken back.
pub(super) fn paragraph_text(
    resolver: &Resolver,
    base: &RunProps,
    usual: &RunProps,
    is_heading: bool,
    is_plain: bool,
) -> Css {
    let mut css = Css::default();
    css.name("font-size");
    points(&mut css.0, f64::from(base.size.unwrap_or(20)) / 2.0);
    Fonts::of(resolver, base).write(&mut css, &[], is_plain);
    if is_heading || is_on(base.bold) || is_on(usual.bold) {
        css.add(
            "font-weight",
            if is_on(base.bold) { "bold" } else { "normal" },
        );
    }
    if is_on(base.italic) || is_on(usual.italic) {
        css.add(
            "font-style",
            if is_on(base.italic) {
                "italic"
            } else {
                "normal"
            },
        );
    }
    inherited(
        resolver,
        &mut css,
        base,
        &[&RunProps::default(), usual],
        is_plain,
    );
    css
}

/// The properties that tags do not say and that elements get from those around them, as far as
/// they are not the same in `others`.
fn inherited(
    resolver: &Resolver,
    css: &mut Css,
    run: &RunProps,
    others: &[&RunProps],
    is_plain: bool,
) {
    fn is_new<T: PartialEq>(
        run: &RunProps,
        others: &[&RunProps],
        value: impl Fn(&RunProps) -> T,
    ) -> bool {
        others.iter().any(|other| value(other) != value(run))
    }
    let rgb = |run: &RunProps| run.color.and_then(|color| resolver.rgb(&color));
    if is_new(run, others, rgb) {
        css.color("color", rgb(run).unwrap_or_default());
    }
    if is_new(run, others, |run| is_on(run.caps)) {
        let value = if is_on(run.caps) { "uppercase" } else { "none" };
        css.add("text-transform", value);
    }
    if is_new(run, others, |run| is_on(run.small_caps)) {
        let value = if is_on(run.small_caps) {
            "small-caps"
        } else {
            "normal"
        };
        css.add("font-variant", value);
    }
    let spacing = |run: &RunProps| run.spacing.unwrap_or(0);
    if is_new(run, others, spacing) {
        css.points("letter-spacing", spacing(run));
    }
    if is_plain {
        return;
    }
    if is_new(run, others, |run| run.size_complex) && run.size_complex != run.size {
        if let Some(size) = run.size_complex {
            css.points("mso-bidi-font-size", size * 10);
        }
    }
    if is_new(run, others, |run| run.scale.unwrap_or(100)) {
        css.add("mso-font-width", &format!("{}%", run.scale.unwrap_or(100)));
    }
    if is_new(run, others, |run| run.kern.unwrap_or(0)) {
        css.points("mso-font-kerning", run.kern.unwrap_or(0) * 10);
    }
}

/// The tags and the properties of text in a paragraph whose text starts from `below`. `styled` is
/// what the class of the text makes of it.
pub(super) fn run(
    resolver: &Resolver,
    run: &RunProps,
    below: &RunProps,
    styled: Option<&RunProps>,
    is_plain: bool,
) -> (Css, Vec<&'static str>) {
    let mut css = Css::default();
    let mut tags = Vec::new();
    let others = [below, styled.unwrap_or(below)];
    let size = |run: &RunProps| run.size.unwrap_or(20);
    if others.iter().any(|other| size(other) != size(run)) {
        css.points("font-size", size(run) * 10);
    }
    let fonts = others.map(|other| Fonts::of(resolver, other));
    Fonts::of(resolver, run).write(&mut css, &fonts, is_plain);
    let had = |value: fn(&RunProps) -> Option<bool>| others.iter().any(|other| is_on(value(other)));
    match (is_on(run.bold), is_on(below.bold)) {
        (true, false) => tags.push("b"),
        (false, _) if had(|run| run.bold) => css.add("font-weight", "normal"),
        _ => {}
    }
    match (is_on(run.italic), is_on(below.italic)) {
        (true, false) => tags.push("i"),
        (false, _) if had(|run| run.italic) => css.add("font-style", "normal"),
        _ => {}
    }
    inherited(resolver, &mut css, run, &others, is_plain);
    let is_seen = |line: &Underline| line.kind != UnderlineKind::None;
    if let Some(underline) = run.underline.filter(is_seen) {
        let rgb = underline.color.and_then(|color| resolver.rgb(&color));
        if underline.kind == UnderlineKind::Single && rgb.is_none() {
            tags.push("u");
        } else {
            let (style, word) = underline_names(underline.kind);
            css.name("text-decoration");
            css.0.push_str("underline");
            if !style.is_empty() {
                css.0.push(' ');
                css.0.push_str(style);
            }
            if let Some(rgb) = rgb {
                css.0.push(' ');
                color(&mut css.0, rgb);
            }
            if !is_plain {
                css.add("text-underline", word);
            }
        }
    } else if styled.is_some_and(|styled| styled.underline.as_ref().is_some_and(is_seen)) {
        css.add("text-decoration", "none");
        css.add("text-underline", "none");
    }
    if is_on(run.strike) {
        tags.push("s");
    } else if is_on(run.double_strike) {
        tags.push("s style=\"text-decoration:line-through double\"");
    }
    match run.vertical {
        Some(VerticalPosition::Superscript) => tags.push("sup"),
        Some(VerticalPosition::Subscript) => tags.push("sub"),
        _ if styled.is_some_and(|styled| styled.vertical.is_some()) => {
            css.add("vertical-align", "baseline");
        }
        _ => {}
    }
    if let Some(raise) = run.position.filter(|raise| *raise != 0) {
        css.add("position", "relative");
        css.points("top", -raise * 10);
        if !is_plain {
            css.points("mso-text-raise", raise * 10);
        }
    }
    if let Some((name, rgb)) = run
        .highlight
        .and_then(|highlight| Some((highlight.name(), highlight.rgb()?)))
    {
        css.color("background", rgb);
        if !is_plain {
            css.add("mso-highlight", &name.to_ascii_lowercase());
        }
    } else if let Some(shading) = &run.shading {
        shade(resolver, &mut css, shading, is_plain);
    } else if styled.is_some_and(|styled| styled.shading.is_some()) {
        css.add("background", "transparent");
    }
    if let Some(border) = run.border.as_ref().filter(|border| border.is_visible()) {
        css.name("border");
        side(resolver, &mut css.0, border);
        if !is_plain && !is_common(border) {
            css.name("mso-border-alt");
            exact_side(resolver, &mut css.0, border);
        }
    } else if styled.is_some_and(|styled| styled.border.is_some()) {
        css.add("border", "none");
    }
    if is_on(run.vanish) {
        css.add("display", "none");
        if !is_plain {
            css.add("mso-hide", "all");
        }
    } else if styled.is_some_and(|styled| is_on(styled.vanish)) {
        css.add("display", "inline");
        css.add("mso-hide", "none");
    }
    for (is_on, name) in [
        (is_on(run.emboss), "emboss"),
        (is_on(run.imprint), "engrave"),
        (is_on(run.outline), "outline"),
    ] {
        if is_on && !is_plain {
            css.add("text-effect", name);
        }
    }
    if is_on(run.shadow) {
        css.add("text-shadow", "1px 1px 1px gray");
    }
    let emphasis = match run.emphasis {
        Some(Emphasis::Dot) => "filled dot",
        Some(Emphasis::Comma) => "filled sesame",
        Some(Emphasis::Circle) => "open circle",
        Some(Emphasis::UnderDot) => "filled dot",
        _ => "",
    };
    if !emphasis.is_empty() {
        css.add("text-emphasis", emphasis);
        if run.emphasis == Some(Emphasis::UnderDot) {
            css.add("text-emphasis-position", "under");
        }
    }
    (css, tags)
}

/// The names of an underline for browsers and for Word.
fn underline_names(kind: UnderlineKind) -> (&'static str, &'static str) {
    match kind {
        UnderlineKind::Double => ("double", "double"),
        UnderlineKind::Dotted => ("dotted", "dotted"),
        UnderlineKind::DottedHeavy => ("dotted", "dotted-heavy"),
        UnderlineKind::Dash => ("dashed", "dash"),
        UnderlineKind::DashedHeavy => ("dashed", "dash-heavy"),
        UnderlineKind::DashLong => ("dashed", "dash-long"),
        UnderlineKind::DashLongHeavy => ("dashed", "dash-long-heavy"),
        UnderlineKind::DotDash => ("dashed", "dot-dash"),
        UnderlineKind::DashDotHeavy => ("dashed", "dash-dot-heavy"),
        UnderlineKind::DotDotDash => ("dashed", "dot-dot-dash"),
        UnderlineKind::DashDotDotHeavy => ("dashed", "dash-dot-dot-heavy"),
        UnderlineKind::Wave => ("wavy", "wave"),
        UnderlineKind::WavyHeavy => ("wavy", "wavy-heavy"),
        UnderlineKind::WavyDouble => ("wavy", "wavy-double"),
        UnderlineKind::Thick => ("2px", "thick"),
        UnderlineKind::Words => ("", "words"),
        UnderlineKind::Single | UnderlineKind::None => ("", "single"),
    }
}

/// The colour behind something, and the pattern for Word.
pub(super) fn shade(resolver: &Resolver, css: &mut Css, shading: &Shading, is_plain: bool) {
    let Some(rgb) = resolver.shade(shading) else {
        return;
    };
    css.color("background", rgb);
    if is_plain || matches!(shading.pattern, ShadingPattern::Clear | ShadingPattern::Nil) {
        return;
    }
    let ink = resolver.rgb(&shading.color);
    css.name("mso-shading");
    match resolver.rgb(&shading.fill) {
        Some(rgb) => color(&mut css.0, rgb),
        None => css.0.push_str("windowtext"),
    }
    css.name("mso-pattern");
    let name = shading.pattern.name();
    match name.strip_prefix("pct") {
        Some(share) => {
            css.0.push_str("gray-");
            css.0.push_str(share);
        }
        None => dashed(&mut css.0, name),
    }
    css.0.push(' ');
    match ink {
        Some(rgb) => color(&mut css.0, rgb),
        None => css.0.push_str("auto"),
    }
}

/// `dotDash` as `dot-dash`.
pub(super) fn dashed(out: &mut String, name: &str) {
    for char in name.chars() {
        if char.is_ascii_uppercase() {
            out.push('-');
        }
        out.push(char.to_ascii_lowercase());
    }
}

/// The border of a side for browsers: `solid black 0.5pt`.
pub(super) fn side(resolver: &Resolver, out: &mut String, border: &Border) {
    if !border.is_visible() {
        out.push_str("none");
        return;
    }
    let (kind, lines) = match border.kind {
        BorderKind::Double | BorderKind::DoubleWave | BorderKind::Triple => ("double", 3.0),
        BorderKind::Dotted => ("dotted", 1.0),
        BorderKind::Dashed
        | BorderKind::DashSmallGap
        | BorderKind::DotDash
        | BorderKind::DotDotDash
        | BorderKind::DashDotStroked => ("dashed", 1.0),
        BorderKind::Inset => ("inset", 1.0),
        BorderKind::Outset => ("outset", 1.0),
        BorderKind::ThreeDEngrave => ("groove", 1.0),
        BorderKind::ThreeDEmboss => ("ridge", 1.0),
        kind if kind.name().contains("Gap") => ("double", 1.5),
        _ => ("solid", 1.0),
    };
    out.push_str(kind);
    out.push(' ');
    color(out, resolver.rgb(&border.color).unwrap_or_default());
    out.push(' ');
    points(out, f64::from(border.size.max(2)) / 8.0 * lines);
}

/// The border of a side as Word means it: `thin-thick-small-gap windowtext 3pt`.
pub(super) fn exact_side(resolver: &Resolver, out: &mut String, border: &Border) {
    match border.kind {
        BorderKind::Single => out.push_str("solid"),
        kind => dashed(out, kind.name()),
    }
    out.push(' ');
    match resolver.rgb(&border.color) {
        Some(rgb) => color(out, rgb),
        None => out.push_str("windowtext"),
    }
    out.push(' ');
    points(out, f64::from(border.size) / 8.0);
}

/// Whether browsers show a border just as it is.
pub(super) fn is_common(border: &Border) -> bool {
    matches!(
        border.kind,
        BorderKind::Single
            | BorderKind::Double
            | BorderKind::Dotted
            | BorderKind::Dashed
            | BorderKind::Nil
            | BorderKind::None
    )
}

/// The borders of the four sides, and for Word again where browsers have no such.
pub(super) fn borders(
    resolver: &Resolver,
    css: &mut Css,
    sides: [Option<&Border>; 4],
    is_plain: bool,
) {
    const NAMES: [&str; 4] = ["top", "right", "bottom", "left"];
    let text = |border: &Border| {
        let mut text = String::new();
        side(resolver, &mut text, border);
        text
    };
    let all = sides.map(|side| side.map(text));
    if all[0].is_some() && all.iter().all(|side| *side == all[0]) {
        css.add("border", all[0].as_deref().unwrap_or_default());
    } else {
        for (name, value) in NAMES.into_iter().zip(&all) {
            if let Some(value) = value {
                css.add(&format!("border-{name}"), value);
            }
        }
    }
    if is_plain {
        return;
    }
    for (name, border) in NAMES.into_iter().zip(sides) {
        if let Some(border) = border.filter(|border| !is_common(border)) {
            css.name(&format!("mso-border-{name}-alt"));
            exact_side(resolver, &mut css.0, border);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_short() {
        let text = |value: f64| {
            let mut out = String::new();
            points(&mut out, value);
            out
        };
        assert_eq!(text(12.0), "12pt");
        assert_eq!(text(-0.5), "-0.5pt");
        assert_eq!(text(5.25), "5.25pt");
        assert_eq!(text(0.001), "0pt");
        let mut out = String::new();
        font_name(&mut out, "Arial");
        out.push(',');
        font_name(&mut out, "Font <2>'");
        out.push(',');
        font_name(&mut out, "serif");
        assert_eq!(out, "Arial,'Font 2','serif'");
        let mut out = String::new();
        dashed(&mut out, "thinThickSmallGap");
        assert_eq!(out, "thin-thick-small-gap");
    }
}
