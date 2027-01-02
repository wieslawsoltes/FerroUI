//! `Range.FormatConditions` and the conditions that give cells a look.

use super::{formula_argument, formula_value, OPERATORS};
use crate::excel::failed;
use crate::format::{number_of, of_number, Borders, Font, Formatted, Interior, Side};
use crate::range::{range_argument, Range};
use crate::{listed, place_of, Excel};
use ferroui_spreadsheet_core::conditional::{
    ConditionKind, ConditionalFormat, IconSet, IconSetKind, TextCondition, Threshold, TimePeriod,
};
use ferroui_spreadsheet_core::{CellStyle, Color, Palette, StyleChange, Worksheet};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// `FormatConditions`: the rules of some cells.
struct FormatConditions(Range);

impl HostObject for FormatConditions {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "FormatConditions")
    }
}

/// One rule: `FormatCondition`, `ColorScale`, `Databar`, `IconSetCondition`, `Top10`, `AboveAverage`
/// or `UniqueValues`.
pub(super) struct Rule {
    pub range: Range,
    /// The rule as it was when it was used last, and its place among those of the worksheet then.
    known: Rc<RefCell<ConditionalFormat>>,
    at: Rc<Cell<usize>>,
    class: &'static str,
}

impl HostObject for Rule {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", self.class)
    }
}

/// The same rule for the objects that belong to it.
#[derive(Clone)]
pub(super) struct Of(pub Rc<Rule>);

const fn class_of(kind: &ConditionKind) -> &'static str {
    match kind {
        ConditionKind::ColorScale(_) => "ColorScale",
        ConditionKind::DataBar(_) => "Databar",
        ConditionKind::IconSet(_) => "IconSetCondition",
        ConditionKind::Top { .. } => "Top10",
        ConditionKind::Average { .. } => "AboveAverage",
        ConditionKind::Duplicates | ConditionKind::Uniques => "UniqueValues",
        _ => "FormatCondition",
    }
}

const TEXTS: [(TextCondition, i32); 4] =
    [(TextCondition::Contains, 0), (TextCondition::NotContains, 1), (TextCondition::BeginsWith, 2), (TextCondition::EndsWith, 3)];

pub(crate) const PERIODS: [(TimePeriod, i32); 10] = [
    (TimePeriod::Today, 0),
    (TimePeriod::Yesterday, 1),
    (TimePeriod::Last7Days, 2),
    (TimePeriod::ThisWeek, 3),
    (TimePeriod::LastWeek, 4),
    (TimePeriod::LastMonth, 5),
    (TimePeriod::Tomorrow, 6),
    (TimePeriod::NextWeek, 7),
    (TimePeriod::NextMonth, 8),
    (TimePeriod::ThisMonth, 9),
];

/// `XlFormatConditionType`
fn type_of(kind: &ConditionKind) -> i32 {
    match kind {
        ConditionKind::Value { .. } => 1,
        ConditionKind::Formula(_) => 2,
        ConditionKind::ColorScale(_) => 3,
        ConditionKind::DataBar(_) => 4,
        ConditionKind::Top { .. } => 5,
        ConditionKind::IconSet(_) => 6,
        ConditionKind::Duplicates | ConditionKind::Uniques => 8,
        ConditionKind::Text { .. } => 9,
        ConditionKind::Blanks { is_negated: false } => 10,
        ConditionKind::TimePeriod(_) => 11,
        ConditionKind::Average { .. } => 12,
        ConditionKind::Blanks { .. } => 13,
        ConditionKind::Errors { is_negated: false } => 16,
        ConditionKind::Errors { .. } => 17,
    }
}

impl Rule {
    fn new(range: Range, known: ConditionalFormat, at: usize) -> Self {
        let class = class_of(&known.kind);
        Self { range, known: Rc::new(RefCell::new(known)), at: Rc::new(Cell::new(at)), class }
    }

    fn same(&self) -> Self {
        Self { range: self.range.clone(), known: self.known.clone(), at: self.at.clone(), class: self.class }
    }

