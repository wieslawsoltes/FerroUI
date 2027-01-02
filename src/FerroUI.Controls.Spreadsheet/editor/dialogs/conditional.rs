//! Conditional formats: the dialog for one rule, and the list of all of them.

use super::super::SpreadsheetEditor;
use super::format::{pick, picked, StyleForm};
use super::validation::{has_second, OPERATORS};
use super::{formula_at, formula_text, operand_at, operand_text, parent_row, Question};
use crate::forms::{check_box, chosen, index_of, is_on, set_choices, text_of, value_of, Form, Number};
use crate::from_palette;
use crate::session::SpreadsheetSession;
use ferroui_base::{IntoRef, Ref};
use ferroui_controls::{ComboBox, TextBox};
use ferroui_controls_office::{ColorButton, PaletteColor};
use ferroui_spreadsheet_core::conditional::{
    BarDirection, ConditionKind, ConditionalFormat, DataBar, IconSet, IconSetKind, TextCondition, Threshold, TimePeriod,
};
use ferroui_spreadsheet_core::style::{Border, BorderStyle, CellStyle, Color, Fill, StyleChange};
use ferroui_spreadsheet_core::{CellRef, CellValue, DateSystem, EditError, RangeRef};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

const TYPES: [&str; 6] = [
    "Format all cells based on their values",
    "Format only cells that contain",
    "Format only top or bottom ranked values",
    "Format only values that are above or below average",
    "Format only unique or duplicate values",
    "Use a formula to determine which cells to format",
];

const STYLES: [&str; 4] = ["2-Color Scale", "3-Color Scale", "Data Bar", "Icon Sets"];

const CONTAINS: [&str; 8] =
    ["Cell Value", "Specific Text", "Dates Occurring", "Blanks", "No Blanks", "Errors", "No Errors", "(other)"];

const TEXTS: [(&str, TextCondition); 4] = [
    ("containing", TextCondition::Contains),
    ("not containing", TextCondition::NotContains),
    ("beginning with", TextCondition::BeginsWith),
    ("ending with", TextCondition::EndsWith),
];

pub(super) const PERIODS: [(&str, TimePeriod); 10] = [
    ("Yesterday", TimePeriod::Yesterday),
    ("Today", TimePeriod::Today),
    ("Tomorrow", TimePeriod::Tomorrow),
    ("In the last 7 days", TimePeriod::Last7Days),
    ("Last week", TimePeriod::LastWeek),
    ("This week", TimePeriod::ThisWeek),
    ("Next week", TimePeriod::NextWeek),
    ("Last month", TimePeriod::LastMonth),
    ("This month", TimePeriod::ThisMonth),
    ("Next month", TimePeriod::NextMonth),
];

/// Above and below the average: whether it is below, whether the average itself counts, and how
/// many standard deviations away.
type Average = (bool, bool, Option<u32>);

const AVERAGES: [(&str, Average); 10] = [
    ("above", (false, false, None)),
    ("below", (true, false, None)),
    ("equal or above", (false, true, None)),
    ("equal or below", (true, true, None)),
    ("1 std dev above", (false, false, Some(1))),
    ("1 std dev below", (true, false, Some(1))),
    ("2 std dev above", (false, false, Some(2))),
    ("2 std dev below", (true, false, Some(2))),
    ("3 std dev above", (false, false, Some(3))),
    ("3 std dev below", (true, false, Some(3))),
];

const ICONS: [(&str, IconSetKind); 20] = [
    ("3 Arrows (colored)", IconSetKind::ThreeArrows),
    ("3 Arrows (gray)", IconSetKind::ThreeArrowsGray),
    ("3 Flags", IconSetKind::ThreeFlags),
    ("3 Traffic lights (unrimmed)", IconSetKind::ThreeTrafficLights1),
    ("3 Traffic lights (rimmed)", IconSetKind::ThreeTrafficLights2),
    ("3 Signs", IconSetKind::ThreeSigns),
    ("3 Symbols (circled)", IconSetKind::ThreeSymbols),
    ("3 Symbols (uncircled)", IconSetKind::ThreeSymbols2),
    ("3 Stars", IconSetKind::ThreeStars),
    ("3 Triangles", IconSetKind::ThreeTriangles),
    ("4 Arrows (colored)", IconSetKind::FourArrows),
    ("4 Arrows (gray)", IconSetKind::FourArrowsGray),
    ("Red to black", IconSetKind::FourRedToBlack),
    ("4 Ratings", IconSetKind::FourRating),
    ("4 Traffic lights", IconSetKind::FourTrafficLights),
    ("5 Arrows (colored)", IconSetKind::FiveArrows),
    ("5 Arrows (gray)", IconSetKind::FiveArrowsGray),
    ("5 Ratings", IconSetKind::FiveRating),
    ("5 Quarters", IconSetKind::FiveQuarters),
    ("5 Boxes", IconSetKind::FiveBoxes),
];

