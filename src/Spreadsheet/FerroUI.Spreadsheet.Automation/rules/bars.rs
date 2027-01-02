//! Color scales, data bars and sets of icons.

use super::conditions::{icon_set, Of, Rule};
use super::icons::{icon_of_number, number_of_icon, IconSet};
use super::{formula_argument, formula_value, FormatColor};
use crate::excel::failed;
use crate::{listed, place_of, Excel};
use ferroui_spreadsheet_core::conditional::{self, BarAxis, BarDirection, ConditionKind, DataBar, Threshold};
use ferroui_spreadsheet_core::{Color, Expression};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};

/// A value that a rule begins or ends at.
#[derive(Clone, Copy)]
enum At {
    Scale(usize),
    Minimum,
    Maximum,
    Icon(usize),
}

/// `ColorScaleCriterion`, `ConditionValue` and `IconCriterion`
struct Criterion {
    of: Of,
    at: At,
}

impl HostObject for Criterion {
    fn class(&self) -> (&'static str, &'static str) {
        let name = match self.at {
            At::Scale(_) => "ColorScaleCriterion",
            At::Minimum | At::Maximum => "ConditionValue",
            At::Icon(_) => "IconCriterion",
        };
        ("Excel", name)
    }
}

/// `ColorScaleCriteria` and `IconCriteria`
struct Criteria {
    of: Of,
    is_scale: bool,
}

impl HostObject for Criteria {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", if self.is_scale { "ColorScaleCriteria" } else { "IconCriteria" })
    }
}

/// `DataBarBorder`
struct BarBorder(Of);

impl HostObject for BarBorder {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "DataBarBorder")
    }
}

/// `NegativeBarFormat`
struct NegativeBar(Of);

impl HostObject for NegativeBar {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "NegativeBarFormat")
    }
}

fn threshold(kind: &mut ConditionKind, at: At) -> Option<&mut Threshold> {
    match (kind, at) {
        (ConditionKind::ColorScale(stops), At::Scale(at)) => stops.get_mut(at).map(|stop| &mut stop.0),
        (ConditionKind::DataBar(bar), At::Minimum) => Some(&mut bar.minimum),
        (ConditionKind::DataBar(bar), At::Maximum) => Some(&mut bar.maximum),
        (ConditionKind::IconSet(icons), At::Icon(at)) => icons.thresholds.get_mut(at).map(|stop| &mut stop.0),
        _ => None,
    }
}

/// `XlConditionValueTypes`
const fn type_of(threshold: &Threshold) -> i32 {
    match threshold {
        Threshold::Number(_) => 0,
        Threshold::Minimum => 1,
        Threshold::Maximum => 2,
        Threshold::Percent(_) => 3,
        Threshold::Formula(_) => 4,
        Threshold::Percentile(_) => 5,
        Threshold::AutomaticMinimum => 6,
        Threshold::AutomaticMaximum => 7,
    }
}

impl Criterion {
    fn read(&self) -> Outcome<Threshold> {
        let found = self.of.0.read(|rule| threshold(&mut rule.kind.clone(), self.at).cloned())?;
        found.ok_or_else(|| Fault::error(424))
    }

    fn write(&self, new: Threshold) -> Outcome<()> {
        self.of.0.change(|rule| {
            if let Some(own) = threshold(&mut rule.kind, self.at) {
                *own = new;
            }
        })
    }

    fn excel(&self) -> &Excel {
        &self.of.0.range.excel
    }

    fn value(&self) -> Outcome {
        Ok(match self.read()? {
            Threshold::Number(number) | Threshold::Percent(number) | Threshold::Percentile(number) => Value::Double(number),
            Threshold::Formula(formula) => formula_value(self.excel(), &formula, self.of.0.read(|rule| rule.origin())?)?,
            _ => Value::Empty,
        })
    }

