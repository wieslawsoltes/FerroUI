//! The styles part: fonts, fills, borders, number formats, cell formats, named styles, and the
//! differential formats of conditional formats and tables.

use crate::names::{table_element, table_element_name, Named};
use crate::text::{decode_text, encode_text, hex_color, Attributes, Build};
use ferroui_openxml::{Element, Ns};
use ferroui_spreadsheet_core::filter::TableStyle;
use ferroui_spreadsheet_core::number_format::built_in_format;
use ferroui_spreadsheet_core::style::{
    Alignment, Border, BorderStyle, Borders, CellStyle, Color, Exact, Fill, Font, FontPosition, FontScheme, GradientFill,
    HorizontalAlignment, NamedStyle, Palette, PatternType, Protection, ReadingOrder, StyleChange, StyleParts, StyleTable,
    Underline, VerticalAlignment, INDEXED_COLORS,
};
use ferroui_spreadsheet_core::{StyleId, Workbook};
use rustc_hash::FxHashMap;
use std::hash::Hash;
use std::sync::Arc;

/// The differential formats of a file. Parts that stay as they are refer to them by their number,
/// so the ones that were read keep it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Dxfs {
    elements: Vec<Element>,
    changes: Vec<StyleChange>,
    numbers: FxHashMap<StyleChange, u32>,
}

impl Dxfs {
    pub fn get(&self, element: &Element, name: &str) -> StyleChange {
        element.parsed::<usize>(name).and_then(|number| self.changes.get(number)).cloned().unwrap_or_default()
    }

    /// The number of a change, which is added where there is none like it.
    pub fn number(&mut self, change: &StyleChange) -> u32 {
        if let Some(&number) = self.numbers.get(change) {
            return number;
        }
        let number = self.elements.len() as u32;
        self.elements.push(write_dxf(change));
        self.changes.push(change.clone());
        self.numbers.insert(change.clone(), number);
        number
    }

    pub fn len(&self) -> usize {
        self.elements.len()
    }

    fn read(element: &Element) -> Self {
        let mut dxfs = Self::default();
        for dxf in element.elements() {
            let change = read_dxf(dxf);
            dxfs.numbers.entry(change.clone()).or_insert(dxfs.changes.len() as u32);
            dxfs.changes.push(change);
            dxfs.elements.push(dxf.clone());
        }
        dxfs
    }
}

pub(crate) fn read_color(element: &Element) -> Color {
    let tint = Exact(element.parsed("tint").unwrap_or(0.0));
    if let Some(index) = element.parsed("theme") {
        Color::Theme { index, tint }
    } else if let Some(argb) = element.attr("rgb").and_then(hex_color) {
        Color::Argb(if element.attr("rgb").is_some_and(|text| text.len() <= 6) { argb | 0xFF00_0000 } else { argb })
    } else if let Some(index) = element.parsed::<u32>("indexed").filter(|index| *index < 64) {
        Color::Indexed { index: index as u8, tint }
    } else {
        Color::Automatic
    }
}

fn child_color(element: &Element, local: &str) -> Option<Color> {
    element.child_local(local).map(read_color)
}

/// An element with a color. `automatic` is the number of the system color that stands for the automatic one.
pub(crate) fn write_color(ns: Ns, local: &str, color: Color, automatic: Option<u32>) -> Element {
    let mut element = Element::new(ns, local);
    let tint = match color {
        Color::Automatic => {
            match automatic {
                Some(index) => element.set("indexed", index.to_string()),
                None => element.set("auto", "1"),
            }
            0.0
        }
        Color::Argb(argb) => {
            element.set("rgb", format!("{argb:08X}"));
            0.0
        }
        Color::Theme { index, tint } => {
            element.set("theme", index.to_string());
            tint.0
        }
        Color::Indexed { index, tint } => {
            element.set("indexed", index.to_string());
            tint.0
        }
    };
    if tint != 0.0 {
        element.set_number("tint", tint);
    }
    element
}

/// A property such as `<b/>` or `<b val="0"/>`.
fn toggle(element: &Element, local: &str) -> Option<bool> {
    element.child_local(local).map(|child| child.flag("val", true))
}

fn value<'a>(element: &'a Element, local: &str) -> Option<&'a str> {
    element.child_local(local)?.attr("val")
}

fn underline(element: &Element) -> Option<Underline> {
    let underline = element.child_local("u")?;
    Some(underline.attr("val").map_or(Underline::Single, |name| Underline::from_name(name).unwrap_or(Underline::Single)))
}