/// What a limit can be: the names of a list, in which the first is for the end of the scale.
const LIMITS: [&str; 6] = ["Lowest value", "Number", "Percent", "Formula", "Percentile", "Automatic"];

/// An input for a limit: its kind and its value.
#[derive(Clone)]
struct Limit {
    kind: Ref<ComboBox>,
    value: Ref<TextBox>,
    is_maximum: bool,
}

/// The cells a rule is for, which its formulas are relative to.
#[derive(Clone, Copy)]
struct Place {
    active: CellRef,
    origin: CellRef,
    dates: DateSystem,
}

impl Limit {
    fn new(form: &Form, name: &str, now: &Threshold, place: Place, is_maximum: bool) -> Self {
        let (kind, text) = match now {
            Threshold::Minimum | Threshold::Maximum => (0, String::new()),
            Threshold::Number(number) => (1, number.to_string()),
            Threshold::Percent(number) => (2, number.to_string()),
            Threshold::Formula(formula) => (3, format!("={}", formula_text(formula, place.origin, place.active))),
            Threshold::Percentile(number) => (4, number.to_string()),
            Threshold::AutomaticMinimum | Threshold::AutomaticMaximum => (5, String::new()),
        };
        let names = LIMITS.map(|name| if is_maximum && name == "Lowest value" { "Highest value" } else { name });
        let choice = ComboBox::new();
        set_choices(&choice, &names, kind);
        choice.set_width(140.0);
        let value = TextBox::new();
        value.set_text(Some(&text));
        value.set_width(120.0);
        let show = {
            let (choice, value) = (choice.downgrade(), value.downgrade());
            move || {
                if let (Some(choice), Some(value)) = (choice.upgrade(), value.upgrade()) {
                    value.set_is_enabled((1..=4).contains(&index_of(&choice)));
                }
            }
        };
        show();
        choice.selection_changed(move |_, _| show());
        form.line(vec![row_label(name), choice.clone().into_ref(), value.clone().into_ref()]);
        Self { kind: choice, value, is_maximum }
    }

    fn read(&self, place: Place) -> Result<Threshold, EditError> {
        let text = text_of(&self.value);
        let number = || {
            text.trim().trim_end_matches('%').trim().parse::<f64>().map_err(|_| EditError::Invalid("A value is not a number."))
        };
        let part = || {
            number().and_then(|number| match number {
                0.0..=100.0 => Ok(number),
                _ => Err(EditError::Invalid("A percentage has to be between 0 and 100.")),
            })
        };
        Ok(match index_of(&self.kind) {
            0 => {
                if self.is_maximum {
                    Threshold::Maximum
                } else {
                    Threshold::Minimum
                }
            }
            1 => Threshold::Number(number()?),
            2 => Threshold::Percent(part()?),
            3 => Threshold::Formula(formula_at(&text, place.active, place.origin)?),
            4 => Threshold::Percentile(part()?),
            _ => {
                if self.is_maximum {
                    Threshold::AutomaticMaximum
                } else {
                    Threshold::AutomaticMinimum
                }
            }
        })
    }
}

fn row_label(text: &str) -> Ref<ferroui_controls::Control> {
    let label = crate::forms::label(text);
    label.set_width(80.0);
    label.into_ref()
}

fn color_of(button: &ColorButton) -> Color {
    from_palette(button.palette().selected().unwrap_or(PaletteColor::Automatic)).unwrap_or(Color::Automatic)
}

/// The rules of the dialog that a kind of condition belongs to.
const fn type_of(kind: &ConditionKind) -> usize {
    match kind {
        ConditionKind::ColorScale(_) | ConditionKind::DataBar(_) | ConditionKind::IconSet(_) => 0,
        ConditionKind::Top { .. } => 2,
        ConditionKind::Average { .. } => 3,
        ConditionKind::Duplicates | ConditionKind::Uniques => 4,
        ConditionKind::Formula(_) => 5,
        _ => 1,
    }
}

/// What a page of the dialog makes of its inputs.
type Read = Rc<dyn Fn() -> Result<ConditionKind, EditError>>;