    /// A threshold of a type, with the value of an argument where it has one.
    fn threshold(&self, call: &mut Call<'_>, number: i32, value: Option<usize>) -> Outcome<Threshold> {
        let formula = match value {
            Some(at) if call.has(at) => {
                let origin = self.of.0.read(|rule| rule.origin())?;
                Some(formula_argument(call, at, self.excel(), origin)?)
            }
            _ => match self.read()? {
                Threshold::Number(old) | Threshold::Percent(old) | Threshold::Percentile(old) => {
                    Some(Expression::Number(old).into())
                }
                Threshold::Formula(old) => Some(old),
                _ => None,
            },
        };
        // A formula gives a number where its type asks for one.
        let of = |own: fn(f64) -> Threshold| match &formula {
            Some(formula) => match &**formula {
                Expression::Number(number) => own(*number),
                _ => Threshold::Formula(formula.clone()),
            },
            None => own(0.0),
        };
        Ok(match number {
            0 => of(Threshold::Number),
            1 => Threshold::Minimum,
            2 => Threshold::Maximum,
            3 => of(Threshold::Percent),
            4 => Threshold::Formula(formula.unwrap_or_else(|| Expression::Number(0.0).into())),
            5 => of(Threshold::Percentile),
            6 => Threshold::AutomaticMinimum,
            7 => Threshold::AutomaticMaximum,
            _ => return Err(Fault::argument()),
        })
    }
}

fn color(of: &Of, read: fn(&ConditionKind) -> Option<Color>, write: impl Fn(&mut ConditionKind, Color) + 'static) -> Value {
    let (range, own, other) = (&of.0.range, of.clone(), of.clone());
    Object::new(FormatColor {
        excel: range.excel.clone(),
        book: range.book.clone(),
        read: Box::new(move || Ok(own.0.read(|rule| read(&rule.kind))?.unwrap_or(Color::Automatic))),
        write: Box::new(move |color| other.0.change(|rule| write(&mut rule.kind, color))),
    })
    .into()
}

fn bar(kind: &ConditionKind) -> Option<&DataBar> {
    match kind {
        ConditionKind::DataBar(bar) => Some(bar),
        _ => None,
    }
}

/// A color of a data bar.
fn bar_color(of: &Of, read: fn(&ConditionKind) -> Option<Color>, write: fn(&mut DataBar, Color)) -> Value {
    color(of, read, move |kind, color| {
        if let ConditionKind::DataBar(bar) = kind {
            write(bar, color);
        }
    })
}

fn change_bar(rule: &Rule, change: impl FnOnce(&mut DataBar)) -> Outcome<()> {
    rule.change(|rule| {
        if let ConditionKind::DataBar(bar) = &mut rule.kind {
            change(bar);
        }
    })
}

fn read_bar<T>(rule: &Rule, read: impl FnOnce(&DataBar) -> T) -> Outcome<T> {
    rule.read(|rule| bar(&rule.kind).map(read))?.ok_or_else(|| Fault::error(424))
}

fn change_icons(rule: &Rule, change: impl FnOnce(&mut conditional::IconSet)) -> Outcome<()> {
    rule.change(|rule| {
        if let ConditionKind::IconSet(icons) = &mut rule.kind {
            change(icons);
        }
    })
}

fn read_icons<T>(rule: &Rule, read: impl FnOnce(&conditional::IconSet) -> T) -> Outcome<T> {
    let found = rule.read(|rule| match &rule.kind {
        ConditionKind::IconSet(icons) => Some(read(icons)),
        _ => None,
    })?;
    found.ok_or_else(|| Fault::error(424))
}

pub(super) fn add_color_scale(class: &mut ClassBuilder<'_, Rule>) {
    class.get("ColorScaleCriteria As ColorScaleCriteria", |_, this| {
        Ok(Object::new(Criteria { of: Of::new(this), is_scale: true }).into())
    });
}

const CONTEXT: i32 = -5002;
const LEFT_TO_RIGHT: i32 = -5003;
const RIGHT_TO_LEFT: i32 = -5004;