/// A font, or the properties of a part of a text, which differ only in the name of the font.
pub(crate) fn read_font(element: &Element) -> Font {
    let name = value(element, "name").or_else(|| value(element, "rFont"));
    Font {
        name: name.map_or_else(|| "Calibri".into(), |name| decode_text(name).as_ref().into()),
        size: Exact(value(element, "sz").and_then(|size| size.parse().ok()).unwrap_or(11.0)),
        color: child_color(element, "color").unwrap_or_default(),
        bold: toggle(element, "b").unwrap_or(false),
        italic: toggle(element, "i").unwrap_or(false),
        strikethrough: toggle(element, "strike").unwrap_or(false),
        outline: toggle(element, "outline").unwrap_or(false),
        shadow: toggle(element, "shadow").unwrap_or(false),
        underline: underline(element).unwrap_or_default(),
        position: value(element, "vertAlign").and_then(FontPosition::from_name).unwrap_or_default(),
        scheme: value(element, "scheme").and_then(FontScheme::from_name).unwrap_or_default(),
        family: value(element, "family").and_then(|family| family.parse().ok()).unwrap_or(0),
        charset: value(element, "charset").and_then(|charset| charset.parse().ok()).unwrap_or(0),
    }
}

fn val(local: &str, value: impl Into<ferroui_openxml::SmallStr>) -> Element {
    let mut element = Element::x(local);
    element.set("val", value);
    element
}

/// `name` is `name` in a font and `rFont` in the properties of a part of a text.
pub(crate) fn write_font(font: &Font, local: &str, name: &str) -> Element {
    let mut element = Element::x(local);
    let is_run = name == "rFont";
    let font_name = val(name, encode_text(&font.name).as_ref());
    for (is_set, local) in
        [(font.bold, "b"), (font.italic, "i"), (font.strikethrough, "strike"), (font.outline, "outline"), (font.shadow, "shadow")]
    {
        if is_set {
            element.push(Element::x(local));
        }
    }
    let underline = match font.underline {
        Underline::None => None,
        Underline::Single => Some(Element::x("u")),
        other => Some(val("u", other.to_name())),
    };
    let position = (font.position != FontPosition::Baseline).then(|| val("vertAlign", font.position.to_name()));
    let size = Some(val("sz", crate::text::number_text(font.size.0)));
    let color = (font.color != Color::Automatic).then(|| write_color(Ns::X, "color", font.color, None));
    let family = (font.family != 0).then(|| val("family", font.family.to_string()));
    let charset = (font.charset != 0).then(|| val("charset", font.charset.to_string()));
    let scheme = (font.scheme != FontScheme::None).then(|| val("scheme", font.scheme.to_name()));
    let parts = if is_run {
        // The order Excel writes them in, which is the one some readers expect.
        [size, color, Some(font_name), family, charset, underline, position, scheme]
    } else {
        [underline, position, size, color, Some(font_name), family, charset, scheme]
    };
    element.children.extend(parts.into_iter().flatten().map(ferroui_openxml::xml::Node::Element));
    element
}

fn read_gradient(element: &Element) -> Fill {
    let side = |name| Exact(element.parsed(name).unwrap_or(0.0));
    let is_path = element.attr("type") == Some("path");
    let stops = element.elements().filter(|stop| stop.local == "stop");
    Fill::Gradient(Arc::new(GradientFill {
        angle: Exact(element.parsed("degree").unwrap_or(0.0)),
        path: is_path.then(|| [side("left"), side("top"), side("right"), side("bottom")]),
        stops: stops
            .map(|stop| (Exact(stop.parsed("position").unwrap_or(0.0)), child_color(stop, "color").unwrap_or_default()))
            .collect(),
    }))
}

fn read_fill(element: &Element) -> Fill {
    if let Some(gradient) = element.child_local("gradientFill") {
        return read_gradient(gradient);
    }
    let Some(pattern) = element.child_local("patternFill") else { return Fill::default() };
    Fill::Pattern {
        pattern: pattern.attr("patternType").and_then(PatternType::from_name).unwrap_or_default(),
        foreground: child_color(pattern, "fgColor").unwrap_or_default(),
        background: child_color(pattern, "bgColor").unwrap_or_default(),
    }
}

/// In a differential format a solid fill has its color in the background.
fn read_changed_fill(element: &Element) -> Option<Fill> {
    Some(match read_fill(element.child_local("fill")?) {
        Fill::Pattern { pattern: PatternType::None, foreground: Color::Automatic, background: Color::Automatic } => {
            let is_explicit =
                element.path(Ns::X, &["fill", "patternFill"]).is_some_and(|fill| fill.attr("patternType").is_some());
            return is_explicit.then(Fill::default);
        }
        Fill::Pattern { pattern: PatternType::None | PatternType::Solid, foreground, background } => {
            Fill::solid(if background == Color::Automatic { foreground } else { background })
        }
        fill => fill,
    })
}

