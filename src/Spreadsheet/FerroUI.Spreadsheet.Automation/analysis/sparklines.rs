//! `SparklineGroups`: charts that fit into a cell.

use super::cells_of_text;
use crate::excel::failed;
use crate::format::{number_of, of_number};
use crate::range::{joined, range_argument, Range};
use crate::reference::{address_of, AddressStyle};
use crate::rules::FormatColor;
use crate::{listed, place_of};
use ferroui_spreadsheet_core::drawing::{self, EmptyCells, SparklineKind, SparklineLimit};
use ferroui_spreadsheet_core::formula::Reference;
use ferroui_spreadsheet_core::style::Color;
use ferroui_spreadsheet_core::{CellRef, RangeRef, SheetId, Workbook};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// `Range.SparklineGroups`
struct SparklineGroups(Range);

/// `SparklineGroup`: the group that the sparkline of a cell belongs to.
#[derive(Clone)]
struct SparklineGroup {
    range: Range,
    cell: Rc<Cell<CellRef>>,
}

/// `Sparkline`
struct Sparkline {
    group: SparklineGroup,
    cell: Cell<CellRef>,
}

/// `SparkPoints`, `SparkAxes`, `SparkHorizontalAxis` and `SparkVerticalAxis`
struct Part {
    group: SparklineGroup,
    class: &'static str,
}

/// `SparkColor`
struct SparkColor {
    group: SparklineGroup,
    mark: Mark,
}

/// What can have a color of its own.
#[derive(Clone, Copy)]
enum Mark {
    Negative,
    Markers,
    High,
    Low,
    First,
    Last,
    Axis,
}

impl HostObject for SparklineGroups {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "SparklineGroups")
    }
}

impl HostObject for SparklineGroup {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "SparklineGroup")
    }
}

impl HostObject for Sparkline {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Sparkline")
    }
}

impl HostObject for Part {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", self.class)
    }
}

impl HostObject for SparkColor {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "SparkColor")
    }
}

const KINDS: [(SparklineKind, i32); 3] = [(SparklineKind::Line, 1), (SparklineKind::Column, 2), (SparklineKind::WinLoss, 3)];
const EMPTY: [(EmptyCells, i32); 3] = [(EmptyCells::Gap, 1), (EmptyCells::Zero, 2), (EmptyCells::Connect, 3)];

impl Mark {
    fn parts(self, group: &mut drawing::SparklineGroup) -> (&mut bool, &mut Color) {
        match self {
            Self::Negative => (&mut group.show_negative, &mut group.negative_color),
            Self::Markers => (&mut group.show_markers, &mut group.markers_color),
            Self::High => (&mut group.show_high, &mut group.high_color),
            Self::Low => (&mut group.show_low, &mut group.low_color),
            Self::First => (&mut group.show_first, &mut group.first_color),
            Self::Last => (&mut group.show_last, &mut group.last_color),
            Self::Axis => (&mut group.show_axis, &mut group.axis_color),
        }
    }
}

impl SparklineGroups {
    /// The first cell of each group that the range has a sparkline of.
    fn cells(&self) -> Outcome<Vec<CellRef>> {
        let areas = self.0.areas()?;
        self.0.read_sheet(|_, sheet| {
            let mut known: Vec<(&Arc<drawing::SparklineGroup>, CellRef)> = Vec::new();
            for own in sheet.sparklines.iter().filter(|own| areas.iter().any(|area| area.contains(own.cell))) {
                if !known.iter().any(|(group, _)| Arc::ptr_eq(group, &own.group)) {
                    known.push((&own.group, own.cell));
                }
            }
            known.into_iter().map(|(_, cell)| cell).collect()
        })
    }

    fn group(&self, cell: CellRef) -> SparklineGroup {
        SparklineGroup { range: self.0.clone(), cell: Rc::new(Cell::new(cell)) }
    }