pub(super) fn add_data_bar(class: &mut ClassBuilder<'_, Rule>) {
    fn end(this: &Rule, at: At) -> Value {
        Object::new(Criterion { of: Of::new(this), at }).into()
    }
    class
        .get("MinPoint As ConditionValue", |_, this| Ok(end(this, At::Minimum)))
        .get("MaxPoint As ConditionValue", |_, this| Ok(end(this, At::Maximum)))
        .get("BarColor As FormatColor", |_, this| {
            Ok(bar_color(&Of::new(this), |kind| bar(kind).map(|bar| bar.color), |bar, color| bar.color = color))
        })
        .get("AxisColor As FormatColor", |_, this| {
            Ok(bar_color(&Of::new(this), |kind| bar(kind)?.axis_color, |bar, color| bar.axis_color = Some(color)))
        })
        .get("BarFillType As XlDataBarFillType", |_, this| Ok(Value::Long(i32::from(read_bar(this, |bar| bar.is_gradient)?))))
        .set("BarFillType(Value As XlDataBarFillType)", |call, this| {
            let is_gradient = call.long(0)? == 1;
            change_bar(this, |bar| bar.is_gradient = is_gradient)
        })
        .get("ShowValue As Boolean", |_, this| Ok(Value::Boolean(read_bar(this, |bar| bar.show_value)?)))
        .set("ShowValue(Value As Boolean)", |call, this| {
            let is_shown = call.flag(0)?;
            change_bar(this, |bar| bar.show_value = is_shown)
        })
        .get("PercentMin As Long", |_, this| Ok(Value::Long(read_bar(this, |bar| bar.lengths.0)? as i32)))
        .set("PercentMin(Value As Long)", |call, this| {
            let least = call.long(0)?.clamp(0, 100) as u32;
            change_bar(this, |bar| bar.lengths.0 = least)
        })
        .get("PercentMax As Long", |_, this| Ok(Value::Long(read_bar(this, |bar| bar.lengths.1)? as i32)))
        .set("PercentMax(Value As Long)", |call, this| {
            let most = call.long(0)?.clamp(0, 100) as u32;
            change_bar(this, |bar| bar.lengths.1 = most)
        })
        .get("Direction As Long", |_, this| {
            Ok(Value::Long(match read_bar(this, |bar| bar.direction)? {
                BarDirection::Context => CONTEXT,
                BarDirection::LeftToRight => LEFT_TO_RIGHT,
                BarDirection::RightToLeft => RIGHT_TO_LEFT,
            }))
        })
        .set("Direction(Value As Long)", |call, this| {
            let direction = match call.long(0)? {
                CONTEXT => BarDirection::Context,
                LEFT_TO_RIGHT => BarDirection::LeftToRight,
                RIGHT_TO_LEFT => BarDirection::RightToLeft,
                _ => return Err(Fault::argument()),
            };
            change_bar(this, |bar| bar.direction = direction)
        })
        .get("AxisPosition As XlDataBarAxisPosition", |_, this| {
            Ok(Value::Long(match read_bar(this, |bar| bar.axis)? {
                BarAxis::Automatic => 0,
                BarAxis::Middle => 1,
                BarAxis::None => 2,
            }))
        })
        .set("AxisPosition(Value As XlDataBarAxisPosition)", |call, this| {
            let axis = match call.long(0)? {
                0 => BarAxis::Automatic,
                1 => BarAxis::Middle,
                2 => BarAxis::None,
                _ => return Err(Fault::argument()),
            };
            change_bar(this, |bar| bar.axis = axis)
        })
        .get("BarBorder As DataBarBorder", |_, this| Ok(Object::new(BarBorder(Of::new(this))).into()))
        .get("NegativeBarFormat As NegativeBarFormat", |_, this| Ok(Object::new(NegativeBar(Of::new(this))).into()));
}

pub(super) fn add_icon_set(class: &mut ClassBuilder<'_, Rule>) {
    class
        .get("IconCriteria As IconCriteria", |_, this| Ok(Object::new(Criteria { of: Of::new(this), is_scale: false }).into()))
        .get("IconSet As Variant", |_, this| {
            let (excel, book) = (this.range.excel.clone(), this.range.book.clone());
            Ok(Object::new(IconSet { excel, book, kind: read_icons(this, |icons| icons.kind)? }).into())
        })
        .set_object("IconSet(Value)", set_icons)
        .set("IconSet(Value)", set_icons)
        .get("ReverseOrder As Boolean", |_, this| Ok(Value::Boolean(read_icons(this, |icons| icons.is_reversed)?)))
        .set("ReverseOrder(Value As Boolean)", |call, this| {
            let is_reversed = call.flag(0)?;
            change_icons(this, |icons| icons.is_reversed = is_reversed)
        })
        .get("ShowIconOnly As Boolean", |_, this| Ok(Value::Boolean(!read_icons(this, |icons| icons.show_value)?)))
        .set("ShowIconOnly(Value As Boolean)", |call, this| {
            let only_icons = call.flag(0)?;
            change_icons(this, |icons| icons.show_value = !only_icons)
        });
}