fn write_fill(fill: &Fill, is_change: bool) -> Element {
    let mut element = Element::x("fill");
    match fill {
        Fill::Pattern { pattern, foreground, background } => {
            let mut inner = Element::x("patternFill");
            inner.set("patternType", pattern.to_name());
            let is_solid = *pattern == PatternType::Solid;
            if is_solid || *foreground != Color::Automatic {
                inner.push(write_color(Ns::X, "fgColor", *foreground, Some(64)));
            }
            if is_solid && is_change {
                inner.push(write_color(Ns::X, "bgColor", *foreground, Some(65)));
            } else if is_solid || *background != Color::Automatic {
                inner.push(write_color(Ns::X, "bgColor", *background, Some(if is_solid { 64 } else { 65 })));
            }
            element.push(inner);
        }
        Fill::Gradient(gradient) => {
            let mut inner = Element::x("gradientFill");
            if let Some(path) = gradient.path {
                inner.set("type", "path");
                for (name, side) in ["left", "top", "right", "bottom"].into_iter().zip(path) {
                    if side.0 != 0.0 {
                        inner.set_number(name, side.0);
                    }
                }
            } else if gradient.angle.0 != 0.0 {
                inner.set_number("degree", gradient.angle.0);
            }
            for (position, color) in &gradient.stops {
                let mut stop = Element::x("stop");
                stop.set_number("position", position.0);
                stop.push(write_color(Ns::X, "color", *color, None));
                inner.push(stop);
            }
            element.push(inner);
        }
    }
    element
}

fn read_border(element: &Element) -> Border {
    let style = element.attr("style").and_then(BorderStyle::from_name).unwrap_or_default();
    Border::new(
        style,
        if style == BorderStyle::None { Color::Automatic } else { child_color(element, "color").unwrap_or_default() },
    )
}

fn read_borders(element: &Element) -> Borders {
    let side = |names: [&str; 2]| names.iter().find_map(|name| element.child_local(name)).map(read_border).unwrap_or_default();
    Borders {
        left: side(["left", "start"]),
        right: side(["right", "end"]),
        top: side(["top", "top"]),
        bottom: side(["bottom", "bottom"]),
        diagonal: side(["diagonal", "diagonal"]),
        diagonal_up: element.flag("diagonalUp", false),
        diagonal_down: element.flag("diagonalDown", false),
    }
}

fn write_border(local: &str, border: Border) -> Element {
    let mut element = Element::x(local);
    if !border.is_none() {
        element.set("style", border.style.to_name());
        element.push(write_color(Ns::X, "color", border.color, None));
    }
    element
}

fn write_borders(borders: &Borders) -> Element {
    let mut element = Element::x("border");
    element.set_flag("diagonalUp", borders.diagonal_up, false);
    element.set_flag("diagonalDown", borders.diagonal_down, false);
    for (local, border) in [
        ("left", borders.left),
        ("right", borders.right),
        ("top", borders.top),
        ("bottom", borders.bottom),
        ("diagonal", borders.diagonal),
    ] {
        element.push(write_border(local, border));
    }
    element
}

/// Rotations from 91 to 180 are those below the line, and 255 is a stack of letters.
fn read_rotation(element: &Element) -> (i8, bool) {
    match element.parsed::<u32>("textRotation") {
        Some(255) => (0, true),
        Some(rotation @ 0..=90) => (rotation as i8, false),
        Some(rotation @ 91..=180) => ((90 - rotation as i32) as i8, false),
        _ => (0, false),
    }
}

fn write_rotation(rotation: i8, is_stacked: bool) -> u32 {
    match (is_stacked, rotation) {
        (true, _) => 255,
        (false, 0..) => u32::from(rotation.unsigned_abs()),
        (false, _) => 90 + u32::from(rotation.unsigned_abs()),
    }
}

fn read_order(element: &Element) -> ReadingOrder {
    match element.attr("readingOrder") {
        Some("1") => ReadingOrder::LeftToRight,
        Some("2") => ReadingOrder::RightToLeft,
        _ => ReadingOrder::Context,
    }
}

fn read_alignment(element: &Element) -> Alignment {
    let (rotation, is_stacked) = read_rotation(element);
    Alignment {
        horizontal: element.attr("horizontal").and_then(HorizontalAlignment::from_name).unwrap_or_default(),
        vertical: element.attr("vertical").and_then(VerticalAlignment::from_name).unwrap_or_default(),
        wrap: element.flag("wrapText", false),
        shrink_to_fit: element.flag("shrinkToFit", false),
        justify_last_line: element.flag("justifyLastLine", false),
        indent: element.parsed::<u32>("indent").unwrap_or(0).min(250) as u8,
        rotation,
        is_stacked,
        reading_order: read_order(element),
    }
}

