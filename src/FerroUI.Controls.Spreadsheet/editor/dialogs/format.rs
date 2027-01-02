//! Format Cells: the number, the alignment, the font, the borders, the fill and the protection.

use super::Question;
use crate::border_box::{BorderBox, Edge, EDGES};
use crate::editor::run::formats;
use crate::editor::status::number_category;
use crate::editor::SpreadsheetEditor;
use crate::forms::{button, chosen, index_of, is_on, set_items, text_of, value_of, Form, Number};
use crate::from_palette;
use crate::session::SpreadsheetSession;
use ferroui_base::{IntoRef, Ref, Thickness};
use ferroui_controls::{Border as Box_, ComboBox, Control, TextBlock};
use ferroui_controls_office::{ColorButton, FontBox, FontSizeBox, PaletteColor};
use ferroui_spreadsheet_core::style::{
    Border, BorderStyle, CellStyle, Color, Exact, Fill, FontPosition, GradientFill, HorizontalAlignment, PatternType,
    ReadingOrder, StyleChange, Underline, VerticalAlignment,
};
use ferroui_spreadsheet_core::{CellRef, CellValue, NumberFormat, RangeRef};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// Where a dialog about a style gets its state from, and what it changes.
pub(in crate::editor) struct StyleForm {
    /// Names and contents of the tabs.
    pub parts: Vec<(&'static str, Form)>,
    read: Vec<Rc<dyn Fn() -> StyleChange>>,
    before: Vec<StyleChange>,
    borders: Option<(Ref<BorderBox>, [Option<Border>; 8])>,
}

/// What one state has and the other has not.
fn difference(before: &StyleChange, now: StyleChange) -> StyleChange {
    fn new<T: PartialEq>(before: &Option<T>, now: Option<T>) -> Option<T> {
        now.filter(|now| before.as_ref() != Some(now))
    }
    StyleChange {
        font_name: new(&before.font_name, now.font_name),
        font_size: new(&before.font_size, now.font_size),
        font_color: new(&before.font_color, now.font_color),
        font_scheme: new(&before.font_scheme, now.font_scheme),
        bold: new(&before.bold, now.bold),
        italic: new(&before.italic, now.italic),
        strikethrough: new(&before.strikethrough, now.strikethrough),
        underline: new(&before.underline, now.underline),
        position: new(&before.position, now.position),
        fill: new(&before.fill, now.fill),
        horizontal: new(&before.horizontal, now.horizontal),
        vertical: new(&before.vertical, now.vertical),
        wrap: new(&before.wrap, now.wrap),
        shrink_to_fit: new(&before.shrink_to_fit, now.shrink_to_fit),
        indent: new(&before.indent, now.indent),
        rotation: new(&before.rotation, now.rotation),
        is_stacked: new(&before.is_stacked, now.is_stacked),
        reading_order: new(&before.reading_order, now.reading_order),
        number_format: new(&before.number_format, now.number_format),
        locked: new(&before.locked, now.locked),
        formula_hidden: new(&before.formula_hidden, now.formula_hidden),
        ..StyleChange::default()
    }
}

impl StyleForm {
    /// The tabs for a style. `is_rule` leaves out what a conditional format cannot change.
    pub fn new(
        session: &Rc<SpreadsheetSession>,
        style: &CellStyle,
        value: &CellValue,
        selection: RangeRef,
        lines: [Option<Border>; 8],
        is_rule: bool,
    ) -> Self {
        let mut this = Self { parts: Vec::new(), read: Vec::new(), before: Vec::new(), borders: None };
        this.add("Number", number(session, &style.number_format, value));
        if !is_rule {
            this.add("Alignment", alignment(style));
        }
        this.add("Font", font(session, style, is_rule));
        let (form, borders) = border(session, selection, lines, is_rule);
        this.parts.push(("Border", form));
        this.borders = Some((borders, lines));
        this.add("Fill", fill(session, style));
        if !is_rule {
            this.add("Protection", protection(style));
        }
        this
    }

    fn add(&mut self, name: &'static str, (form, read): (Form, Rc<dyn Fn() -> StyleChange>)) {
        self.before.push(read());
        self.parts.push((name, form));
        self.read.push(read);
    }