fn set_icons(call: &mut Call<'_>, this: &Rule) -> Outcome<()> {
    let object = call.object(0)?;
    let kind = object.downcast::<IconSet>().ok_or_else(|| Fault::error(13))?.kind;
    this.change(|rule| {
        if let (ConditionKind::IconSet(old), ConditionKind::IconSet(mut new)) = (&rule.kind, icon_set(kind)) {
            (new.show_value, new.is_reversed) = (old.show_value, old.is_reversed);
            rule.kind = ConditionKind::IconSet(new);
        }
    })
}

fn add_criteria(library: &mut Library) {
    fn count(this: &Criteria) -> Outcome<usize> {
        this.of.0.read(|rule| match &rule.kind {
            ConditionKind::ColorScale(stops) => stops.len(),
            ConditionKind::IconSet(icons) => icons.thresholds.len(),
            _ => 0,
        })
    }
    fn criterion(this: &Criteria, at: usize) -> Value {
        let at = if this.is_scale { At::Scale(at) } else { At::Icon(at) };
        Object::new(Criterion { of: this.of.clone(), at }).into()
    }
    for (name, item) in
        [("ColorScaleCriteria", "Item(Index) As ColorScaleCriterion"), ("IconCriteria", "Item(Index) As IconCriterion")]
    {
        library.class::<Criteria>(name, |class| {
            class
                .get("Count As Long", |_, this| Ok(Value::Long(count(this)? as i32)))
                .get(item, |call, this| {
                    let count = count(this)?;
                    Ok(criterion(this, place_of(call, 0, count, |_| String::new())?))
                })
                .is_default()
                .items(|_, this| Ok(listed((0..count(this)?).map(|at| criterion(this, at)).collect())));
        });
    }
}

/// The type and the value of a threshold.
fn add_threshold(class: &mut ClassBuilder<'_, Criterion>) {
    class
        .get("Type As XlConditionValueTypes", |_, this| Ok(Value::Long(type_of(&this.read()?))))
        .get("Value As Variant", |_, this| this.value())
        .set("Value(Value)", |call, this| {
            let number = match type_of(&this.read()?) {
                1 | 2 | 6 | 7 => return Err(failed("Application-defined or object-defined error")),
                number => number,
            };
            let new = this.threshold(call, number, Some(0))?;
            this.write(new)
        });
}

/// The same for one of several, whose type can be set.
fn add_stop(class: &mut ClassBuilder<'_, Criterion>) {
    add_threshold(class);
    class
        .set("Type(Value As XlConditionValueTypes)", |call, this| {
            let number = call.long(0)?;
            let new = this.threshold(call, number, None)?;
            this.write(new)
        })
        .get("Index As Long", |_, this| match this.at {
            At::Scale(at) | At::Icon(at) => Ok(Value::Long(at as i32 + 1)),
            _ => Err(Fault::error(438)),
        });
}