/// The page for scales, bars and icons.
fn scale_page(session: &Rc<SpreadsheetSession>, kind: &ConditionKind, place: Place) -> (Form, Read) {
    let form = Form::new().with_labels(90.0);
    let style = match kind {
        ConditionKind::ColorScale(stops) if stops.len() > 2 => 1,
        ConditionKind::DataBar(_) => 2,
        ConditionKind::IconSet(_) => 3,
        _ => 0,
    };
    let choice = form.choice("Format style", &STYLES, style);

    // Colors: the middle one is only in scales of three.
    let usual = [
        (Threshold::Minimum, Color::rgb(0xF8_69_6B)),
        (Threshold::Percentile(50.0), Color::rgb(0xFF_EB_84)),
        (Threshold::Maximum, Color::rgb(0x63_BE_7B)),
    ];
    let stops: Vec<(Threshold, Color)> = match kind {
        ConditionKind::ColorScale(stops) if stops.len() == 2 => {
            vec![stops[0].clone(), usual[1].clone(), stops[1].clone()]
        }
        ConditionKind::ColorScale(stops) if stops.len() == 3 => stops.clone(),
        _ => usual.to_vec(),
    };
    let colors = form.part();
    let scale: Vec<(Limit, Ref<ColorButton>, Form)> = ["Minimum", "Midpoint", "Maximum"]
        .into_iter()
        .zip(&stops)
        .enumerate()
        .map(|(index, (name, (at, color)))| {
            let row = colors.part();
            let limit = Limit::new(&row, name, at, place, index == 2);
            let button = session.color_button(Some(*color));
            row.row("Color", button.clone());
            colors.add(row.panel().clone());
            (limit, button, row)
        })
        .collect();
    form.add(colors.panel().clone());

    let bar = match kind {
        ConditionKind::DataBar(bar) => DataBar::clone(bar),
        _ => DataBar { border_color: Some(Color::rgb(0x63_8E_C6)), ..DataBar::default() },
    };
    let bars = form.part();
    let bar_low = Limit::new(&bars, "Minimum", &bar.minimum, place, false);
    let bar_high = Limit::new(&bars, "Maximum", &bar.maximum, place, true);
    let bar_color = session.color_button(Some(bar.color));
    bars.row("Bar color", bar_color.clone());
    let gradient = bars.choice("Fill", &["Solid Fill", "Gradient Fill"], usize::from(bar.is_gradient));
    let border = bars.check("Solid border", bar.border_color.is_some());
    let negative = session.color_button(Some(bar.negative_color.unwrap_or(bar.color)));
    bars.row("Negative bars", negative.clone());
    let directions = [
        ("Context", BarDirection::Context),
        ("Left-to-Right", BarDirection::LeftToRight),
        ("Right-to-Left", BarDirection::RightToLeft),
    ];
    let direction = pick(&bars, "Direction", &directions, bar.direction);
    let bar_only = bars.check("Show Bar Only", !bar.show_value);
    form.add(bars.panel().clone());

    let icons = form.part();
    let icon_set = match kind {
        ConditionKind::IconSet(set) => IconSet::clone(set),
        _ => usual_icons(IconSetKind::ThreeTrafficLights1),
    };
    let set = pick(&icons, "Icon style", &ICONS, icon_set.kind);
    let reverse = icons.check("Reverse icon order", icon_set.is_reversed);
    let icon_only = icons.check("Show Icon Only", !icon_set.show_value);
    icons.note("Each icon is shown when the value is at least its limit, the last one first:");
    type IconLimits = Vec<(Limit, Ref<ComboBox>)>;
    let limits: Rc<RefCell<IconLimits>> = Rc::default();
    let rows = icons.part();
    icons.add(rows.panel().clone());
    let fill = {
        let (limits, rows) = (Rc::clone(&limits), rows.clone());
        move |set: &IconSet| {
            rows.panel().children().clear();
            let made = set.thresholds.iter().enumerate().skip(1).map(|(index, (at, is_equal))| {
                let limit = Limit::new(&rows, &format!("Icon {}", index + 1), at, place, false);
                let equal = ComboBox::new();
                set_choices(&equal, &[">=", ">"], usize::from(!is_equal));
                let line = parent_row(&limit.kind);
                if let Some(line) = line.cast::<ferroui_controls::StackPanel>() {
                    line.children().insert(1, equal.clone());
                }
                (limit, equal)
            });
            let made: Vec<_> = made.collect();
            *limits.borrow_mut() = made;
        }
    };
    fill(&icon_set);
    let weak = set.downgrade();
    set.selection_changed(move |_, _| {
        if let Some(kind) = weak.upgrade().and_then(|set| picked(&set, &ICONS)) {
            fill(&usual_icons(kind));
        }
    });
    form.add(icons.panel().clone());

    let panels = [colors.panel().clone(), bars.panel().clone(), icons.panel().clone(), scale[1].2.panel().clone()];
    let show = move |style: usize| {
        panels[0].set_is_visible(style < 2);
        panels[1].set_is_visible(style == 2);
        panels[2].set_is_visible(style == 3);
        panels[3].set_is_visible(style == 1);
    };
    show(style);
    let weak = choice.downgrade();
    choice.selection_changed(move |_, _| {
        if let Some(choice) = weak.upgrade() {
            show(index_of(&choice));
        }
    });
    let custom = icon_set.custom.clone();
    let old_set = icon_set.kind;
    let read = move || -> Result<ConditionKind, EditError> {
        let style = index_of(&choice);
        Ok(match style {
            0 | 1 => {
                let used = scale.iter().enumerate().filter(|(index, _)| style == 1 || *index != 1);
                let stops: Result<Vec<_>, EditError> =
                    used.map(|(_, (limit, color, _))| Ok((limit.read(place)?, color_of(color)))).collect();
                let automatic = |at: &Threshold| matches!(at, Threshold::AutomaticMinimum | Threshold::AutomaticMaximum);
                let mut stops = stops?;
                // Scales know no automatic ends.
                let last = stops.len() - 1;
                for (index, (at, _)) in stops.iter_mut().enumerate().filter(|(_, (at, _))| automatic(at)) {
                    *at = if index == last { Threshold::Maximum } else { Threshold::Minimum };
                }
                ConditionKind::ColorScale(stops)
            }
            2 => {
                let color = color_of(&bar_color);
                ConditionKind::DataBar(Box::new(DataBar {
                    minimum: bar_low.read(place)?,
                    maximum: bar_high.read(place)?,
                    color,
                    border_color: is_on(&border).then_some(color),
                    negative_color: Some(color_of(&negative)),
                    negative_border_color: is_on(&border).then(|| color_of(&negative)),
                    is_gradient: index_of(&gradient) == 1,
                    show_value: !is_on(&bar_only),
                    direction: picked(&direction, &directions).unwrap_or_default(),
                    ..bar.clone()
                }))
            }
            _ => {
                let kind = picked(&set, &ICONS).unwrap_or(IconSetKind::ThreeTrafficLights1);
                let mut thresholds = vec![(Threshold::Percent(0.0), true)];
                for (limit, equal) in &*limits.borrow() {
                    thresholds.push((limit.read(place)?, index_of(equal) == 0));
                }
                ConditionKind::IconSet(Box::new(IconSet {
                    kind,
                    thresholds,
                    show_value: !is_on(&icon_only),
                    is_reversed: is_on(&reverse),
                    custom: custom.clone().filter(|_| kind == old_set),
                }))
            }
        })
    };
    (form, Rc::new(read))
}