    /// The rule among those of its worksheet, which others may have joined since.
    fn place(&self, sheet: &Worksheet) -> Option<usize> {
        let (known, rules, at) = (self.known.borrow(), &sheet.conditional_formats, self.at.get());
        if rules.get(at) == Some(&*known) {
            return Some(at);
        }
        let same = rules.iter().position(|rule| *rule == *known);
        // Its cells can have moved, and another object can have changed it.
        let similar = || rules.get(at).is_some_and(|rule| type_of(&rule.kind) == type_of(&known.kind));
        same.or_else(|| similar().then_some(at))
    }

    pub fn read<T>(&self, read: impl FnOnce(&ConditionalFormat) -> T) -> Outcome<T> {
        let found = self.range.read_sheet(|_, sheet| {
            let at = self.place(sheet)?;
            let rule = &sheet.conditional_formats[at];
            self.at.set(at);
            Some((rule.clone(), read(rule)))
        })?;
        let (rule, value) = found.ok_or_else(|| Fault::error(424))?;
        *self.known.borrow_mut() = rule;
        Ok(value)
    }

    /// Changes the rules of the worksheet, of which this one is at a place.
    fn arrange(&self, change: impl FnOnce(&mut Vec<ConditionalFormat>, usize)) -> Outcome<()> {
        self.read(|_| ())?;
        let (at, sheet) = (self.at.get(), self.range.sheet);
        let mut rules = self.range.read_sheet(|_, sheet| sheet.conditional_formats.to_vec())?;
        change(&mut rules, at);
        self.range.excel.change(&self.range.book, |workbook| workbook.set_conditional_formats(sheet, rules))
    }

    pub fn change(&self, change: impl FnOnce(&mut ConditionalFormat)) -> Outcome<()> {
        let mut new = None;
        self.arrange(|rules, at| {
            change(&mut rules[at]);
            new = Some(rules[at].clone());
        })?;
        if let Some(new) = new {
            *self.known.borrow_mut() = new;
        }
        Ok(())
    }

    fn move_to(&self, last: bool) -> Outcome<()> {
        let mut new = 0;
        self.arrange(|rules, at| {
            let rule = rules.remove(at);
            new = if last { rules.len() } else { 0 };
            rules.insert(new, rule);
        })?;
        self.at.set(new);
        Ok(())
    }
}

/// The look that cells get.
struct RuleLook(Rule);

impl Formatted for RuleLook {
    fn excel(&self) -> &Excel {
        &self.0.range.excel
    }

    fn parent(&self) -> Object {
        Object::new(self.0.same())
    }

    fn styles(&self) -> Outcome<Vec<Arc<CellStyle>>> {
        let mut style = CellStyle::default();
        self.0.read(|rule| rule.style.apply(&mut style))?;
        Ok(vec![Arc::new(style)])
    }

    fn palette(&self) -> Outcome<Arc<Palette>> {
        self.0.range.read(|workbook| workbook.palette.clone())
    }

    fn change(&self, change: &StyleChange) -> Outcome<()> {
        self.0.change(|rule| rule.style = change.clone().or(&rule.style))
    }
}

impl FormatConditions {
    /// The rules for these cells, with their places.
    fn all(&self) -> Outcome<Vec<(usize, ConditionalFormat)>> {
        let areas = self.0.areas()?;
        let touches = |rule: &ConditionalFormat| {
            rule.ranges.iter().any(|range| areas.iter().any(|area| area.intersection(range).is_some()))
        };
        self.0.read_sheet(|_, sheet| {
            let rules = sheet.conditional_formats.iter().enumerate();
            rules.filter(|(_, rule)| touches(rule)).map(|(at, rule)| (at, rule.clone())).collect()
        })
    }

    fn rule(&self, (at, rule): (usize, ConditionalFormat)) -> Value {
        Object::new(Rule::new(self.0.clone(), rule, at)).into()
    }