    fn add(&self, call: &mut Call<'_>) -> Outcome {
        let kind = of_number(&KINDS, call.long(0)?)?;
        let (from, source) = cells_of_text(&self.0, &call.string(1)?)?;
        let (target, sheet) = (self.0.only()?, self.0.sheet);
        let source = *source.first().ok_or_else(Fault::argument)?;
        let group = drawing::SparklineGroup { kind, ..Default::default() };
        self.0.excel.write(&self.0.book, |workbook| workbook.set_sparklines(sheet, target, (from, source), group))?;
        Ok(Object::new(self.group(target.start)).into())
    }

    /// Gives the sparklines of the range groups: all one, or each its own.
    fn regroup(&self, like: Option<CellRef>) -> Outcome<()> {
        let (areas, sheet) = (self.0.areas()?, self.0.sheet);
        let shared = match like {
            Some(cell) => {
                let found = self.0.read_sheet(|_, sheet| sheet.sparklines.iter().find(|own| own.cell == cell).cloned())?;
                Some(Arc::new(drawing::SparklineGroup::clone(&*found.ok_or_else(Fault::argument)?.group)))
            }
            None => None,
        };
        self.0.excel.write(&self.0.book, |workbook| {
            if let Some(sheet) = workbook.sheet_mut(sheet) {
                let all = Arc::make_mut(&mut sheet.sparklines);
                for own in all.iter_mut().filter(|own| areas.iter().any(|area| area.contains(own.cell))) {
                    own.group = match &shared {
                        Some(shared) => shared.clone(),
                        None => Arc::new(drawing::SparklineGroup::clone(&own.group)),
                    };
                }
            }
            Ok(())
        })
    }

    fn clear(&self, whole_groups: bool) -> Outcome<()> {
        let mut areas = self.0.areas()?;
        if whole_groups {
            for cell in self.cells()? {
                areas.extend(self.group(cell).cells()?.into_iter().map(RangeRef::cell));
            }
        }
        let sheet = self.0.sheet;
        self.0.excel.write(&self.0.book, |workbook| workbook.remove_sparklines(sheet, &areas))
    }
}

/// The text of some cells, with their worksheet where it is another one.
fn source_text(workbook: &Workbook, sheet: SheetId, sources: &[Reference]) -> String {
    let ranges: Vec<(SheetId, RangeRef)> = sources.iter().filter_map(|source| workbook.range_of(source, sheet)).collect();
    let Some((from, _)) = ranges.first().copied() else { return String::new() };
    let all = joined(ranges.into_iter().filter(|(own, _)| *own == from).map(|(_, range)| range).collect());
    let plain = AddressStyle { is_row_absolute: false, is_column_absolute: false, ..Default::default() };
    let prefix = match workbook.sheet(from).filter(|_| from != sheet) {
        Some(other) => {
            let formula = ferroui_openxml_charts::data::formula_of(&other.name, all[0]);
            formula.rsplit_once('!').map_or_else(String::new, |(prefix, _)| format!("{prefix}!"))
        }
        None => String::new(),
    };
    all.iter().map(|range| format!("{prefix}{}", address_of(&[*range], plain))).collect::<Vec<_>>().join(",")
}

impl SparklineGroup {
    fn read<T>(&self, read: impl FnOnce(&drawing::SparklineGroup) -> T) -> Outcome<T> {
        let cell = self.cell.get();
        let found =
            self.range.read_sheet(|_, sheet| sheet.sparklines.iter().find(|own| own.cell == cell).map(|own| read(&own.group)))?;
        found.ok_or_else(|| Fault::error(424))
    }

    fn change(&self, change: impl Fn(&mut drawing::SparklineGroup)) -> Outcome<()> {
        let (sheet, cell) = (self.range.sheet, RangeRef::cell(self.cell.get()));
        self.range.excel.write(&self.range.book, |workbook| workbook.change_sparklines(sheet, &[cell], change))
    }