/// A set of icons with the same share of the values for each of them.
pub(crate) fn usual_icons(kind: IconSetKind) -> IconSet {
    let count = kind.icon_count();
    let thresholds = (0..count).map(|index| (Threshold::Percent((index as f64 * 100.0 / count as f64).round()), true));
    IconSet { kind, thresholds: thresholds.collect(), show_value: true, is_reversed: false, custom: None }
}

/// The page for values, texts, dates, blanks and errors.
fn contents_page(kind: &ConditionKind, place: Place) -> (Form, Read) {
    let form = Form::new();
    let now = match kind {
        ConditionKind::Text { .. } => 1,
        ConditionKind::TimePeriod(_) => 2,
        ConditionKind::Blanks { is_negated } => 3 + usize::from(*is_negated),
        ConditionKind::Errors { is_negated } => 5 + usize::from(*is_negated),
        _ => 0,
    };
    let what = form.choice("Cells with", &CONTAINS[..7], now);
    let value = form.part();
    let (operator, first, second) = match kind {
        ConditionKind::Value { operator, first, second } => {
            let text = |operand: &ferroui_spreadsheet_core::Expression| operand_text(operand, place.origin, place.active);
            (*operator, text(first), second.as_ref().map(|second| text(second)).unwrap_or_default())
        }
        _ => Default::default(),
    };
    let operator = pick(&value, "Value is", &OPERATORS, operator);
    let first = value.range("Value", &first);
    let second = value.range("and", &second);
    form.add(value.panel().clone());
    let text_form = form.part();
    let (condition, text) = match kind {
        ConditionKind::Text { condition, text, .. } => (*condition, text.to_string()),
        _ => (TextCondition::Contains, String::new()),
    };
    let condition = pick(&text_form, "Text is", &TEXTS, condition);
    let text = text_form.text("Text", &text);
    form.add(text_form.panel().clone());
    let dates = form.part();
    let period = if let ConditionKind::TimePeriod(period) = kind { *period } else { TimePeriod::Yesterday };
    let period = pick(&dates, "Date is", &PERIODS, period);
    form.add(dates.panel().clone());
    let show = {
        let panels = [value.panel().clone(), text_form.panel().clone(), dates.panel().clone()];
        let and = parent_row(&second);
        let (what, operator) = (what.downgrade(), operator.downgrade());
        move || {
            let (Some(what), Some(operator)) = (what.upgrade(), operator.upgrade()) else {
                return;
            };
            for (index, panel) in panels.iter().enumerate() {
                panel.set_is_visible(index == index_of(&what));
            }
            and.set_is_visible(picked(&operator, &OPERATORS).is_some_and(has_second));
        }
    };
    show();
    let show = Rc::new(show);
    for choice in [&what, &operator] {
        let show = Rc::clone(&show);
        choice.selection_changed(move |_, _| show());
    }
    let read = move || -> Result<ConditionKind, EditError> {
        Ok(match index_of(&what) {
            0 => {
                let operator = picked(&operator, &OPERATORS).unwrap_or_default();
                let operand = |input: &TextBox| operand_at(&text_of(input), place.active, place.origin, place.dates);
                let second = if has_second(operator) { Some(operand(&second)?) } else { None };
                ConditionKind::Value { operator, first: operand(&first)?, second }
            }
            1 => {
                let text = text_of(&text);
                if text.is_empty() {
                    return Err(EditError::NoData);
                }
                ConditionKind::Text {
                    condition: picked(&condition, &TEXTS).unwrap_or(TextCondition::Contains),
                    text: text.into(),
                    formula: None,
                }
            }
            2 => ConditionKind::TimePeriod(picked(&period, &PERIODS).unwrap_or(TimePeriod::Today)),
            index @ (3 | 4) => ConditionKind::Blanks { is_negated: index == 4 },
            index => ConditionKind::Errors { is_negated: index == 6 },
        })
    };
    (form, Rc::new(read))
}