    /// Adds a rule behind the others.
    fn push(&self, kind: ConditionKind) -> Outcome {
        let (ranges, sheet) = (self.0.areas()?, self.0.sheet);
        let rule = ConditionalFormat { ranges, kind, style: StyleChange::default(), stop_if_true: true, is_pivot: false };
        let mut rules = self.0.read_sheet(|_, sheet| sheet.conditional_formats.to_vec())?;
        rules.push(rule.clone());
        let at = rules.len() - 1;
        self.0.excel.change(&self.0.book, |workbook| workbook.set_conditional_formats(sheet, rules))?;
        Ok(self.rule((at, rule)))
    }

    /// The condition of the arguments `Type`, `Operator`, `Formula1`, `Formula2`, `String`,
    /// `TextOperator` and `DateOperator`.
    fn kind(&self, call: &mut Call<'_>) -> Outcome<ConditionKind> {
        kind_of(call, &self.0)
    }
}

fn kind_of(call: &mut Call<'_>, range: &Range) -> Outcome<ConditionKind> {
    let (origin, excel) = (range.corner()?, &range.excel);
    Ok(match call.long(0)? {
        1 => {
            let operator = of_number(&OPERATORS, call.long_or(1, 3)?)?;
            let first = formula_argument(call, 2, excel, origin)?;
            let second = if call.has(3) { Some(formula_argument(call, 3, excel, origin)?) } else { None };
            ConditionKind::Value { operator, first, second }
        }
        2 => ConditionKind::Formula(formula_argument(call, 2, excel, origin)?),
        3 => color_scale(3),
        4 => ConditionKind::DataBar(Box::default()),
        5 => ConditionKind::Top { rank: 10, is_percent: false, is_bottom: false },
        6 => icon_set(IconSetKind::ThreeTrafficLights1),
        8 => ConditionKind::Duplicates,
        9 => {
            let condition = of_number(&TEXTS, call.long_or(5, 0)?)?;
            ConditionKind::Text { condition, text: call.string(4)?.into(), formula: None }
        }
        10 => ConditionKind::Blanks { is_negated: false },
        11 => ConditionKind::TimePeriod(of_number(&PERIODS, call.long_or(6, 0)?)?),
        12 => ConditionKind::Average { is_below: false, includes_equal: false, deviations: None },
        13 => ConditionKind::Blanks { is_negated: true },
        16 => ConditionKind::Errors { is_negated: false },
        17 => ConditionKind::Errors { is_negated: true },
        _ => return Err(Fault::argument()),
    })
}

/// The color scales that Excel begins with.
fn color_scale(count: i32) -> ConditionKind {
    let (red, yellow, green) = (Color::rgb(0xF8_696B), Color::rgb(0xFF_EB84), Color::rgb(0x63_BE7B));
    ConditionKind::ColorScale(if count == 2 {
        vec![(Threshold::Minimum, Color::rgb(0xFF_7128)), (Threshold::Maximum, Color::rgb(0xFF_EF9C))]
    } else {
        vec![(Threshold::Minimum, red), (Threshold::Percentile(50.0), yellow), (Threshold::Maximum, green)]
    })
}

pub(super) fn icon_set(kind: IconSetKind) -> ConditionKind {
    let count = kind.icon_count();
    let thresholds = (0..count).map(|at| (Threshold::Percent((at as f64 * 100.0 / count as f64).round()), true)).collect();
    ConditionKind::IconSet(Box::new(IconSet { kind, thresholds, show_value: true, is_reversed: false, custom: None }))
}

const ADD: &str = "Add(Type As XlFormatConditionType, [Operator], [Formula1], [Formula2], [String], [TextOperator], \
                   [DateOperator], [ScopeType]) As Object";

pub(super) fn add_to_range(class: &mut ClassBuilder<'_, Range>) {
    class.get("FormatConditions As FormatConditions", |_, this| Ok(Object::new(FormatConditions(this.clone())).into()));
}