    fn cells(&self) -> Outcome<Vec<CellRef>> {
        let cell = self.cell.get();
        let cells: Vec<CellRef> = self.range.read_sheet(|_, sheet| {
            let Some(own) = sheet.sparklines.iter().find(|own| own.cell == cell) else { return Vec::new() };
            let of_group = sheet.sparklines.iter().filter(|other| Arc::ptr_eq(&other.group, &own.group));
            of_group.map(|other| other.cell).collect()
        })?;
        if cells.is_empty() {
            Err(Fault::error(424))
        } else {
            Ok(cells)
        }
    }

    fn sources(&self, only: Option<CellRef>) -> Outcome<String> {
        let (cells, id) = (only.map_or_else(|| self.cells(), |cell| Ok(vec![cell]))?, self.range.sheet);
        self.range.read_sheet(|workbook, sheet| {
            let own = sheet.sparklines.iter().filter(|own| cells.contains(&own.cell));
            source_text(workbook, id, &own.filter_map(|own| own.source.clone()).collect::<Vec<_>>())
        })
    }

    fn location(&self) -> Outcome<Vec<RangeRef>> {
        Ok(joined(self.cells()?.into_iter().map(RangeRef::cell).collect()))
    }

    /// Draws the group again, somewhere else or for other data.
    fn modify(&self, location: Option<RangeRef>, source: Option<&str>) -> Outcome<()> {
        let (group, cells, old) = (self.read(drawing::SparklineGroup::clone)?, self.cells()?, self.location()?);
        let target = match location {
            Some(location) => location,
            None => old.iter().skip(1).fold(old[0], |all, range| all.union(range)),
        };
        let text = source.map_or_else(|| self.sources(None), |text| Ok(text.to_owned()))?;
        let (from, source) = cells_of_text(&self.range, &text)?;
        let source = source.iter().skip(1).fold(source[0], |all, range| all.union(range));
        let (sheet, cells) = (self.range.sheet, cells.into_iter().map(RangeRef::cell).collect::<Vec<_>>());
        self.range.excel.change(&self.range.book, |workbook| {
            workbook.remove_sparklines(sheet, &cells)?;
            workbook.set_sparklines(sheet, target, (from, source), group)
        })?;
        self.cell.set(target.start);
        Ok(())
    }

    fn color(
        &self,
        read: fn(&drawing::SparklineGroup) -> Color,
        write: impl Fn(&mut drawing::SparklineGroup, Color) + 'static,
    ) -> Value {
        let (own, other) = (self.clone(), self.clone());
        let read = move || own.read(read);
        let write = move |color| other.change(|group| write(group, color));
        Object::new(FormatColor::new(&self.range, read, write)).into()
    }

    fn mark(&self, mark: Mark) -> Value {
        Object::new(SparkColor { group: self.clone(), mark }).into()
    }

    fn part(&self, class: &'static str) -> Value {
        Object::new(Part { group: self.clone(), class }).into()
    }

    fn set_dates(&self, text: &str) -> Outcome<()> {
        let dates = if text.trim().is_empty() {
            None
        } else {
            let (from, areas) = cells_of_text(&self.range, text)?;
            self.range.read(|workbook| workbook.absolute_reference(from, areas[0]))?
        };
        self.change(|group| group.dates.clone_from(&dates))
    }
}

pub(super) fn add_to_range(class: &mut ClassBuilder<'_, Range>) {
    class.get("SparklineGroups As SparklineGroups", |_, this| Ok(Object::new(SparklineGroups(this.clone())).into()));
}