fn write_alignment(alignment: &Alignment) -> Element {
    let mut element = Element::x("alignment");
    if alignment.horizontal != HorizontalAlignment::General {
        element.set("horizontal", alignment.horizontal.to_name());
    }
    if alignment.vertical != VerticalAlignment::Bottom {
        element.set("vertical", alignment.vertical.to_name());
    }
    let rotation = write_rotation(alignment.rotation, alignment.is_stacked);
    if rotation != 0 {
        element.set("textRotation", rotation.to_string());
    }
    element.set_flag("wrapText", alignment.wrap, false);
    if alignment.indent != 0 {
        element.set("indent", alignment.indent.to_string());
    }
    element.set_flag("justifyLastLine", alignment.justify_last_line, false);
    element.set_flag("shrinkToFit", alignment.shrink_to_fit, false);
    if alignment.reading_order != ReadingOrder::Context {
        element.set("readingOrder", if alignment.reading_order == ReadingOrder::LeftToRight { "1" } else { "2" });
    }
    element
}

pub(crate) fn read_dxf(element: &Element) -> StyleChange {
    let mut change = StyleChange {
        fill: read_changed_fill(element),
        number_format: element.child_local("numFmt").and_then(|format| format.shared("formatCode")),
        ..Default::default()
    };
    if let Some(font) = element.child_local("font") {
        change.font_name = value(font, "name").map(Into::into);
        change.font_size = value(font, "sz").and_then(|size| Some(Exact(size.parse().ok()?)));
        change.font_color = child_color(font, "color");
        change.font_scheme = value(font, "scheme").and_then(FontScheme::from_name);
        change.bold = toggle(font, "b");
        change.italic = toggle(font, "i");
        change.strikethrough = toggle(font, "strike");
        change.underline = underline(font);
        change.position = value(font, "vertAlign").and_then(FontPosition::from_name);
    }
    if let Some(borders) = element.child_local("border") {
        let side = |names: [&str; 2]| names.iter().find_map(|name| borders.child_local(name)).map(read_border);
        change.left = side(["left", "start"]);
        change.right = side(["right", "end"]);
        change.top = side(["top", "top"]);
        change.bottom = side(["bottom", "bottom"]);
        change.inner_horizontal = side(["horizontal", "horizontal"]);
        change.inner_vertical = side(["vertical", "vertical"]);
        let (up, down) = (borders.flag("diagonalUp", false), borders.flag("diagonalDown", false));
        change.diagonal = side(["diagonal", "diagonal"]).filter(|_| up || down).map(|border| (border, up, down));
    }
    if let Some(alignment) = element.child_local("alignment") {
        let has = |name: &str| alignment.attr(name).is_some();
        let read = read_alignment(alignment);
        change.horizontal = has("horizontal").then_some(read.horizontal);
        change.vertical = has("vertical").then_some(read.vertical);
        change.wrap = has("wrapText").then_some(read.wrap);
        change.shrink_to_fit = has("shrinkToFit").then_some(read.shrink_to_fit);
        change.indent = has("indent").then_some(read.indent);
        change.rotation = has("textRotation").then_some(read.rotation);
        change.is_stacked = has("textRotation").then_some(read.is_stacked);
        change.reading_order = has("readingOrder").then_some(read.reading_order);
    }
    if let Some(protection) = element.child_local("protection") {
        change.locked = protection.attr("locked").map(crate::text::parse_flag);
        change.formula_hidden = protection.attr("hidden").map(crate::text::parse_flag);
    }
    change
}