/// What all rules have.
fn add_common(class: &mut ClassBuilder<'_, Rule>) {
    crate::common(class, |this| &this.range.excel, |this| Object::new(this.range.clone()));
    class
        .get("Type As Long", |_, this| Ok(Value::Long(this.read(|rule| type_of(&rule.kind))?)))
        .get("AppliesTo As Range", |_, this| Ok(Object::new(this.range.with(this.read(|rule| rule.ranges.clone())?)).into()))
        .method("ModifyAppliesToRange(Range As Range)", |call, this| {
            let ranges = range_argument(call, 0, &this.range.excel)?.areas()?;
            this.change(|rule| rule.ranges = ranges)
        })
        .get("ScopeType As XlPivotConditionScope", |_, this| this.read(|_| Value::Long(0)))
        .get("Priority As Long", |_, this| {
            this.read(|_| ())?;
            Ok(Value::Long(this.at.get() as i32 + 1))
        })
        .set("Priority(Value As Long)", |call, this| {
            let to = usize::try_from(call.long(0)? - 1).map_err(|_| Fault::argument())?;
            let mut new = 0;
            this.arrange(|rules, at| {
                let rule = rules.remove(at);
                new = to.min(rules.len());
                rules.insert(new, rule);
            })?;
            this.at.set(new);
            Ok(())
        })
        .method("SetFirstPriority", |_, this| this.move_to(false))
        .method("SetLastPriority", |_, this| this.move_to(true))
        .method("Delete", |_, this| this.arrange(|rules, at| drop(rules.remove(at))))
        .get("StopIfTrue As Boolean", |_, this| Ok(Value::Boolean(this.read(|rule| rule.stop_if_true)?)))
        .set("StopIfTrue(Value As Boolean)", |call, this| {
            let stops = call.flag(0)?;
            this.change(|rule| rule.stop_if_true = stops)
        })
        .get("PTCondition As Boolean", |_, this| Ok(Value::Boolean(this.read(|rule| rule.is_pivot)?)));
}

/// What those have that give cells a look.
fn add_look(class: &mut ClassBuilder<'_, Rule>) {
    fn look(this: &Rule) -> Rc<dyn Formatted> {
        Rc::new(RuleLook(this.same()))
    }
    class
        .get("Font As Font", |_, this| Ok(Object::new(Font(look(this))).into()))
        .get("Interior As Interior", |_, this| Ok(Object::new(Interior(look(this))).into()))
        .get("Borders([Index As XlBordersIndex]) As Borders", |call, this| {
            let side = if call.has(0) { Some(Side::of_number(call.long(0)?)?) } else { None };
            Ok(Object::new(Borders { of: look(this), side }).into())
        })
        .get("NumberFormat As Variant", |_, this| {
            let format = this.read(|rule| rule.style.number_format.clone())?;
            Ok(format.map_or(Value::Empty, |format| Value::text(&*format)))
        })
        .set("NumberFormat(Value)", |call, this| {
            let format = call.string(0)?;
            this.change(|rule| rule.style.number_format = Some(format.into()))
        });
}