fn add_groups(library: &mut Library) {
    library.class::<SparklineGroups>("SparklineGroups", |class| {
        crate::common(class, |this| &this.0.excel, |this| Object::new(this.0.clone()));
        class
            .get("Item(Index) As SparklineGroup", |call, this| {
                let cells = this.cells()?;
                let at = place_of(call, 0, cells.len(), |_| String::new())?;
                Ok(Object::new(this.group(cells[at])).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.cells()?.len() as i32)))
            .items(|_, this| Ok(listed(this.cells()?.into_iter().map(|cell| Object::new(this.group(cell)).into()).collect())))
            .function("Add(Type As XlSparkType, SourceData As String) As SparklineGroup", |call, this| this.add(call))
            .method("Clear", |_, this| this.clear(false))
            .method("ClearGroups", |_, this| this.clear(true))
            .method("Group(Location As Range)", |call, this| {
                let like = range_argument(call, 0, &this.0.excel)?.corner()?;
                this.regroup(Some(like))
            })
            .method("Ungroup", |_, this| this.regroup(None));
    });
    library.class::<SparklineGroup>("SparklineGroup", |class| {
        crate::common(class, |this| &this.range.excel, |this| Object::new(SparklineGroups(this.range.clone())));
        class
            .get("Item(Index) As Sparkline", |call, this| {
                let cells = this.cells()?;
                let at = place_of(call, 0, cells.len(), |_| String::new())?;
                Ok(Object::new(Sparkline { group: this.clone(), cell: Cell::new(cells[at]) }).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.cells()?.len() as i32)))
            .items(|_, this| {
                let cells = this.cells()?.into_iter().map(|cell| Sparkline { group: this.clone(), cell: Cell::new(cell) });
                Ok(listed(cells.map(|own| Object::new(own).into()).collect()))
            })
            .get("Type As XlSparkType", |_, this| Ok(number_of(&KINDS, this.read(|group| group.kind)?)))
            .set("Type(Value As XlSparkType)", |call, this| {
                let kind = of_number(&KINDS, call.long(0)?)?;
                this.change(|group| group.kind = kind)
            })
            .get("LineWeight As Variant", |_, this| Ok(Value::Double(this.read(|group| group.line_weight)?)))
            .set("LineWeight(Value)", |call, this| {
                let weight = call.number(0)?;
                if !(0.0..=1584.0).contains(&weight) {
                    return Err(failed("Unable to set the LineWeight property of the SparklineGroup class"));
                }
                this.change(|group| group.line_weight = weight)
            })
            .get("DisplayBlanksAs As XlDisplayBlanksAs", |_, this| Ok(number_of(&EMPTY, this.read(|group| group.empty_cells)?)))
            .set("DisplayBlanksAs(Value As XlDisplayBlanksAs)", |call, this| {
                let empty = of_number(&EMPTY, call.long(0)?)?;
                this.change(|group| group.empty_cells = empty)
            })
            .get("DisplayHidden As Boolean", |_, this| Ok(Value::Boolean(this.read(|group| group.show_hidden_cells)?)))
            .set("DisplayHidden(Value As Boolean)", |call, this| {
                let value = call.flag(0)?;
                this.change(|group| group.show_hidden_cells = value)
            })
            .get("SeriesColor As FormatColor", |_, this| Ok(this.color(|group| group.color, |group, color| group.color = color)))
            .get("Points As SparkPoints", |_, this| Ok(this.part("SparkPoints")))
            .get("Axes As SparkAxes", |_, this| Ok(this.part("SparkAxes")))
            .get("Location As Range", |_, this| Ok(Object::new(this.range.with(this.location()?)).into()))
            .get("SourceData As String", |_, this| Ok(Value::text(this.sources(None)?)))
            .set("SourceData(Value As String)", |call, this| this.modify(None, Some(&call.string(0)?)))
            .get("PlotBy As XlSparklineRowCol", |_, _| Ok(Value::Long(0)))
            .set("PlotBy(Value As XlSparklineRowCol)", |_, _| Ok(()))
            .get("DateRange As String", |_, this| {
                let (dates, sheet) = (this.read(|group| group.dates.clone())?, this.range.sheet);
                Ok(Value::text(this.range.read(|workbook| source_text(workbook, sheet, dates.as_slice()))?))
            })
            .set("DateRange(Value As String)", |call, this| this.set_dates(&call.string(0)?))
            .method("ModifyDateRange(DateRange As String)", |call, this| this.set_dates(&call.string(0)?))
            .method("ModifySourceData(SourceData As String)", |call, this| this.modify(None, Some(&call.string(0)?)))
            .method("ModifyLocation(Location As Range)", |call, this| {
                let location = range_argument(call, 0, &this.range.excel)?.only()?;
                this.modify(Some(location), None)
            })
            .method("Modify(Location As Range, SourceData As String)", |call, this| {
                let (location, source) = (range_argument(call, 0, &this.range.excel)?.only()?, call.string(1)?);
                this.modify(Some(location), Some(&source))
            })
            .method("Delete", |_, this| {
                let (sheet, cells) = (this.range.sheet, this.location()?);
                this.range.excel.write(&this.range.book, |workbook| workbook.remove_sparklines(sheet, &cells))
            });
    });
    library.class::<Sparkline>("Sparkline", |class| {
        crate::common(class, |this| &this.group.range.excel, |this| Object::new(this.group.clone()));
        class
            .get("Location As Range", |_, this| {
                Ok(Object::new(this.group.range.with(vec![RangeRef::cell(this.cell.get())])).into())
            })
            .get("SourceData As String", |_, this| Ok(Value::text(this.group.sources(Some(this.cell.get()))?)))
            .method("ModifyLocation(Range As Range)", |call, this| {
                let new = range_argument(call, 0, &this.group.range.excel)?.corner()?;
                this.change(|own| own.cell = new)?;
                this.cell.set(new);
                Ok(())
            })
            .method("ModifySourceData(Formula As String)", |call, this| {
                let (from, areas) = cells_of_text(&this.group.range, &call.string(0)?)?;
                let source = this.group.range.read(|workbook| workbook.absolute_reference(from, areas[0]))?;
                this.change(|own| own.source.clone_from(&source))
            });
    });
}