pub(crate) fn write_dxf(change: &StyleChange) -> Element {
    let mut element = Element::x("dxf");
    let mut font = Element::x("font");
    for (local, is_set) in [("b", change.bold), ("i", change.italic), ("strike", change.strikethrough)] {
        match is_set {
            Some(true) => font.push(Element::x(local)),
            Some(false) => font.push(val(local, "0")),
            None => {}
        }
    }
    if let Some(underline) = change.underline {
        font.push(if underline == Underline::Single { Element::x("u") } else { val("u", underline.to_name()) });
    }
    if let Some(position) = change.position {
        font.push(val("vertAlign", position.to_name()));
    }
    if let Some(size) = change.font_size {
        font.push(val("sz", crate::text::number_text(size.0)));
    }
    if let Some(color) = change.font_color {
        font.push(write_color(Ns::X, "color", color, None));
    }
    if let Some(name) = &change.font_name {
        font.push(val("name", encode_text(name).as_ref()));
    }
    if let Some(scheme) = change.font_scheme {
        font.push(val("scheme", scheme.to_name()));
    }
    if !font.children.is_empty() {
        element.push(font);
    }
    if let Some(code) = &change.number_format {
        let mut format = Element::x("numFmt");
        format.set("numFmtId", built_in_number(code).unwrap_or(164).to_string());
        format.set("formatCode", encode_text(code).as_ref());
        element.push(format);
    }
    if let Some(fill) = &change.fill {
        element.push(write_fill(fill, true));
    }
    let mut alignment = Element::x("alignment");
    if let Some(horizontal) = change.horizontal {
        alignment.set("horizontal", horizontal.to_name());
    }
    if let Some(vertical) = change.vertical {
        alignment.set("vertical", vertical.to_name());
    }
    if change.rotation.is_some() || change.is_stacked.is_some() {
        let rotation = write_rotation(change.rotation.unwrap_or(0), change.is_stacked.unwrap_or(false));
        alignment.set("textRotation", rotation.to_string());
    }
    if let Some(indent) = change.indent {
        alignment.set("indent", indent.to_string());
    }
    for (name, value) in [("wrapText", change.wrap), ("shrinkToFit", change.shrink_to_fit)] {
        if let Some(value) = value {
            alignment.set(name, if value { "1" } else { "0" });
        }
    }
    if let Some(order) = change.reading_order {
        alignment.set("readingOrder", (order as u32).to_string());
    }
    if !alignment.attributes.is_empty() {
        element.push(alignment);
    }
    let mut borders = Element::x("border");
    for (local, border) in [("left", change.left), ("right", change.right), ("top", change.top), ("bottom", change.bottom)] {
        if let Some(border) = border {
            borders.push(write_border(local, border));
        }
    }
    if let Some((border, up, down)) = change.diagonal {
        borders.set_flag("diagonalUp", up, false);
        borders.set_flag("diagonalDown", down, false);
        borders.push(write_border("diagonal", border));
    }
    for (local, border) in [("vertical", change.inner_vertical), ("horizontal", change.inner_horizontal)] {
        if let Some(border) = border {
            borders.push(write_border(local, border));
        }
    }
    if !borders.children.is_empty() {
        element.push(borders);
    }
    if change.locked.is_some() || change.formula_hidden.is_some() {
        let mut protection = Element::x("protection");
        for (name, value) in [("locked", change.locked), ("hidden", change.formula_hidden)] {
            if let Some(value) = value {
                protection.set(name, if value { "1" } else { "0" });
            }
        }
        element.push(protection);
    }
    element
}

/// The numbers that a file has for number formats. Parts other than the styles use them too.
#[derive(Clone, Debug, Default)]
pub(crate) struct NumberFormats {
    codes: Vec<(u32, Arc<str>)>,
    /// The numbers of the codes above, and of those that are the same in all files.
    numbers: FxHashMap<Arc<str>, u32>,
}

impl NumberFormats {
    fn read(codes: impl Iterator<Item = (u32, Arc<str>)>) -> Self {
        let codes: Vec<(u32, Arc<str>)> = codes.collect();
        // Files can have another code for a number that is known.
        let is_free = |number: u32| codes.iter().all(|(own, _)| *own != number);
        let built_in =
            (0..50).filter(|number| is_free(*number)).filter_map(|number| Some((built_in_format(number)?.into(), number)));
        let mut numbers: FxHashMap<Arc<str>, u32> = FxHashMap::default();
        for (code, number) in built_in.chain(codes.iter().map(|(number, code)| (code.clone(), *number))) {
            numbers.entry(code).or_insert(number);
        }
        Self { codes, numbers }
    }

    /// The code of a number, and none for that of cells without a format.
    pub fn code(&self, number: u32) -> Option<Arc<str>> {
        let own = self.codes.iter().find(|(own, _)| *own == number).map(|(_, code)| code.clone());
        own.or_else(|| built_in_format(number).map(Into::into)).filter(|code| &**code != "General")
    }

    /// The number of a code, which is added where it is new.
    pub fn number(&mut self, code: &Arc<str>) -> u32 {
        if let Some(number) = self.numbers.get(code) {
            return *number;
        }
        if self.numbers.is_empty() {
            *self = Self::read(std::iter::empty());
            return self.number(code);
        }
        let number = self.codes.iter().map(|(number, _)| number + 1).max().unwrap_or(0).max(164);
        self.codes.push((number, code.clone()));
        self.numbers.insert(code.clone(), number);
        number
    }

    pub fn len(&self) -> usize {
        self.codes.len()
    }
}