fn add_criterions(library: &mut Library) {
    library.class::<Criterion>("ConditionValue", |class| {
        add_threshold(class);
        class.method("Modify(NewType As XlConditionValueTypes, [NewValue])", |call, this| {
            let number = call.long(0)?;
            let new = this.threshold(call, number, Some(1))?;
            this.write(new)
        });
    });
    library.class::<Criterion>("ColorScaleCriterion", |class| {
        add_stop(class);
        class.get("FormatColor As FormatColor", |_, this| {
            let At::Scale(at) = this.at else { return Err(Fault::error(438)) };
            let (own, other) = (this.of.clone(), this.of.clone());
            let range = &this.of.0.range;
            let read = move || {
                let found = own.0.read(|rule| match &rule.kind {
                    ConditionKind::ColorScale(stops) => stops.get(at).map(|stop| stop.1),
                    _ => None,
                })?;
                found.ok_or_else(|| Fault::error(424))
            };
            let write = move |color| {
                other.0.change(|rule| {
                    if let ConditionKind::ColorScale(stops) = &mut rule.kind {
                        stops[at].1 = color;
                    }
                })
            };
            let (excel, book) = (range.excel.clone(), range.book.clone());
            Ok(Object::new(FormatColor { excel, book, read: Box::new(read), write: Box::new(write) }).into())
        });
    });
    library.class::<Criterion>("IconCriterion", |class| {
        fn at(this: &Criterion) -> Outcome<usize> {
            match this.at {
                At::Icon(at) => Ok(at),
                _ => Err(Fault::error(438)),
            }
        }
        add_stop(class);
        class
            .get("Operator As Long", |_, this| {
                let at = at(this)?;
                let includes = read_icons(&this.of.0, |icons| icons.thresholds.get(at).is_none_or(|stop| stop.1))?;
                Ok(Value::Long(if includes { 7 } else { 5 }))
            })
            .set("Operator(Value As Long)", |call, this| {
                let (at, includes) = (at(this)?, call.long(0)? == 7);
                change_icons(&this.of.0, |icons| {
                    if let Some(stop) = icons.thresholds.get_mut(at) {
                        stop.1 = includes;
                    }
                })
            })
            .get("Icon As XlIcon", |_, this| {
                let at = at(this)?;
                let icon = read_icons(&this.of.0, |icons| match &icons.custom {
                    Some(custom) => custom.get(at).copied().flatten(),
                    None => Some(conditional::Icon { set: icons.kind, index: at as u8 }),
                })?;
                Ok(Value::Long(number_of_icon(icon)))
            })
            .set("Icon(Value As XlIcon)", |call, this| {
                let (at, icon) = (at(this)?, icon_of_number(call.long(0)?)?);
                change_icons(&this.of.0, |icons| {
                    let usual =
                        (0..icons.kind.icon_count()).map(|index| Some(conditional::Icon { set: icons.kind, index: index as u8 }));
                    let custom = icons.custom.get_or_insert_with(|| usual.collect());
                    if let Some(own) = custom.get_mut(at) {
                        *own = icon;
                    }
                })
            });
    });
}

pub(super) fn add(library: &mut Library) {
    add_criteria(library);
    add_criterions(library);
    library.class::<BarBorder>("DataBarBorder", |class| {
        class
            .get("Type As XlDataBarBorderType", |_, this| {
                Ok(Value::Long(i32::from(read_bar(&this.0 .0, |bar| bar.border_color.is_some())?)))
            })
            .set("Type(Value As XlDataBarBorderType)", |call, this| {
                let has_border = call.long(0)? == 1;
                change_bar(&this.0 .0, |bar| {
                    bar.border_color = has_border.then(|| bar.border_color.unwrap_or(bar.color));
                })
            })
            .get("Color As FormatColor", |_, this| {
                Ok(bar_color(&this.0, |kind| bar(kind)?.border_color, |bar, color| bar.border_color = Some(color)))
            });
    });
    library.class::<NegativeBar>("NegativeBarFormat", |class| {
        class
            .get("ColorType As Long", |_, this| {
                Ok(Value::Long(i32::from(read_bar(&this.0 .0, |bar| bar.negative_color.is_none())?)))
            })
            .set("ColorType(Value As Long)", |call, this| {
                let is_same = call.long(0)? == 1;
                change_bar(&this.0 .0, |bar| {
                    bar.negative_color = (!is_same).then(|| bar.negative_color.unwrap_or(Color::rgb(0xFF_0000)));
                })
            })
            .get("Color As FormatColor", |_, this| {
                Ok(bar_color(&this.0, |kind| bar(kind)?.negative_color, |bar, color| bar.negative_color = Some(color)))
            })
            .get("BorderColorType As Long", |_, this| {
                Ok(Value::Long(i32::from(read_bar(&this.0 .0, |bar| bar.negative_border_color.is_none())?)))
            })
            .set("BorderColorType(Value As Long)", |call, this| {
                let is_same = call.long(0)? == 1;
                change_bar(&this.0 .0, |bar| {
                    bar.negative_border_color = (!is_same).then(|| bar.negative_border_color.unwrap_or(Color::rgb(0xFF_0000)));
                })
            })
            .get("BorderColor As FormatColor", |_, this| {
                let write = |bar: &mut DataBar, color| bar.negative_border_color = Some(color);
                Ok(bar_color(&this.0, |kind| bar(kind)?.negative_border_color, write))
            });
    });
}