impl Sparkline {
    fn change(&self, change: impl Fn(&mut drawing::Sparkline)) -> Outcome<()> {
        let (range, cell) = (&self.group.range, self.cell.get());
        range.excel.write(&range.book, |workbook| {
            if let Some(sheet) = workbook.sheet_mut(range.sheet) {
                Arc::make_mut(&mut sheet.sparklines).iter_mut().filter(|own| own.cell == cell).for_each(change);
            }
            Ok(())
        })
    }
}

fn add_parts(library: &mut Library) {
    fn common(class: &mut ClassBuilder<'_, Part>) {
        crate::common(class, |this| &this.group.range.excel, |this| Object::new(this.group.clone()));
    }
    library.class::<Part>("SparkPoints", |class| {
        common(class);
        class
            .get("Negative As SparkColor", |_, this| Ok(this.group.mark(Mark::Negative)))
            .get("Markers As SparkColor", |_, this| Ok(this.group.mark(Mark::Markers)))
            .get("Highpoint As SparkColor", |_, this| Ok(this.group.mark(Mark::High)))
            .get("Lowpoint As SparkColor", |_, this| Ok(this.group.mark(Mark::Low)))
            .get("Firstpoint As SparkColor", |_, this| Ok(this.group.mark(Mark::First)))
            .get("Lastpoint As SparkColor", |_, this| Ok(this.group.mark(Mark::Last)));
    });
    library.class::<Part>("SparkAxes", |class| {
        common(class);
        class
            .get("Horizontal As SparkHorizontalAxis", |_, this| Ok(this.group.part("SparkHorizontalAxis")))
            .get("Vertical As SparkVerticalAxis", |_, this| Ok(this.group.part("SparkVerticalAxis")));
    });
    library.class::<Part>("SparkHorizontalAxis", |class| {
        common(class);
        class
            .get("Axis As SparkColor", |_, this| Ok(this.group.mark(Mark::Axis)))
            .get("IsDateAxis As Boolean", |_, this| Ok(Value::Boolean(this.group.read(|group| group.dates.is_some())?)))
            .get("RightToLeftPlotOrder As Boolean", |_, this| Ok(Value::Boolean(this.group.read(|group| group.right_to_left)?)))
            .set("RightToLeftPlotOrder(Value As Boolean)", |call, this| {
                let value = call.flag(0)?;
                this.group.change(|group| group.right_to_left = value)
            });
    });
    library.class::<Part>("SparkVerticalAxis", |class| {
        common(class);
        type Limit = fn(&mut drawing::SparklineGroup) -> &mut SparklineLimit;
        fn read(this: &Part, limit: Limit) -> Outcome<SparklineLimit> {
            this.group.read(|group| *limit(&mut group.clone()))
        }
        fn kind(this: &Part, limit: Limit) -> Outcome {
            Ok(Value::Long(match read(this, limit)? {
                SparklineLimit::Group => 1,
                SparklineLimit::Individual => 2,
                SparklineLimit::Custom(_) => 3,
            }))
        }
        fn set_kind(call: &mut Call<'_>, this: &Part, limit: Limit) -> Outcome<()> {
            let new = match (call.long(0)?, read(this, limit)?) {
                (1, _) => SparklineLimit::Group,
                (2, _) => SparklineLimit::Individual,
                (3, known @ SparklineLimit::Custom(_)) => known,
                (3, _) => SparklineLimit::Custom(0.0),
                _ => return Err(Fault::argument()),
            };
            this.group.change(|group| *limit(group) = new)
        }
        fn value(this: &Part, limit: Limit) -> Outcome {
            Ok(match read(this, limit)? {
                SparklineLimit::Custom(value) => Value::Double(value),
                _ => Value::Empty,
            })
        }
        fn set_value(call: &mut Call<'_>, this: &Part, limit: Limit) -> Outcome<()> {
            let value = call.number(0)?;
            this.group.change(|group| *limit(group) = SparklineLimit::Custom(value))
        }
        class
            .get("MinScaleType As XlSparkScale", |_, this| kind(this, |group| &mut group.minimum))
            .set("MinScaleType(Value As XlSparkScale)", |call, this| set_kind(call, this, |group| &mut group.minimum))
            .get("MaxScaleType As XlSparkScale", |_, this| kind(this, |group| &mut group.maximum))
            .set("MaxScaleType(Value As XlSparkScale)", |call, this| set_kind(call, this, |group| &mut group.maximum))
            .get("CustomMinScaleValue As Variant", |_, this| value(this, |group| &mut group.minimum))
            .set("CustomMinScaleValue(Value)", |call, this| set_value(call, this, |group| &mut group.minimum))
            .get("CustomMaxScaleValue As Variant", |_, this| value(this, |group| &mut group.maximum))
            .set("CustomMaxScaleValue(Value)", |call, this| set_value(call, this, |group| &mut group.maximum));
    });
    library.class::<SparkColor>("SparkColor", |class| {
        crate::common(class, |this| &this.group.range.excel, |this| Object::new(this.group.clone()));
        class
            .get("Visible As Boolean", |_, this| {
                Ok(Value::Boolean(this.group.read(|group| *this.mark.parts(&mut group.clone()).0)?))
            })
            .set("Visible(Value As Boolean)", |call, this| {
                let value = call.flag(0)?;
                this.group.change(|group| *this.mark.parts(group).0 = value)
            })
            .get("Color As FormatColor", |_, this| {
                let (own, other, mark) = (this.group.clone(), this.group.clone(), this.mark);
                let read = move || own.read(|group| *mark.parts(&mut group.clone()).1);
                let write = move |color| other.change(|group| *mark.parts(group).1 = color);
                Ok(Object::new(FormatColor::new(&this.group.range, read, write)).into())
            });
    });
}

pub(super) fn add(library: &mut Library) {
    add_groups(library);
    add_parts(library);
}