/// What the styles part has for the workbook, and what is kept to write it again.
#[derive(Clone, Debug, Default)]
pub(crate) struct StyleSource {
    pub dxfs: Dxfs,
    pub formats: NumberFormats,
    /// The parts this crate does not know: extensions and recently used colors.
    rest: Vec<Element>,
}

/// Reads the styles into the workbook.
pub(crate) fn read_styles(root: &Element, workbook: &mut Workbook) -> StyleSource {
    let list = |name: &str| root.child_local(name).into_iter().flat_map(Element::elements);
    let formats = NumberFormats::read(
        list("numFmts").filter_map(|format| Some((format.parsed("numFmtId")?, format.shared("formatCode")?))),
    );
    let fonts: Vec<Font> = list("fonts").map(read_font).collect();
    let fills: Vec<Fill> = list("fills").map(read_fill).collect();
    let borders: Vec<Borders> = list("borders").map(read_borders).collect();
    let general: Arc<str> = "General".into();
    let mut known: FxHashMap<u32, Arc<str>> = FxHashMap::default();
    let mut read_xf = |xf: &Element| {
        let number = |name: &str| xf.parsed::<usize>(name).unwrap_or(0);
        let format = number("numFmtId") as u32;
        let number_format =
            known.entry(format).or_insert_with(|| formats.code(format).unwrap_or_else(|| general.clone())).clone();
        let protection = xf.child_local("protection");
        CellStyle {
            font: fonts.get(number("fontId")).cloned().unwrap_or_default(),
            fill: fills.get(number("fillId")).cloned().unwrap_or_default(),
            borders: borders.get(number("borderId")).copied().unwrap_or_default(),
            alignment: xf.child_local("alignment").map(read_alignment).unwrap_or_default(),
            protection: Protection {
                locked: protection.is_none_or(|protection| protection.flag("locked", true)),
                hidden: protection.is_some_and(|protection| protection.flag("hidden", false)),
            },
            number_format,
            named: number("xfId") as u32,
            quote_prefix: xf.flag("quotePrefix", false),
            pivot_button: xf.flag("pivotButton", false),
        }
    };
    let bases: Vec<(CellStyle, StyleParts)> = list("cellStyleXfs")
        .map(|xf| {
            let sets = |name| xf.flag(name, true);
            let parts = StyleParts {
                number_format: sets("applyNumberFormat"),
                font: sets("applyFont"),
                fill: sets("applyFill"),
                borders: sets("applyBorder"),
                alignment: sets("applyAlignment"),
                protection: sets("applyProtection"),
            };
            (read_xf(xf), parts)
        })
        .collect();
    let mut styles: Vec<CellStyle> = list("cellXfs").map(&mut read_xf).collect();

    // Named styles in the order of the file, with Normal first.
    let mut named: Vec<(u32, NamedStyle)> = list("cellStyles")
        .map(|style| {
            let base = style.parsed("xfId").unwrap_or(0);
            let (format, parts) = bases.get(base as usize).cloned().unwrap_or_default();
            let named = NamedStyle {
                name: style.shared("name").unwrap_or_else(|| "".into()),
                style: format,
                parts,
                built_in: style.parsed("builtinId"),
                is_hidden: style.flag("hidden", false),
            };
            (base, named)
        })
        .collect();
    let normal = named.iter().position(|(_, style)| style.built_in == Some(0));
    match normal {
        Some(position) => named[..=position].rotate_right(1),
        None => {
            let (style, parts) =
                bases.first().cloned().unwrap_or_else(|| (styles.first().cloned().unwrap_or_default(), StyleParts::default()));
            named.insert(0, (0, NamedStyle { name: "Normal".into(), style, parts, built_in: Some(0), is_hidden: false }));
        }
    }
    let mut places: FxHashMap<u32, u32> = FxHashMap::default();
    for (place, (base, _)) in named.iter().enumerate() {
        places.entry(*base).or_insert(place as u32);
    }
    for style in &mut styles {
        style.named = places.get(&style.named).copied().unwrap_or(0);
    }
    let mut table = StyleTable::new(styles.first().cloned().unwrap_or_default());
    table.reset(styles);
    table.named = named
        .into_iter()
        .enumerate()
        .map(|(place, (_, mut style))| {
            style.style.named = place as u32;
            style
        })
        .collect();
    workbook.styles = Arc::new(table);

    let dxfs = root.child_local("dxfs").map(Dxfs::read).unwrap_or_default();
    if let Some(element) = root.child_local("tableStyles") {
        if let Some(name) = element.shared("defaultTableStyle") {
            workbook.default_table_style = name;
        }
        workbook.table_styles = Arc::new(element.elements().map(|style| read_table_style(style, &dxfs)).collect());
    }
    let indexed = root.path(Ns::X, &["colors", "indexedColors"]);
    if let Some(indexed) = indexed {
        let colors: Vec<u32> =
            indexed.elements().filter_map(|color| hex_color(color.attr("rgb")?)).map(|argb| argb & 0xFF_FFFF).collect();
        // The first eight repeat the ones from 8 on.
        let mut colors: Vec<u32> = colors.into_iter().skip(8).collect();
        colors.extend(INDEXED_COLORS.iter().skip(colors.len()).copied());
        colors.truncate(INDEXED_COLORS.len());
        Arc::make_mut(&mut workbook.palette).indexed = colors;
    }
    let mut rest: Vec<Element> = root.child_local("extLst").cloned().into_iter().collect();
    rest.extend(root.path(Ns::X, &["colors", "mruColors"]).cloned());
    StyleSource { dxfs, formats, rest }
}