/// The look of cells that a menu of the ribbon offers first.
pub(crate) fn usual_look() -> StyleChange {
    StyleChange {
        font_color: Some(Color::rgb(0x9C_00_06)),
        fill: Some(Fill::solid(Color::rgb(0xFF_C7_CE))),
        ..StyleChange::default()
    }
}

/// What a rule does, for the list of rules.
fn describe(rule: &ConditionalFormat, active: CellRef) -> String {
    let origin = rule.origin();
    let named = |known: &[(&str, TextCondition)], value: TextCondition| {
        known.iter().find(|(_, known)| *known == value).map_or("", |(name, _)| *name).to_owned()
    };
    match &rule.kind {
        ConditionKind::ColorScale(stops) => {
            if stops.len() > 2 {
                "Graded Color Scale (3 colors)".to_owned()
            } else {
                "Graded Color Scale".to_owned()
            }
        }
        ConditionKind::DataBar(_) => "Data Bar".to_owned(),
        ConditionKind::IconSet(set) => {
            format!("Icon Set: {}", ICONS.iter().find(|(_, kind)| *kind == set.kind).map_or("", |(name, _)| *name))
        }
        ConditionKind::Value { operator, first, second } => {
            let name = OPERATORS.iter().find(|(_, known)| known == operator).map_or("", |(name, _)| *name);
            let second =
                second.as_ref().map(|second| format!(" and {}", operand_text(second, origin, active))).unwrap_or_default();
            format!("Cell Value {name} {}{second}", operand_text(first, origin, active))
        }
        ConditionKind::Formula(formula) => {
            format!("Formula: ={}", formula_text(formula, origin, active))
        }
        ConditionKind::Top { rank, is_percent, is_bottom } => {
            format!("{} {rank}{}", if *is_bottom { "Bottom" } else { "Top" }, if *is_percent { "%" } else { "" })
        }
        ConditionKind::Average { is_below, includes_equal, deviations } => {
            let found = AVERAGES.iter().find(|(_, known)| *known == (*is_below, *includes_equal, *deviations));
            format!("{} average", found.map_or(if *is_below { "below" } else { "above" }, |(name, _)| *name))
        }
        ConditionKind::Duplicates => "Duplicate Values".to_owned(),
        ConditionKind::Uniques => "Unique Values".to_owned(),
        ConditionKind::Text { condition, text, .. } => format!("Cell Value {} \"{text}\"", named(&TEXTS, *condition)),
        ConditionKind::Blanks { is_negated } => {
            if *is_negated { "Cell does not contain a blank value" } else { "Cell contains a blank value" }.to_owned()
        }
        ConditionKind::Errors { is_negated } => {
            if *is_negated { "Cell does not contain an error" } else { "Cell contains an error" }.to_owned()
        }
        ConditionKind::TimePeriod(period) => {
            format!("Date: {}", PERIODS.iter().find(|(_, known)| known == period).map_or("", |(name, _)| *name))
        }
    }
}

impl SpreadsheetEditor {
    /// Asks for a rule of a conditional format: a new one for the selected cells, or the changes of
    /// the one with a number on the worksheet.
    pub fn show_rule(&self, known: Option<usize>) -> bool {
        self.ask_rule(known, false)
    }