    /// What is not as it was when the dialog opened.
    pub fn change(&self) -> StyleChange {
        let mut change = StyleChange::default();
        for (read, before) in self.read.iter().zip(&self.before) {
            change = change.or(&difference(before, read()));
        }
        if let Some((borders, before)) = &self.borders {
            change = change.or(&borders.change_from(*before));
        }
        change
    }
}

pub(super) type Part = (Form, Rc<dyn Fn() -> StyleChange>);

// Numbers

const CATEGORIES: [&str; 12] = [
    "General",
    "Number",
    "Currency",
    "Accounting",
    "Date",
    "Time",
    "Percentage",
    "Fraction",
    "Scientific",
    "Text",
    "Special",
    "Custom",
];

const SYMBOLS: [(&str, &str); 10] = [
    ("None", ""),
    ("$", "\"$\""),
    ("€", "[$€-2]"),
    ("£", "[$£-809]"),
    ("¥", "[$¥-411]"),
    ("zł", "[$zł-415]"),
    ("CHF", "[$CHF]"),
    ("kr", "[$kr-41D]"),
    ("₹", "[$₹-4009]"),
    ("₽", "[$₽-419]"),
];

const DATE_CODES: [&str; 17] = [
    "m/d/yyyy",
    "[$-F800]dddd\\,\\ mmmm\\ dd\\,\\ yyyy",
    "yyyy\\-mm\\-dd",
    "m/d",
    "m/d/yy",
    "mm/dd/yy",
    "d\\-mmm",
    "d\\-mmm\\-yy",
    "dd\\-mmm\\-yy",
    "mmm\\-yy",
    "mmmm\\-yy",
    "mmmm\\ d\\,\\ yyyy",
    "m/d/yy\\ h:mm\\ AM/PM",
    "m/d/yy\\ h:mm",
    "dd\\.mm\\.yyyy",
    "d/m/yyyy",
    "dddd",
];

const TIME_CODES: [&str; 9] = [
    "[$-F400]h:mm:ss\\ AM/PM",
    "h:mm",
    "h:mm\\ AM/PM",
    "h:mm:ss",
    "h:mm:ss\\ AM/PM",
    "mm:ss.0",
    "[h]:mm:ss",
    "m/d/yy\\ h:mm\\ AM/PM",
    "m/d/yy\\ h:mm",
];

const FRACTION_CODES: [(&str, &str); 9] = [
    ("Up to one digit (1/4)", "# ?/?"),
    ("Up to two digits (21/25)", "# ??/??"),
    ("Up to three digits (312/943)", "# ???/???"),
    ("As halves (1/2)", "# ?/2"),
    ("As quarters (2/4)", "# ?/4"),
    ("As eighths (4/8)", "# ?/8"),
    ("As sixteenths (8/16)", "# ??/16"),
    ("As tenths (3/10)", "# ?/10"),
    ("As hundredths (30/100)", "# ??/100"),
];

const SPECIAL_CODES: [(&str, &str); 4] = [
    ("Zip Code", "00000"),
    ("Zip Code + 4", "00000\\-0000"),
    ("Phone Number", "[<=9999999]###\\-####;\\(###\\)\\ ###\\-####"),
    ("Social Security Number", "000\\-00\\-0000"),
];

const CUSTOM_CODES: [&str; 24] = [
    "General",
    "0",
    "0.00",
    "#,##0",
    "#,##0.00",
    "#,##0_);\\(#,##0\\)",
    "#,##0_);[Red]\\(#,##0\\)",
    "#,##0.00_);\\(#,##0.00\\)",
    "#,##0.00_);[Red]\\(#,##0.00\\)",
    formats::CURRENCY,
    formats::WHOLE_PERCENTAGE,
    formats::PERCENTAGE,
    formats::SCIENTIFIC,
    "##0.0E+0",
    formats::FRACTION,
    "# ??/??",
    formats::SHORT_DATE,
    "d\\-mmm\\-yy",
    "mmm\\-yy",
    "h:mm\\ AM/PM",
    "h:mm:ss",
    "m/d/yyyy\\ h:mm",
    "[h]:mm:ss",
    "@",
];

/// The code of a number, a currency or a percentage. `negative` is 0 for a minus, 1 for red, 2 for
/// parentheses and 3 for red ones.
fn number_code(category: usize, decimals: u32, has_separator: bool, symbol: &str, negative: usize) -> String {
    let digits = if decimals == 0 { String::new() } else { format!(".{}", "0".repeat(decimals as usize)) };
    let whole = if has_separator { "#,##0" } else { "0" };
    match category {
        // A number with parentheses leaves room for the closing one where there are none.
        1 | 2 => {
            let positive = if category == 2 { format!("{symbol}#,##0{digits}") } else { format!("{whole}{digits}") };
            match negative {
                0 => positive,
                1 => format!("{positive};[Red]{positive}"),
                2 => format!("{positive}_);\\({positive}\\)"),
                _ => format!("{positive}_);[Red]\\({positive}\\)"),
            }
        }
        3 => {
            let nothing = "?".repeat(decimals as usize);
            format!("_({symbol}* #,##0{digits}_);_({symbol}* \\(#,##0{digits}\\);_({symbol}* \"-\"{nothing}_);_(@_)")
        }
        6 => format!("0{digits}%"),
        _ => format!("0{digits}E+00"),
    }
}

/// How many digits a code has after the point.
fn decimals_of(code: &str) -> u32 {
    let first = code.split(';').next().unwrap_or(code);
    first.split_once('.').map_or(0, |(_, rest)| rest.chars().take_while(|digit| matches!(digit, '0' | '#' | '?')).count() as u32)
}

pub(super) fn number(session: &Rc<SpreadsheetSession>, code: &str, value: &CellValue) -> Part {
    let form = Form::new().with_labels(120.0);
    let dates = session.read_workbook(|workbook| workbook.dates);
    let names: Vec<&str> = CATEGORIES.to_vec();
    let known = match number_category(code) {
        "Short Date" | "Long Date" => "Date",
        other => other,
    };
    let now = CATEGORIES.iter().position(|name| *name == known).unwrap_or(11);
    let left = form.part();
    left.note("Category:");
    let categories = left.list(&names, Some(now), 270.0);
    categories.set_width(140.0);
    let right = form.part();
    right.panel().set_width(330.0);
    let sample = TextBlock::new();
    let frame = Box_::new();
    frame.set_padding(Thickness::uniform(8.0));
    frame.set_border_thickness(Thickness::uniform(1.0));
    frame.set_border_brush(Some(crate::util::brush(0x6080_8080)));
    frame.set_child(Some(sample.clone().into_ref()));
    right.note("Sample");
    right.add(frame);
    let decimals =
        right.number("Decimal places", Number::COUNT.from(0.0, 30.0), f64::from(if now == 0 { 2 } else { decimals_of(code) }));
    let symbol_names: Vec<&str> = SYMBOLS.iter().map(|(name, _)| *name).collect();
    let has_symbol =
        SYMBOLS.iter().skip(1).position(|(name, mark)| code.contains(mark) || code.contains(name)).map_or(1, |index| index + 1);
    let symbol = right.choice("Symbol", &symbol_names, has_symbol);
    let separator = right.check("Use 1000 Separator (,)", code.contains("#,##0"));
    let negative = right.list(&["-1234.10", "-1234.10 in red", "(1234.10)", "(1234.10) in red"], Some(0), 110.0);
    let types = right.list::<&str>(&[], None, 190.0);
    let input = right.text("Type", code);
    let about = right.note("");

    let value = value.clone();
    let shown: Rc<dyn Fn(&str) -> String> = Rc::new(move |code| NumberFormat::parse(code).format(&value, dates).text);
    let preview = {
        let (sample, input, shown) = (sample.downgrade(), input.downgrade(), Rc::clone(&shown));
        move || {
            if let (Some(sample), Some(input)) = (sample.upgrade(), input.upgrade()) {
                let text = shown(&text_of(&input));
                sample.set_text(Some(if text.is_empty() { " " } else { &text }));
            }
        }
    };
    let preview = Rc::new(preview);
    let on_text = Rc::clone(&preview);
    input.text_changed(move |_, _| on_text());

    // The codes of the list of types, by category.
    let codes: Rc<RefCell<Vec<String>>> = Rc::default();
    let is_filling = Rc::new(Cell::new(false));
    let write = {
        let (categories, decimals, symbol, separator, negative) =
            (categories.clone(), decimals.clone(), symbol.clone(), separator.clone(), negative.clone());
        let (types, input, codes, is_filling) = (types.clone(), input.clone(), Rc::clone(&codes), Rc::clone(&is_filling));
        move || {
            if is_filling.get() {
                return;
            }
            let category = chosen(&categories).unwrap_or(0);
            let count = value_of(&decimals, 2.0) as u32;
            let mark = SYMBOLS.get(index_of(&symbol)).map_or("", |(_, mark)| *mark);
            let code = match category {
                0 => "General".to_owned(),
                1 | 2 | 3 | 6 | 8 => number_code(category, count, is_on(&separator), mark, chosen(&negative).unwrap_or(0)),
                9 => "@".to_owned(),
                _ => match chosen(&types).and_then(|index| codes.borrow().get(index).cloned()) {
                    Some(code) => code,
                    None => return,
                },
            };
            input.set_text(Some(&code));
        }
    };
    let write = Rc::new(write);
    let arrange = {
        let rows: [Ref<Control>; 2] = [parent_row(&decimals), parent_row(&symbol)];
        let (separator, negative, types, about) = (separator.clone(), negative.clone(), types.clone(), about.clone());
        let (codes, is_filling, shown) = (Rc::clone(&codes), Rc::clone(&is_filling), Rc::clone(&shown));
        let code = code.to_owned();
        move |category: usize| {
            rows[0].set_is_visible(matches!(category, 1 | 2 | 3 | 6 | 8));
            rows[1].set_is_visible(matches!(category, 2 | 3));
            separator.set_is_visible(category == 1);
            negative.set_is_visible(matches!(category, 1 | 2));
            let list: Vec<(String, String)> = match category {
                4 => DATE_CODES.iter().map(|code| (example(code, &shown), (*code).to_owned())).collect(),
                5 => TIME_CODES.iter().map(|code| (example(code, &shown), (*code).to_owned())).collect(),
                7 => FRACTION_CODES.iter().map(|(name, code)| ((*name).to_owned(), (*code).to_owned())).collect(),
                10 => SPECIAL_CODES.iter().map(|(name, code)| ((*name).to_owned(), (*code).to_owned())).collect(),
                11 => CUSTOM_CODES.iter().map(|code| ((*code).to_owned(), (*code).to_owned())).collect(),
                _ => Vec::new(),
            };
            types.set_is_visible(!list.is_empty());
            let (names, known): (Vec<String>, Vec<String>) = list.into_iter().unzip();
            is_filling.set(true);
            set_items(&types, &names, known.iter().position(|known| *known == code));
            is_filling.set(false);
            *codes.borrow_mut() = known;
            about.set_text(Some(match category {
                0 => "General format cells have no specific number format.",
                3 => "Accounting formats line up the currency symbols and decimal points in a column.",
                6 => "Percentage formats multiply the cell value by 100 and displays the result with a percent symbol.",
                9 => "Text format cells are treated as text even when a number is in the cell.",
                11 => "Type the number format code, using one of the existing codes as a starting point.",
                _ => "",
            }));
        }
    };
    arrange(now);
    preview();
    let weak = categories.downgrade();
    let writing = Rc::clone(&write);
    categories.selection_changed(move |_, _| {
        if let Some(category) = weak.upgrade().and_then(|list| chosen(&list)) {
            arrange(category);
            writing();
        }
    });
    for list in [&negative, &types] {
        let writing = Rc::clone(&write);
        list.selection_changed(move |_, _| writing());
    }
    let writing = Rc::clone(&write);
    decimals.value_changed(move |_, _| writing());
    let writing = Rc::clone(&write);
    symbol.selection_changed(move |_, _| writing());
    let writing = write;
    separator.is_checked_changed(move |_, _| writing());
    form.beside(&[&left, &right]);
    let read = move || {
        let code = text_of(&input);
        StyleChange { number_format: (!code.trim().is_empty()).then(|| Arc::from(code.as_str())), ..StyleChange::default() }
    };
    (form, Rc::new(read))
}

/// The row of a form that a control is in.
pub(in crate::editor) fn parent_row(control: &ferroui_base::StyledElement) -> Ref<Control> {
    let parent = control.parent().and_then(|parent| parent.cast::<Control>());
    parent.unwrap_or_else(Control::new)
}

/// A date with a code: of the cell, or a date of spring where the cell has none.
fn example(code: &str, shown: &Rc<dyn Fn(&str) -> String>) -> String {
    let own = shown(code);
    let is_shown = !own.is_empty() && !own.starts_with('#') && own.chars().any(|letter| letter.is_ascii_digit());
    if is_shown && shown("0").trim_start_matches('-').len() >= 5 {
        return own;
    }
    NumberFormat::parse(code).format(&CellValue::Number(40_982.562_5), ferroui_spreadsheet_core::DateSystem::Date1900).text
}

// Alignment

const HORIZONTAL: [(&str, HorizontalAlignment); 8] = [
    ("General", HorizontalAlignment::General),
    ("Left (Indent)", HorizontalAlignment::Left),
    ("Center", HorizontalAlignment::Center),
    ("Right (Indent)", HorizontalAlignment::Right),
    ("Fill", HorizontalAlignment::Fill),
    ("Justify", HorizontalAlignment::Justify),
    ("Center Across Selection", HorizontalAlignment::CenterAcrossSelection),
    ("Distributed (Indent)", HorizontalAlignment::Distributed),
];

const VERTICAL: [(&str, VerticalAlignment); 5] = [
    ("Top", VerticalAlignment::Top),
    ("Center", VerticalAlignment::Center),
    ("Bottom", VerticalAlignment::Bottom),
    ("Justify", VerticalAlignment::Justify),
    ("Distributed", VerticalAlignment::Distributed),
];

const ORDERS: [(&str, ReadingOrder); 3] = [
    ("Context", ReadingOrder::Context),
    ("Left-to-Right", ReadingOrder::LeftToRight),
    ("Right-to-Left", ReadingOrder::RightToLeft),
];

/// A list of names with what each stands for.
pub(super) fn pick<T: Copy + PartialEq>(form: &Form, name: &str, known: &[(&str, T)], now: T) -> Ref<ComboBox> {
    let names: Vec<&str> = known.iter().map(|(name, _)| *name).collect();
    form.choice(name, &names, known.iter().position(|(_, value)| *value == now).unwrap_or(0))
}

pub(super) fn picked<T: Copy>(choice: &ComboBox, known: &[(&str, T)]) -> Option<T> {
    known.get(index_of(choice)).map(|(_, value)| *value)
}

fn alignment(style: &CellStyle) -> Part {
    let form = Form::new();
    let now = &style.alignment;
    let horizontal = pick(&form, "Horizontal", &HORIZONTAL, now.horizontal);
    let indent = form.number("Indent", Number::COUNT.from(0.0, 250.0), f64::from(now.indent));
    let vertical = pick(&form, "Vertical", &VERTICAL, now.vertical);
    form.heading("Orientation");
    let rotation = form.number("Degrees", Number::COUNT.from(-90.0, 90.0), f64::from(now.rotation));
    let stacked = form.check("Vertical text", now.is_stacked);
    form.heading("Text control");
    let wrap = form.check("Wrap text", now.wrap);
    let shrink = form.check("Shrink to fit", now.shrink_to_fit);
    let order = pick(&form, "Text direction", &ORDERS, now.reading_order);
    let read = move || StyleChange {
        horizontal: picked(&horizontal, &HORIZONTAL),
        vertical: picked(&vertical, &VERTICAL),
        indent: Some(value_of(&indent, 0.0).clamp(0.0, 250.0) as u8),
        rotation: Some(if is_on(&stacked) { 0 } else { value_of(&rotation, 0.0).clamp(-90.0, 90.0) as i8 }),
        is_stacked: Some(is_on(&stacked)),
        wrap: Some(is_on(&wrap)),
        shrink_to_fit: Some(is_on(&shrink)),
        reading_order: picked(&order, &ORDERS),
        ..StyleChange::default()
    };
    (form, Rc::new(read))
}

// The font

const UNDERLINES: [(&str, Underline); 5] = [
    ("None", Underline::None),
    ("Single", Underline::Single),
    ("Double", Underline::Double),
    ("Single Accounting", Underline::SingleAccounting),
    ("Double Accounting", Underline::DoubleAccounting),
];

fn color_of(button: &ColorButton) -> Option<Color> {
    from_palette(button.palette().selected().unwrap_or(PaletteColor::None))
}

fn font(session: &Rc<SpreadsheetSession>, style: &CellStyle, is_rule: bool) -> Part {
    let form = Form::new();
    let now = &style.font;
    let name = FontBox::new();
    let size = FontSizeBox::new();
    // What was chosen last: the boxes show it, and have no value of their own.
    type Chosen = (Option<Arc<str>>, Option<f64>);
    let chosen: Rc<RefCell<Chosen>> = Rc::default();
    if !is_rule {
        let (major, minor) = session.read_workbook(|workbook| workbook.theme_fonts.clone());
        name.set_theme_fonts(&[&major, &minor]);
        name.set_font(Some(&now.name));
        size.set_size(Some(now.size.0), false);
        let store = Rc::clone(&chosen);
        name.picked(move |name| store.borrow_mut().0 = Some(name.into())).detach();
        let store = Rc::clone(&chosen);
        size.picked(move |size| store.borrow_mut().1 = Some(size)).detach();
        form.row("Font", name.clone());
        form.row("Size", size.clone());
    }
    let bold = form.check("Bold", now.bold);
    let italic = form.check("Italic", now.italic);
    let underline = pick(&form, "Underline", &UNDERLINES, now.underline);
    let color = session.color_button(Some(now.color));
    color.palette().set_automatic(Some(ferroui_base::media::Color::from_uint32(0xFF00_0000)));
    form.row("Color", color.clone());
    form.heading("Effects");
    let strikethrough = form.check("Strikethrough", now.strikethrough);
    let position = (!is_rule).then(|| {
        let up = form.check("Superscript", now.position == FontPosition::Superscript);
        let down = form.check("Subscript", now.position == FontPosition::Subscript);
        for (one, other) in [(&up, &down), (&down, &up)] {
            let (weak, other) = (one.downgrade(), other.downgrade());
            one.is_checked_changed(move |_, _| {
                if let (Some(one), Some(other)) = (weak.upgrade(), other.upgrade()) {
                    if is_on(&one) {
                        other.set_is_checked(Some(false));
                    }
                }
            });
        }
        (up, down)
    });
    let read = move || {
        let (name, size) = chosen.borrow().clone();
        StyleChange {
            font_name: name,
            font_size: size.map(|size| Exact(size.clamp(1.0, 409.0))),
            bold: Some(is_on(&bold)),
            italic: Some(is_on(&italic)),
            underline: picked(&underline, &UNDERLINES),
            font_color: color_of(&color),
            strikethrough: Some(is_on(&strikethrough)),
            position: position.as_ref().map(|(up, down)| match (is_on(up), is_on(down)) {
                (true, _) => FontPosition::Superscript,
                (_, true) => FontPosition::Subscript,
                _ => FontPosition::Baseline,
            }),
            ..StyleChange::default()
        }
    };
    (form, Rc::new(read))
}

// Borders

pub(super) const LINES: [(&str, BorderStyle); 14] = [
    ("None", BorderStyle::None),
    ("Hair", BorderStyle::Hair),
    ("Dotted", BorderStyle::Dotted),
    ("Dash Dot Dot", BorderStyle::DashDotDot),
    ("Dash Dot", BorderStyle::DashDot),
    ("Dashed", BorderStyle::Dashed),
    ("Thin", BorderStyle::Thin),
    ("Medium Dash Dot Dot", BorderStyle::MediumDashDotDot),
    ("Slanted Dash Dot", BorderStyle::SlantDashDot),
    ("Medium Dash Dot", BorderStyle::MediumDashDot),
    ("Medium Dashed", BorderStyle::MediumDashed),
    ("Medium", BorderStyle::Medium),
    ("Thick", BorderStyle::Thick),
    ("Double", BorderStyle::Double),
];

fn border(
    session: &Rc<SpreadsheetSession>,
    selection: RangeRef,
    lines: [Option<Border>; 8],
    is_rule: bool,
) -> (Form, Ref<BorderBox>) {
    let form = Form::new().with_labels(70.0);
    let left = form.part();
    left.note("Line style:");
    let style = left.list(&LINES.map(|(name, _)| name), Some(6), 190.0);
    style.set_width(190.0);
    let color = session.color_button(Some(Color::Automatic));
    color.palette().set_automatic(Some(ferroui_base::media::Color::from_uint32(0xFF00_0000)));
    left.row("Color", color.clone());
    let right = form.part();
    let picture = BorderBox::new();
    picture.set_inner(selection.column_count() > 1 && !is_rule, selection.row_count() > 1 && !is_rule);
    let weak = Rc::downgrade(session);
    picture.set_colors(move |line| {
        let session = weak.upgrade();
        session.and_then(|session| session.read_workbook(|workbook| workbook.palette.resolve(line.color))).unwrap_or(0xFF00_0000)
    });
    picture.set_lines(lines);
    let line = {
        let (style, color) = (style.clone(), color.clone());
        move || {
            let style = chosen(&style).and_then(|index| LINES.get(index)).map_or(BorderStyle::Thin, |(_, style)| *style);
            Border::new(style, color_of(&color).unwrap_or(Color::Automatic))
        }
    };
    let line = Rc::new(line);
    let update = {
        let (picture, line) = (picture.downgrade(), Rc::clone(&line));
        move || {
            if let Some(picture) = picture.upgrade() {
                picture.set_line(line());
            }
        }
    };
    let update = Rc::new(update);
    update();
    let on_style = Rc::clone(&update);
    style.selection_changed(move |_, _| on_style());
    color.palette().picked(move |_| update()).detach();
    let preset = |name: &str, edges: &'static [Edge], is_cleared: bool| -> Ref<Control> {
        let (picture, line) = (picture.downgrade(), Rc::clone(&line));
        button(name, move || {
            let Some(picture) = picture.upgrade() else {
                return;
            };
            for edge in edges {
                picture.set_edge(*edge, if is_cleared { Border::default() } else { line() });
            }
        })
        .into_ref()
    };
    right.note("Presets");
    right.line(vec![preset("None", &EDGES, true), preset("Outline", &EDGES[..4], false), preset("Inside", &EDGES[4..6], false)]);
    right.note("Click the edges to draw the line or to take it away.");
    right.add(picture.clone());
    let edge = |name: &str, edge: Edge| -> Ref<Control> {
        let picture = picture.downgrade();
        let button = button(name, move || {
            if let Some(picture) = picture.upgrade() {
                picture.toggle(edge);
            }
        });
        button.set_padding(Thickness::symmetric(8.0, 3.0));
        button.into_ref()
    };
    right.line(vec![edge("Top", Edge::Top), edge("Bottom", Edge::Bottom), edge("Left", Edge::Left), edge("Right", Edge::Right)]);
    if !is_rule {
        right.line(vec![edge("Diagonal ╱", Edge::DiagonalUp), edge("Diagonal ╲", Edge::DiagonalDown)]);
    }
    form.beside(&[&left, &right]);
    (form, picture)
}