fn read_table_style(element: &Element, dxfs: &Dxfs) -> TableStyle {
    let mut elements: Vec<_> = element
        .elements()
        .filter_map(|part| Some((table_element(part.attr("type")?)?, part.parsed("size").unwrap_or(1), dxfs.get(part, "dxfId"))))
        .collect();
    elements.sort_by_key(|(part, _, _)| *part);
    TableStyle {
        name: element.shared("name").unwrap_or_else(|| "".into()),
        for_tables: element.flag("table", true),
        for_pivot_tables: element.flag("pivot", true),
        elements,
    }
}

fn built_in_number(code: &str) -> Option<u32> {
    (0..50).find(|&number| built_in_format(number) == Some(code))
}

/// Values that are written once and referred to by their position.
struct Pool<T> {
    numbers: FxHashMap<T, usize>,
    list: Vec<T>,
}

impl<T: Clone + Eq + Hash> Pool<T> {
    fn new(first: impl IntoIterator<Item = T>) -> Self {
        let mut pool = Self { numbers: FxHashMap::default(), list: Vec::new() };
        for value in first {
            pool.add(&value);
        }
        pool
    }

    fn add(&mut self, value: &T) -> usize {
        if let Some(&number) = self.numbers.get(value) {
            return number;
        }
        self.numbers.insert(value.clone(), self.list.len());
        self.list.push(value.clone());
        self.list.len() - 1
    }

    fn write(&self, local: &str, write: impl Fn(usize, &T) -> Element) -> Element {
        let mut element = Element::x(local);
        element.set("count", self.list.len().to_string());
        element
            .children
            .extend(self.list.iter().enumerate().map(|(at, value)| ferroui_openxml::xml::Node::Element(write(at, value))));
        element
    }
}

struct Pools<'a> {
    formats: &'a mut NumberFormats,
    fonts: Pool<Font>,
    fills: Pool<Fill>,
    borders: Pool<Borders>,
}

impl Pools<'_> {
    /// `base` is the named style of the format; for a named style itself it is `None`.
    fn write_xf(&mut self, style: &CellStyle, base: Option<&CellStyle>, parts: StyleParts) -> Element {
        let mut xf = Element::x("xf");
        xf.set("numFmtId", self.formats.number(&style.number_format).to_string());
        xf.set("fontId", self.fonts.add(&style.font).to_string());
        xf.set("fillId", self.fills.add(&style.fill).to_string());
        xf.set("borderId", self.borders.add(&style.borders).to_string());
        if base.is_some() {
            xf.set("xfId", style.named.to_string());
        }
        xf.set_flag("quotePrefix", style.quote_prefix, false);
        xf.set_flag("pivotButton", style.pivot_button, false);
        let default = CellStyle::default();
        let differs =
            |is_set: fn(&CellStyle, &CellStyle) -> bool| base.is_some_and(|base| is_set(style, base) || is_set(style, &default));
        for (name, part, is_changed) in [
            ("applyNumberFormat", parts.number_format, differs(|a, b| a.number_format != b.number_format)),
            ("applyFont", parts.font, differs(|a, b| a.font != b.font)),
            ("applyFill", parts.fill, differs(|a, b| a.fill != b.fill)),
            ("applyBorder", parts.borders, differs(|a, b| a.borders != b.borders)),
            ("applyAlignment", parts.alignment, differs(|a, b| a.alignment != b.alignment)),
            ("applyProtection", parts.protection, differs(|a, b| a.protection != b.protection)),
        ] {
            match base {
                Some(_) => xf.set_flag(name, is_changed, false),
                // A named style says what it does not set.
                None => xf.set_flag(name, part, true),
            }
        }
        if style.alignment != Alignment::default() {
            xf.push(write_alignment(&style.alignment));
        }
        if style.protection != Protection::default() {
            let mut protection = Element::x("protection");
            protection.set_flag("locked", style.protection.locked, true);
            protection.set_flag("hidden", style.protection.hidden, false);
            xf.push(protection);
        }
        xf
    }
}