    /// Asks for a rule. The list of rules is opened after it when it was opened from there.
    fn ask_rule(&self, known: Option<usize>, from_list: bool) -> bool {
        let Some((session, sheet, ranges)) = self.target() else {
            return false;
        };
        let active = session.active_cell();
        let rule = known.and_then(|index| session.read_sheet(|_, sheet| sheet.conditional_formats.get(index).cloned()).flatten());
        let origin = match &rule {
            Some(rule) => rule.origin(),
            None => ConditionalFormat {
                ranges: ranges.clone(),
                kind: ConditionKind::Duplicates,
                style: StyleChange::default(),
                stop_if_true: false,
                is_pivot: false,
            }
            .origin(),
        };
        let place = Place { active, origin, dates: session.read_workbook(|workbook| workbook.dates) };
        let usual = ConditionKind::Value {
            operator: Default::default(),
            first: Arc::new(ferroui_spreadsheet_core::Expression::Missing),
            second: None,
        };
        let kind = rule.as_ref().map_or(&usual, |rule| &rule.kind);

        let form = self.picking_form();
        let now = if rule.is_some() { type_of(kind) } else { 1 };
        let types = form.choice("Rule type", &TYPES, now);
        let (scale, read_scale) = scale_page(&session, kind, place);
        let contents = form.part();
        // A new rule starts with empty inputs.
        let (contents_form, read_contents) = contents_page(if rule.is_some() { kind } else { &ConditionKind::Duplicates }, place);
        contents.add(contents_form.panel().clone());
        let top = form.part();
        let (rank, is_percent, is_bottom) = match kind {
            ConditionKind::Top { rank, is_percent, is_bottom } => (*rank, *is_percent, *is_bottom),
            _ => (10, false, false),
        };
        let side = top.choice("Rank", &["Top", "Bottom"], usize::from(is_bottom));
        let rank = top.number("Number", Number::COUNT.from(1.0, 1_000.0), f64::from(rank));
        let percent = top.check("% of the selected range", is_percent);
        let average_form = form.part();
        let average = match kind {
            ConditionKind::Average { is_below, includes_equal, deviations } => (*is_below, *includes_equal, *deviations),
            _ => AVERAGES[0].1,
        };
        let average = pick(&average_form, "Values that are", &AVERAGES, average);
        average_form.note("the average for the selected range");
        let unique_form = form.part();
        let unique = unique_form.choice("Format all", &["duplicate", "unique"], usize::from(*kind == ConditionKind::Uniques));
        let formula_form = form.part();
        let text = match kind {
            ConditionKind::Formula(formula) => {
                format!("={}", formula_text(formula, origin, active))
            }
            _ => String::new(),
        };
        let formula = formula_form.range("True for", &text);
        let pages = [&scale, &contents, &top, &average_form, &unique_form, &formula_form].map(|page| page.panel().clone());
        pages.iter().for_each(|page| form.add(page.clone()));

        // The look of the cells for which the rule is true.
        let style = Rc::new(RefCell::new(rule.as_ref().map_or_else(usual_look, |rule| rule.style.clone())));
        let looks = form.part();
        let sample = ferroui_controls::TextBlock::new();
        sample.set_text(Some("AaBbCcYyZz"));
        sample.set_horizontal_alignment(ferroui_base::layout::HorizontalAlignment::Center);
        let frame = ferroui_controls::Border::new();
        frame.set_padding(ferroui_base::Thickness::uniform(8.0));
        frame.set_child(Some(sample.clone().into_ref()));
        let paint = {
            let (session, style, frame, sample) =
                (Rc::downgrade(&session), Rc::clone(&style), frame.downgrade(), sample.downgrade());
            move || {
                let (Some(session), Some(frame), Some(sample)) = (session.upgrade(), frame.upgrade(), sample.upgrade()) else {
                    return;
                };
                paint_sample(&session, &style.borrow(), &frame, &sample);
            }
        };
        paint();
        let paint = Rc::new(paint);
        looks.row("Preview", frame);
        let weak = self.to_ref().downgrade();
        let (chosen_style, painting) = (Rc::clone(&style), Rc::clone(&paint));
        let change = crate::forms::button("Format…", move || {
            if let Some(this) = weak.upgrade() {
                this.show_rule_style(&chosen_style, &painting);
            }
        });
        looks.add(change);
        form.add(looks.panel().clone());
        let stop = check_box("Stop if true", rule.as_ref().is_some_and(|rule| rule.stop_if_true));
        form.add(stop.clone());

        let panel = looks.panel().clone();
        let show = move |now: usize| {
            for (index, page) in pages.iter().enumerate() {
                page.set_is_visible(index == now);
            }
            // Scales, bars and icons are their own looks.
            panel.set_is_visible(now != 0);
        };
        show(now);
        let weak = types.downgrade();
        types.selection_changed(move |_, _| {
            if let Some(types) = weak.upgrade() {
                show(index_of(&types));
            }
        });

        let read = move || -> Result<ConditionKind, EditError> {
            Ok(match index_of(&types) {
                0 => read_scale()?,
                1 => read_contents()?,
                2 => ConditionKind::Top {
                    rank: value_of(&rank, 10.0).clamp(1.0, 1_000.0) as u32,
                    is_percent: is_on(&percent),
                    is_bottom: index_of(&side) == 1,
                },
                3 => {
                    let (is_below, includes_equal, deviations) = picked(&average, &AVERAGES).unwrap_or(AVERAGES[0].1);
                    ConditionKind::Average { is_below, includes_equal, deviations }
                }
                4 => {
                    if index_of(&unique) == 1 {
                        ConditionKind::Uniques
                    } else {
                        ConditionKind::Duplicates
                    }
                }
                _ => {
                    let text = text_of(&formula);
                    if text.trim().is_empty() {
                        return Err(EditError::NoData);
                    }
                    ConditionKind::Formula(formula_at(&text, active, origin)?)
                }
            })
        };
        let title = if rule.is_some() { "Edit Formatting Rule" } else { "New Formatting Rule" };
        let question = Question::new(title, form).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let kind = match read() {
                Ok(kind) => kind,
                Err(EditError::NoData) => {
                    session.tell("You must enter a value.");
                    return false;
                }
                Err(error) => {
                    session.report(&error);
                    return false;
                }
            };
            let style = if type_of(&kind) == 0 { StyleChange::default() } else { style.borrow().clone() };
            let new = ConditionalFormat {
                ranges: rule.as_ref().map_or_else(|| ranges.clone(), |rule| rule.ranges.clone()),
                kind,
                style,
                stop_if_true: is_on(&stop),
                is_pivot: rule.as_ref().is_some_and(|rule| rule.is_pivot),
            };
            let done = session.edit("Conditional Formatting", None, |workbook| match known {
                Some(index) => {
                    let mut all = workbook.sheet(sheet).ok_or(EditError::NoData)?.conditional_formats.to_vec();
                    *all.get_mut(index).ok_or(EditError::NoData)? = new;
                    workbook.set_conditional_formats(sheet, all)
                }
                None => workbook.add_conditional_format(sheet, new),
            });
            if done.is_some() && from_list {
                this.show_rules_at(known.unwrap_or(0));
            }
            done.is_some()
        });
        let back: super::Accept = Rc::new(move |this: &Self| {
            this.show_rules_at(known.unwrap_or(0));
            true
        });
        self.ask(Question { cancelled: from_list.then_some(back), ..question })
    }

    /// Asks for the look of a rule. The dialog for the rule stays open below it.
    fn show_rule_style(&self, style: &Rc<RefCell<StyleChange>>, changed: &Rc<impl Fn() + 'static>) {
        let Some(session) = self.session() else {
            return;
        };
        let now = style.borrow().clone();
        let mut base = CellStyle::default();
        now.apply(&mut base);
        let lines = [now.left, now.right, now.top, now.bottom, None, None, None, None].map(|line| Some(line.unwrap_or_default()));
        let value = CellValue::Number(1_234.5);
        let style_form = StyleForm::new(&session, &base, &value, RangeRef::cell(CellRef::new(0, 0)), lines, true);
        let form = Form::new();
        let parts: Vec<(&str, &Form)> = style_form.parts.iter().map(|(name, form)| (*name, form)).collect();
        form.tabs(&parts).set_selected_index(1);
        let (style, changed) = (Rc::clone(style), Rc::clone(changed));
        let cleared = (Rc::clone(&style), Rc::clone(&changed));
        let question = Question::new("Format Cells", form)
            .answer("OK", move |_| {
                let new = style_form.change().or(&style.borrow());
                // A line that was taken away is no change of the cells.
                let line = |line: Option<Border>| line.filter(|line| line.style != BorderStyle::None);
                let new = StyleChange {
                    left: line(new.left),
                    right: line(new.right),
                    top: line(new.top),
                    bottom: line(new.bottom),
                    ..new
                };
                *style.borrow_mut() = new;
                changed();
                true
            })
            .answer("Clear", move |_| {
                *cleared.0.borrow_mut() = StyleChange::default();
                (cleared.1)();
                true
            });
        self.ask_above(question);
    }

    /// Lists the rules of the worksheet, in the order in which they count.
    pub fn show_rules(&self) -> bool {
        self.show_rules_at(0)
    }

    fn show_rules_at(&self, now: usize) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let sheet = session.active_sheet();
        let active = session.active_cell();
        let rules = session.read_sheet(|_, sheet| sheet.conditional_formats.to_vec()).unwrap_or_default();
        let form = Form::new();
        let names: Vec<String> = rules
            .iter()
            .map(|rule| {
                let ranges: Vec<String> = rule.ranges.iter().map(ToString::to_string).collect();
                format!("{}    {}", describe(rule, active), ranges.join(","))
            })
            .collect();
        form.note(if names.is_empty() {
            "This sheet has no conditional formats."
        } else {
            "Rules, in the order in which they are applied:"
        });
        let list = form.list(&names, (!names.is_empty()).then_some(now.min(names.len().saturating_sub(1))), 240.0);
        list.set_min_width(460.0);
        type Run = Rc<dyn Fn(&SpreadsheetEditor, Option<usize>)>;
        let with = |run: Run| {
            let (weak, list) = (self.to_ref().downgrade(), list.downgrade());
            move || {
                if let (Some(this), Some(list)) = (weak.upgrade(), list.upgrade()) {
                    run(&this, chosen(&list));
                }
            }
        };
        let change = |name: &'static str, run: fn(&mut Vec<ConditionalFormat>, usize) -> usize| {
            with(Rc::new(move |this: &Self, index| {
                let (Some(session), Some(index)) = (this.session(), index) else {
                    return;
                };
                let mut next = index;
                session.edit(name, None, |workbook| {
                    let mut all = workbook.sheet(sheet).ok_or(EditError::NoData)?.conditional_formats.to_vec();
                    next = run(&mut all, index);
                    workbook.set_conditional_formats(sheet, all)
                });
                this.show_rules_at(next);
            }))
        };
        let new = crate::forms::button(
            "New Rule…",
            with(Rc::new(|this: &Self, _| {
                this.ask_rule(None, true);
            })),
        );
        let edit = crate::forms::button(
            "Edit Rule…",
            with(Rc::new(|this: &Self, index| {
                if index.is_some() {
                    this.ask_rule(index, true);
                }
            })),
        );
        let remove = crate::forms::button(
            "Delete Rule",
            change("Delete Rule", |all, index| {
                if index < all.len() {
                    all.remove(index);
                }
                index.saturating_sub(1)
            }),
        );
        let up = crate::forms::button(
            "▲",
            change("Move Rule", |all, index| {
                if index == 0 || index >= all.len() {
                    return index;
                }
                all.swap(index, index - 1);
                index - 1
            }),
        );
        let down = crate::forms::button(
            "▼",
            change("Move Rule", |all, index| {
                if index + 1 >= all.len() {
                    return index;
                }
                all.swap(index, index + 1);
                index + 1
            }),
        );
        let is_read_only = self.is_read_only();
        for button in [&new, &edit, &remove, &up, &down] {
            button.set_is_enabled(!is_read_only);
        }
        form.line(vec![new.into_ref(), edit.into_ref(), remove.into_ref(), up.into_ref(), down.into_ref()]);
        self.ask(Question { cancel: "Close", ..Question::new("Conditional Formatting Rules Manager", form).first(&list) })
    }
}