// Fills

const PATTERNS: [(&str, PatternType); 18] = [
    ("Solid", PatternType::Solid),
    ("75% Gray", PatternType::DarkGray),
    ("50% Gray", PatternType::MediumGray),
    ("25% Gray", PatternType::LightGray),
    ("12.5% Gray", PatternType::Gray125),
    ("6.25% Gray", PatternType::Gray0625),
    ("Horizontal Stripe", PatternType::DarkHorizontal),
    ("Vertical Stripe", PatternType::DarkVertical),
    ("Reverse Diagonal Stripe", PatternType::DarkDown),
    ("Diagonal Stripe", PatternType::DarkUp),
    ("Diagonal Crosshatch", PatternType::DarkGrid),
    ("Thick Diagonal Crosshatch", PatternType::DarkTrellis),
    ("Thin Horizontal Stripe", PatternType::LightHorizontal),
    ("Thin Vertical Stripe", PatternType::LightVertical),
    ("Thin Reverse Diagonal Stripe", PatternType::LightDown),
    ("Thin Diagonal Stripe", PatternType::LightUp),
    ("Thin Horizontal Crosshatch", PatternType::LightGrid),
    ("Thin Diagonal Crosshatch", PatternType::LightTrellis),
];

/// The angles of linear gradients; `None` goes from the edges to the middle.
const SHADINGS: [(&str, Option<f64>); 5] = [
    ("Horizontal", Some(90.0)),
    ("Vertical", Some(0.0)),
    ("Diagonal up", Some(45.0)),
    ("Diagonal down", Some(135.0)),
    ("From center", None),
];