fn add_condition(class: &mut ClassBuilder<'_, Rule>) {
    add_common(class);
    add_look(class);
    class
        .get("Operator As Long", |_, this| match this.read(|rule| rule.kind.clone())? {
            ConditionKind::Value { operator, .. } => Ok(number_of(&OPERATORS, operator)),
            _ => Err(failed("Application-defined or object-defined error")),
        })
        .get("Formula1 As String", |_, this| match this.read(|rule| (rule.kind.clone(), rule.origin()))? {
            (ConditionKind::Value { first, .. } | ConditionKind::Formula(first), origin) => {
                formula_value(&this.range.excel, &first, origin)
            }
            _ => Err(failed("Application-defined or object-defined error")),
        })
        .get("Formula2 As String", |_, this| match this.read(|rule| (rule.kind.clone(), rule.origin()))? {
            (ConditionKind::Value { second: Some(second), .. }, origin) => formula_value(&this.range.excel, &second, origin),
            _ => Err(failed("Application-defined or object-defined error")),
        })
        .get("Text As String", |_, this| match this.read(|rule| rule.kind.clone())? {
            ConditionKind::Text { text, .. } => Ok(Value::text(&*text)),
            _ => Err(failed("Application-defined or object-defined error")),
        })
        .set("Text(Value As String)", |call, this| {
            let new = call.string(0)?;
            this.change(|rule| {
                if let ConditionKind::Text { text, formula, .. } = &mut rule.kind {
                    (*text, *formula) = (new.into(), None);
                }
            })
        })
        .get("TextOperator As Long", |_, this| match this.read(|rule| rule.kind.clone())? {
            ConditionKind::Text { condition, .. } => Ok(number_of(&TEXTS, condition)),
            _ => Err(failed("Application-defined or object-defined error")),
        })
        .set("TextOperator(Value As Long)", |call, this| {
            let new = of_number(&TEXTS, call.long(0)?)?;
            this.change(|rule| {
                if let ConditionKind::Text { condition, formula, .. } = &mut rule.kind {
                    (*condition, *formula) = (new, None);
                }
            })
        })
        .get("DateOperator As Long", |_, this| match this.read(|rule| rule.kind.clone())? {
            ConditionKind::TimePeriod(period) => Ok(number_of(&PERIODS, period)),
            _ => Err(failed("Application-defined or object-defined error")),
        })
        .set("DateOperator(Value As Long)", |call, this| {
            let new = of_number(&PERIODS, call.long(0)?)?;
            this.change(|rule| {
                if let ConditionKind::TimePeriod(period) = &mut rule.kind {
                    *period = new;
                }
            })
        })
        .method(
            "Modify(Type As Long, [Operator], [Formula1], [Formula2], [String], [TextOperator], [DateOperator])",
            |call, this| {
                let kind = kind_of(call, &this.range)?;
                this.change(|rule| rule.kind = kind)
            },
        );
}

fn add_ranks(library: &mut Library) {
    library.class::<Rule>("Top10", |class| {
        fn read(this: &Rule) -> Outcome<(u32, bool, bool)> {
            match this.read(|rule| rule.kind.clone())? {
                ConditionKind::Top { rank, is_percent, is_bottom } => Ok((rank, is_percent, is_bottom)),
                _ => Err(Fault::error(424)),
            }
        }
        fn write(this: &Rule, (rank, is_percent, is_bottom): (u32, bool, bool)) -> Outcome<()> {
            this.change(|rule| rule.kind = ConditionKind::Top { rank, is_percent, is_bottom })
        }
        add_common(class);
        add_look(class);
        class
            .get("Rank As Long", |_, this| Ok(Value::Long(read(this)?.0 as i32)))
            .set("Rank(Value As Long)", |call, this| {
                let rank =
                    u32::try_from(call.long(0)?).ok().filter(|rank| (1..=1000).contains(rank)).ok_or_else(Fault::argument)?;
                let (_, is_percent, is_bottom) = read(this)?;
                write(this, (rank, is_percent, is_bottom))
            })
            .get("Percent As Boolean", |_, this| Ok(Value::Boolean(read(this)?.1)))
            .set("Percent(Value As Boolean)", |call, this| {
                let (rank, _, is_bottom) = read(this)?;
                write(this, (rank, call.flag(0)?, is_bottom))
            })
            .get("TopBottom As Long", |_, this| Ok(Value::Long(i32::from(!read(this)?.2))))
            .set("TopBottom(Value As Long)", |call, this| {
                let (rank, is_percent, _) = read(this)?;
                write(this, (rank, is_percent, call.long(0)? == 0))
            });
    });
    library.class::<Rule>("AboveAverage", |class| {
        fn read(this: &Rule) -> Outcome<(bool, bool, Option<u32>)> {
            match this.read(|rule| rule.kind.clone())? {
                ConditionKind::Average { is_below, includes_equal, deviations } => Ok((is_below, includes_equal, deviations)),
                _ => Err(Fault::error(424)),
            }
        }
        add_common(class);
        add_look(class);
        class
            .get("AboveBelow As Long", |_, this| {
                let (is_below, includes_equal, deviations) = read(this)?;
                let first = if deviations.is_some() { 4 } else { i32::from(includes_equal) * 2 };
                Ok(Value::Long(first + i32::from(is_below)))
            })
            .set("AboveBelow(Value As Long)", |call, this| {
                let number = call.long(0)?;
                if !(0..=5).contains(&number) {
                    return Err(Fault::argument());
                }
                let deviations = (number >= 4).then(|| read(this).ok().and_then(|own| own.2).unwrap_or(1));
                let includes_equal = matches!(number, 2 | 3);
                this.change(|rule| {
                    rule.kind = ConditionKind::Average { is_below: number % 2 == 1, includes_equal, deviations };
                })
            })
            .get("NumStdDev As Long", |_, this| Ok(Value::Long(read(this)?.2.unwrap_or_default() as i32)))
            .set("NumStdDev(Value As Long)", |call, this| {
                let count =
                    u32::try_from(call.long(0)?).ok().filter(|count| (1..=3).contains(count)).ok_or_else(Fault::argument)?;
                let (is_below, includes_equal, _) = read(this)?;
                this.change(|rule| rule.kind = ConditionKind::Average { is_below, includes_equal, deviations: Some(count) })
            });
    });
    library.class::<Rule>("UniqueValues", |class| {
        add_common(class);
        add_look(class);
        class
            .get("DupeUnique As Long", |_, this| {
                Ok(Value::Long(i32::from(this.read(|rule| rule.kind == ConditionKind::Duplicates)?)))
            })
            .set("DupeUnique(Value As Long)", |call, this| {
                let kind = if call.long(0)? == 1 { ConditionKind::Duplicates } else { ConditionKind::Uniques };
                this.change(|rule| rule.kind = kind)
            });
    });
}