/// Shows a look on a text.
fn paint_sample(
    session: &SpreadsheetSession,
    style: &StyleChange,
    frame: &ferroui_controls::Border,
    sample: &ferroui_controls::TextBlock,
) {
    use ferroui_base::media::{FontStyle, FontWeight, TextDecorations};
    let resolve = |color: Color| session.read_workbook(|workbook| workbook.palette.resolve(color));
    let fill = match &style.fill {
        Some(Fill::Pattern { foreground, pattern, .. }) if *pattern != ferroui_spreadsheet_core::style::PatternType::None => {
            resolve(*foreground)
        }
        Some(Fill::Gradient(gradient)) => gradient.stops.first().and_then(|(_, color)| resolve(*color)),
        _ => None,
    };
    frame.set_background(Some(crate::util::brush(fill.unwrap_or(0xFFFF_FFFF))));
    sample.set_foreground(Some(crate::util::brush(style.font_color.and_then(resolve).unwrap_or(0xFF00_0000))));
    sample.set_font_weight(if style.bold == Some(true) { FontWeight::Bold } else { FontWeight::Normal });
    sample.set_font_style(if style.italic == Some(true) { FontStyle::Italic } else { FontStyle::Normal });
    sample.set_text_decorations(match (style.strikethrough, style.underline) {
        (Some(true), _) => Some(TextDecorations::strikethrough()),
        (_, Some(underline)) if underline != ferroui_spreadsheet_core::style::Underline::None => {
            Some(TextDecorations::underline())
        }
        _ => None,
    });
    let line = [style.left, style.top, style.right, style.bottom].into_iter().flatten().find(|line| !line.is_none());
    frame.set_border_thickness(ferroui_base::Thickness::uniform(if line.is_some() { 1.0 } else { 0.0 }));
    frame.set_border_brush(line.map(|line| crate::util::brush(resolve(line.color).unwrap_or(0xFF00_0000))));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_say_what_they_do() {
        let of = |kind: ConditionKind| {
            let rule = ConditionalFormat {
                ranges: vec!["B2:B9".parse().unwrap()],
                kind,
                style: usual_look(),
                stop_if_true: false,
                is_pivot: false,
            };
            describe(&rule, CellRef::new(2, 1))
        };
        let formula = Arc::new(ferroui_spreadsheet_core::parse_formula("A2>$A$1").unwrap());
        assert_eq!(of(ConditionKind::Formula(formula)), "Formula: =A3>$A$1");
        assert_eq!(of(ConditionKind::Top { rank: 5, is_percent: true, is_bottom: true }), "Bottom 5%");
        assert_eq!(
            of(ConditionKind::Average { is_below: false, includes_equal: false, deviations: Some(2) }),
            "2 std dev above average"
        );
        let number = |number: f64| Arc::new(ferroui_spreadsheet_core::Expression::Number(number));
        let between = ConditionKind::Value { operator: Default::default(), first: number(1.0), second: Some(number(2.5)) };
        assert_eq!(of(between), "Cell Value between 1 and 2.5");
    }

    #[test]
    fn icons_share_the_values() {
        let limits = |kind| usual_icons(kind).thresholds.iter().map(|(at, _)| at.clone()).collect::<Vec<_>>();
        assert_eq!(limits(IconSetKind::ThreeFlags), [0.0, 33.0, 67.0].map(Threshold::Percent));
        assert_eq!(limits(IconSetKind::FiveBoxes).len(), 5);
    }
}