fn fill(session: &Rc<SpreadsheetSession>, style: &CellStyle) -> Part {
    let form = Form::new();
    let old = style.fill.clone();
    let (kind, pattern, back, ink) = match &old {
        Fill::Pattern { pattern: PatternType::None, .. } => (0, PatternType::Solid, None, Color::Automatic),
        Fill::Pattern { pattern: PatternType::Solid, foreground, .. } => {
            (1, PatternType::Solid, Some(*foreground), Color::Automatic)
        }
        Fill::Pattern { pattern, foreground, background } => (1, *pattern, Some(*background), *foreground),
        Fill::Gradient(gradient) => {
            let first = gradient.stops.first().map_or(Color::WHITE, |stop| stop.1);
            (2, PatternType::Solid, Some(first), gradient.stops.last().map_or(Color::WHITE, |stop| stop.1))
        }
    };
    let kinds = form.radio(&["No fill", "Color and pattern", "Gradient"], kind);
    let back_button = session.color_button(Some(back.unwrap_or(Color::WHITE)));
    form.row("Background color", back_button.clone());
    let pattern_row = form.part();
    let patterns = pick(&pattern_row, "Pattern style", &PATTERNS, pattern);
    form.add(pattern_row.panel().clone());
    let ink_button = session.color_button(Some(ink));
    ink_button.palette().set_automatic(Some(ferroui_base::media::Color::from_uint32(0xFF00_0000)));
    form.row("Pattern color", ink_button.clone());
    let shading_row = form.part();
    let shading = match &old {
        Fill::Gradient(gradient) if gradient.path.is_none() => {
            SHADINGS.iter().position(|(_, angle)| *angle == Some(gradient.angle.0)).unwrap_or(0)
        }
        Fill::Gradient(_) => 4,
        Fill::Pattern { .. } => 0,
    };
    let shadings = shading_row.choice("Shading style", &SHADINGS.map(|(name, _)| name), shading);
    form.add(shading_row.panel().clone());
    form.note("A gradient goes from the background color to the pattern color.");
    let show = {
        let (patterns, shading) = (pattern_row.panel().clone(), shading_row.panel().clone());
        move |kind: usize| {
            patterns.set_is_visible(kind == 1);
            shading.set_is_visible(kind == 2);
        }
    };
    show(kind);
    // A color that is picked is meant to be seen.
    let first = kinds.clone();
    back_button
        .palette()
        .picked(move |_| {
            if first.index() == 0 {
                first.set_index(1);
            }
        })
        .detach();
    kinds.changed(show);
    let state = move || {
        let back = color_of(&back_button);
        let ink = color_of(&ink_button).unwrap_or(Color::Automatic);
        (kinds.index(), picked(&patterns, &PATTERNS).unwrap_or(PatternType::Solid), back, ink, index_of(&shadings))
    };
    let before = state();
    let read = move || {
        let now = state();
        // An untouched form keeps what it does not show, such as more colors of a gradient.
        let fill = if now == before {
            old.clone()
        } else {
            let (kind, pattern, back, ink, shading) = now;
            match (kind, back) {
                (0, _) | (1, None) => Fill::default(),
                (1, Some(back)) if pattern == PatternType::Solid => Fill::solid(back),
                (1, Some(back)) => Fill::Pattern { pattern, foreground: ink, background: back },
                (_, back) => {
                    let angle = SHADINGS.get(shading).and_then(|(_, angle)| *angle);
                    let half = Exact(0.5);
                    Fill::Gradient(Arc::new(GradientFill {
                        angle: Exact(angle.unwrap_or(0.0)),
                        path: angle.is_none().then_some([half; 4]),
                        stops: vec![(Exact(0.0), back.unwrap_or(Color::WHITE)), (Exact(1.0), ink)],
                    }))
                }
            }
        };
        StyleChange { fill: Some(fill), ..StyleChange::default() }
    };
    (form, Rc::new(read))
}