pub(super) fn add(library: &mut Library) {
    library.class::<FormatConditions>("FormatConditions", |class| {
        crate::common(class, |this| &this.0.excel, |this| Object::new(this.0.clone()));
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.all()?.len() as i32)))
            .get("Item(Index) As Object", |call, this| {
                let mut all = this.all()?;
                let at = place_of(call, 0, all.len(), |_| String::new())?;
                Ok(this.rule(all.swap_remove(at)))
            })
            .is_default()
            .items(|_, this| Ok(listed(this.all()?.into_iter().map(|rule| this.rule(rule)).collect())))
            .function(ADD, |call, this| {
                let kind = this.kind(call)?;
                this.push(kind)
            })
            .function("AddColorScale(ColorScaleType As Long) As ColorScale", |call, this| match call.long(0)? {
                count @ (2 | 3) => this.push(color_scale(count)),
                _ => Err(Fault::argument()),
            })
            .function("AddDatabar As Databar", |_, this| this.push(ConditionKind::DataBar(Box::default())))
            .function("AddIconSetCondition As IconSetCondition", |_, this| this.push(icon_set(IconSetKind::ThreeTrafficLights1)))
            .function("AddTop10 As Top10", |_, this| {
                this.push(ConditionKind::Top { rank: 10, is_percent: false, is_bottom: false })
            })
            .function("AddAboveAverage As AboveAverage", |_, this| {
                this.push(ConditionKind::Average { is_below: false, includes_equal: false, deviations: None })
            })
            .function("AddUniqueValues As UniqueValues", |_, this| this.push(ConditionKind::Uniques))
            .method("Delete", |_, this| {
                let (areas, sheet) = (this.0.areas()?, this.0.sheet);
                this.0.excel.change(&this.0.book, |workbook| workbook.clear_conditional_formats(sheet, &areas))
            });
    });
    library.class::<Rule>("FormatCondition", add_condition);
    add_ranks(library);
    library.class::<Rule>("ColorScale", |class| {
        add_common(class);
        super::bars::add_color_scale(class);
    });
    library.class::<Rule>("Databar", |class| {
        add_common(class);
        super::bars::add_data_bar(class);
    });
    library.class::<Rule>("IconSetCondition", |class| {
        add_common(class);
        super::bars::add_icon_set(class);
    });
}

impl Of {
    pub fn new(rule: &Rule) -> Self {
        Self(Rc::new(rule.same()))
    }
}