/// Writes the styles part. The differential formats have to be complete by now.
pub(crate) fn write_styles(workbook: &Workbook, source: &StyleSource, dxfs: &mut Dxfs, formats: &mut NumberFormats) -> Element {
    let table = &workbook.styles;
    let pattern = |pattern| Fill::Pattern { pattern, foreground: Color::Automatic, background: Color::Automatic };
    let mut pools = Pools {
        formats,
        fonts: Pool::new([table.get(StyleId(0)).font.clone()]),
        // Excel draws the first two fills this way, whatever a file says.
        fills: Pool::new([pattern(PatternType::None), pattern(PatternType::Gray125)]),
        borders: Pool::new([Borders::default()]),
    };
    let collect = |local: &str, children: Vec<Element>| {
        let mut element = Element::x(local);
        element.set("count", children.len().to_string());
        element.with_children(children)
    };
    let named = &table.named;
    let bases = named.iter().map(|named| pools.write_xf(&named.style, None, named.parts)).collect();
    let cells = table
        .iter()
        .map(|style| {
            let base = named.get(style.named as usize).unwrap_or(&named[0]);
            pools.write_xf(style, Some(&base.style), base.parts)
        })
        .collect();
    let names = named
        .iter()
        .enumerate()
        .map(|(place, style)| {
            let mut element = Element::x("cellStyle");
            element.set("name", encode_text(&style.name).as_ref());
            element.set("xfId", place.to_string());
            if let Some(number) = style.built_in {
                element.set("builtinId", number.to_string());
            }
            element.set_flag("hidden", style.is_hidden, false);
            element
        })
        .collect();
    let table_styles: Vec<Element> = workbook.table_styles.iter().map(|style| write_table_style(style, dxfs)).collect();

    let mut root = Element::x("styleSheet");
    root.declarations.push((ferroui_openxml::SmallStr::EMPTY, Ns::X));
    if !pools.formats.codes.is_empty() {
        let codes = pools.formats.codes.iter().map(|(number, code)| {
            let mut format = Element::x("numFmt");
            format.set("numFmtId", number.to_string());
            format.set("formatCode", encode_text(code).as_ref());
            format
        });
        root.push(collect("numFmts", codes.collect()));
    }
    root.push(pools.fonts.write("fonts", |_, font| write_font(font, "font", "name")));
    root.push(pools.fills.write("fills", |_, fill| write_fill(fill, false)));
    root.push(pools.borders.write("borders", |_, borders| write_borders(borders)));
    root.push(collect("cellStyleXfs", bases));
    root.push(collect("cellXfs", cells));
    root.push(collect("cellStyles", names));
    root.push(collect("dxfs", dxfs.elements.clone()));
    let mut styles = collect("tableStyles", table_styles);
    styles.set("defaultTableStyle", encode_text(&workbook.default_table_style).as_ref());
    styles.set("defaultPivotStyle", "PivotStyleLight16");
    root.push(styles);
    let recent = source.rest.iter().find(|element| element.local == "mruColors");
    let has_palette = workbook.palette.indexed != INDEXED_COLORS;
    if has_palette || recent.is_some() {
        let mut colors = Element::x("colors");
        if has_palette {
            colors.push(write_palette(&workbook.palette));
        }
        colors.children.extend(recent.cloned().map(ferroui_openxml::xml::Node::Element));
        root.push(colors);
    }
    root.children
        .extend(source.rest.iter().filter(|element| element.local == "extLst").cloned().map(ferroui_openxml::xml::Node::Element));
    root
}

fn write_palette(palette: &Palette) -> Element {
    let mut element = Element::x("indexedColors");
    for color in palette.indexed.iter().take(8).chain(&palette.indexed) {
        let mut entry = Element::x("rgbColor");
        entry.set("rgb", format!("00{color:06X}"));
        element.push(entry);
    }
    element
}

fn write_table_style(style: &TableStyle, dxfs: &mut Dxfs) -> Element {
    let mut element = Element::x("tableStyle");
    element.set("name", encode_text(&style.name).as_ref());
    element.set_flag("pivot", style.for_pivot_tables, true);
    element.set_flag("table", style.for_tables, true);
    element.set("count", style.elements.len().to_string());
    for (part, size, change) in &style.elements {
        let mut entry = Element::x("tableStyleElement");
        entry.set("type", table_element_name(*part));
        if *size != 1 {
            entry.set("size", size.to_string());
        }
        if !change.is_empty() {
            entry.set("dxfId", dxfs.number(change).to_string());
        }
        element.push(entry);
    }
    element
}