fn protection(style: &CellStyle) -> Part {
    let form = Form::new();
    let locked = form.check("Locked", style.protection.locked);
    let hidden = form.check("Hidden", style.protection.hidden);
    form.note("Locking cells or hiding formulas has no effect until you protect the worksheet.");
    let read =
        move || StyleChange { locked: Some(is_on(&locked)), formula_hidden: Some(is_on(&hidden)), ..StyleChange::default() };
    (form, Rc::new(read))
}

/// The borders of the cells of a range; `None` where they differ.
pub(super) fn borders_of(session: &SpreadsheetSession, range: RangeRef) -> [Option<Border>; 8] {
    /// More cells than these are not looked at one by one.
    const MOST: u32 = 200;
    session
        .read_sheet(|workbook, sheet| {
            let style = |row: u32, column: u32| workbook.styles.get(sheet.style(CellRef::new(row, column))).borders;
            let (rows, columns) = (
                range.start.row..=range.end.row.min(range.start.row + MOST),
                range.start.column..=range.end.column.min(range.start.column + MOST),
            );
            let common = |mut lines: Box<dyn Iterator<Item = Border> + '_>| {
                let first = lines.next()?;
                lines.all(|line| line == first).then_some(first)
            };
            // An edge has the line of either of its cells.
            let either = |one: Border, other: Border| if one.is_none() { other } else { one };
            let left = common(Box::new(rows.clone().map(|row| style(row, range.start.column).left)));
            let right = common(Box::new(rows.clone().map(|row| style(row, range.end.column).right)));
            let top = common(Box::new(columns.clone().map(|column| style(range.start.row, column).top)));
            let bottom = common(Box::new(columns.clone().map(|column| style(range.end.row, column).bottom)));
            let across = columns.clone().zip(columns.clone().skip(1));
            let vertical = common(Box::new(
                across
                    .flat_map(|(one, other)| rows.clone().take(20).map(move |row| (row, one, other)))
                    .map(|(row, one, other)| either(style(row, one).right, style(row, other).left)),
            ));
            let down = rows.clone().zip(rows.clone().skip(1));
            let horizontal = common(Box::new(
                down.flat_map(|(one, other)| columns.clone().take(20).map(move |column| (column, one, other)))
                    .map(|(column, one, other)| either(style(one, column).bottom, style(other, column).top)),
            ));
            let first = style(range.start.row, range.start.column);
            let diagonal = |is_there: bool| Some(if is_there { first.diagonal } else { Border::default() });
            let inner = |line: Option<Border>, has: bool| if has { line } else { Some(Border::default()) };
            [
                left,
                right,
                top,
                bottom,
                inner(vertical, range.column_count() > 1),
                inner(horizontal, range.row_count() > 1),
                diagonal(first.diagonal_up),
                diagonal(first.diagonal_down),
            ]
        })
        .unwrap_or([Some(Border::default()); 8])
}

impl SpreadsheetEditor {
    /// Opens the dialog for the format of the selected cells on one of its pages: 0 for the number,
    /// 1 the alignment, 2 the font, 3 the borders, 4 the fill and 5 the protection.
    pub fn show_format_cells(&self, page: usize) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let active = session.active_cell();
        let Some((style, value)) =
            session.read_sheet(|workbook, sheet| (workbook.styles.get(sheet.style(active)).clone(), sheet.cells.value(active)))
        else {
            return false;
        };
        let range = session.selection().last().copied().unwrap_or(RangeRef::cell(active));
        let style_form = StyleForm::new(&session, &style, &value, range, borders_of(&session, range), false);
        let form = Form::new();
        let parts: Vec<(&str, &Form)> = style_form.parts.iter().map(|(name, form)| (*name, form)).collect();
        let tabs = form.tabs(&parts);
        tabs.set_selected_index(i32::try_from(page).unwrap_or(0));
        let question = Question::new("Format Cells", form).first(&tabs).answer("OK", move |this| {
            let change = style_form.change();
            if !change.is_empty() {
                this.format(&change);
            }
            true
        });
        self.ask(question)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_made_from_their_parts() {
        assert_eq!(number_code(1, 2, true, "", 0), "#,##0.00");
        assert_eq!(number_code(1, 0, false, "", 3), "0_);[Red]\\(0\\)");
        assert_eq!(number_code(2, 2, false, "\"$\"", 0), formats::CURRENCY);
        assert_eq!(number_code(3, 2, false, "\"$\"", 0), formats::ACCOUNTING);
        assert_eq!(number_code(3, 2, false, "", 0), formats::COMMA);
        assert_eq!(number_code(6, 2, false, "", 0), formats::PERCENTAGE);
        assert_eq!(number_code(8, 2, false, "", 0), formats::SCIENTIFIC);
        assert_eq!((decimals_of("#,##0.00_);x"), decimals_of("0%"), decimals_of("0.000")), (2, 0, 3));
    }

    #[test]
    fn only_what_is_new_changes() {
        let before = StyleChange { bold: Some(true), italic: Some(false), ..StyleChange::default() };
        let now = StyleChange { bold: Some(true), italic: Some(true), wrap: Some(false), ..StyleChange::default() };
        assert_eq!(difference(&before, now), StyleChange { italic: Some(true), wrap: Some(false), ..StyleChange::default() });
    }
}
