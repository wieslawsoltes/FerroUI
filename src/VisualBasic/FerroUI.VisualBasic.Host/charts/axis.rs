//! `Axes`, `Axis`, their titles, labels and gridlines.

use super::chart::axis_of;
use super::part::{add_common, add_delete, add_font, add_orientation, add_place, add_text, this, ChartPart, PartOf};
use super::{failed, kinds, listed, unable, ChartOwner};
use ferroui_drawingml::xml::Named;
use ferroui_openxml_charts::edit::{set_value, AxisMarks, AxisScale, AxisUnit};
use ferroui_openxml_charts::model::{Axis, AxisKind, Crossing, TickLabels, DISPLAY_UNITS};
use ferroui_openxml_charts::{AxisNumbers, Part};
use ferroui_visualbasic_runtime::{CallKind, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;

/// The axes of a chart.
pub(super) struct Axes(pub Rc<dyn ChartOwner>);

impl HostObject for Axes {
    fn class(&self) -> (&'static str, &'static str) {
        (self.0.library(), "Axes")
    }
}

fn object(chart: &Rc<dyn ChartOwner>, id: u32) -> Value {
    Object::new(ChartPart::new(chart, PartOf::Plain(Part::Axis(id)))).into()
}

/// The axis that a macro names by `XlAxisType` and `XlAxisGroup`.
pub(super) fn named(chart: &Rc<dyn ChartOwner>, kind: i32, group: i32) -> Outcome {
    let space = chart.space()?;
    let id = axis_of(&space, kind, group == 2).filter(|id| space.axis(*id).is_some_and(|axis| !axis.is_deleted));
    id.map(|id| object(chart, id)).ok_or_else(|| failed("Method 'Axes' of object '_Chart' failed"))
}

/// The axis that a number of `MsoChartElementType` is about, and which of its choices it is.
fn element_axis(chart: &dyn ChartOwner, kind: i32, is_secondary: bool) -> Outcome<Option<u32>> {
    Ok(axis_of(&*chart.space()?, kind, is_secondary))
}

/// Shows or hides the title of an axis for `SetElement`.
pub(super) fn show_title(chart: &dyn ChartOwner, element: i32) -> Outcome<()> {
    let (kind, is_secondary, first) = match element {
        300..=305 => (1, false, 300),
        306..=311 => (2, false, 306),
        312..=317 => (1, true, 312),
        318..=323 => (2, true, 318),
        _ => (3, false, 324),
    };
    let Some(id) = element_axis(chart, kind, is_secondary)? else { return Ok(()) };
    let is_shown = element != first;
    // Turned, upright with letters below each other, or level.
    let turn = match (element - first, kind) {
        (3, 1 | 2) | (1, 3) => Some(("-5400000", "horz")),
        (4, 1 | 2) | (2, 3) => Some(("0", "wordArtVert")),
        (5, 1 | 2) | (3, 3) => Some(("0", "horz")),
        _ => None,
    };
    chart
        .edit(&mut |editor, space| {
            if !is_shown {
                return editor.delete(Part::AxisTitle(id));
            }
            if space.axis(id).is_some_and(|axis| axis.title.is_none()) {
                editor.set_title(Part::AxisTitle(id), Some("Axis Title"));
            }
            if let Some((turn, direction)) = turn {
                editor.change_element(Part::AxisTitle(id), |title| {
                    title.visit_mut(&mut |element| {
                        if element.local == "bodyPr" {
                            element.set_attr(ferroui_openxml::Ns::NONE, "rot", turn);
                            element.set_attr(ferroui_openxml::Ns::NONE, "vert", direction);
                        }
                    });
                });
            }
            true
        })
        .map(drop)
}

/// Shows or hides gridlines for `SetElement`.
pub(super) fn show_grid(chart: &dyn ChartOwner, element: i32) -> Outcome<()> {
    let (kind, is_secondary, first) = match element {
        328..=331 => (2, false, 328),
        332..=335 => (1, false, 332),
        336..=339 => (2, true, 336),
        340..=343 => (1, true, 340),
        _ => (3, false, 344),
    };
    let Some(id) = element_axis(chart, kind, is_secondary)? else { return Ok(()) };
    let (minor, major) = match element - first {
        0 => (false, false),
        1 => (true, false),
        2 => (false, true),
        _ => (true, true),
    };
    chart.edit(&mut |editor, _| editor.set_grid(id, true, major) & editor.set_grid(id, false, minor)).map(drop)
}

/// Shows or hides an axis, or says how it goes, for `SetElement`.
pub(super) fn show_axis(chart: &dyn ChartOwner, element: i32) -> Outcome<()> {
    enum Choice {
        Hide,
        Show,
        NoLabels,
        Reverse,
        Unit(&'static str),
        Logarithmic,
    }
    use Choice::{Hide, Logarithmic, NoLabels, Reverse, Show, Unit};
    let (kind, is_secondary, choice) = match element {
        348 => (1, false, Hide),
        349 => (1, false, Show),
        350 => (1, false, NoLabels),
        351 => (1, false, Reverse),
        352 => (2, false, Hide),
        353 => (2, false, Show),
        354 => (2, false, Unit("thousands")),
        355 => (2, false, Unit("millions")),
        356 => (2, false, Unit("billions")),
        357 => (2, false, Logarithmic),
        358 => (1, true, Hide),
        359 => (1, true, Show),
        360 => (1, true, NoLabels),
        361 => (1, true, Reverse),
        362 => (2, true, Hide),
        363 => (2, true, Show),
        364 => (2, true, Unit("thousands")),
        365 => (2, true, Unit("millions")),
        366 => (2, true, Unit("billions")),
        367 => (2, true, Logarithmic),
        368 => (3, false, Hide),
        369 => (3, false, Show),
        370 => (3, false, NoLabels),
        371 => (3, false, Reverse),
        372 => (1, false, Unit("thousands")),
        373 => (1, false, Unit("millions")),
        374 => (1, false, Unit("billions")),
        375 => (1, false, Logarithmic),
        376 => (1, true, Unit("thousands")),
        377 => (1, true, Unit("millions")),
        378 => (1, true, Unit("billions")),
        _ => (1, true, Logarithmic),
    };
    let Some(id) = element_axis(chart, kind, is_secondary)? else { return Ok(()) };
    chart
        .edit(&mut |editor, space| {
            let Some(axis) = space.axis(id) else { return false };
            editor.set_axis_shown(id, !matches!(choice, Hide));
            match choice {
                Hide | Show => {}
                NoLabels => {
                    editor.set_marks(id, AxisMarks { labels: TickLabels::None, ..marks_of(axis) });
                }
                Reverse => {
                    editor.set_scale(id, &AxisScale { is_reversed: true, ..scale_of(axis) });
                }
                Unit(name) => {
                    editor.set_display_unit(id, Some(AxisUnit::Named(name)), true);
                }
                Logarithmic => {
                    editor.set_scale(id, &AxisScale { log_base: Some(10.0), ..scale_of(axis) });
                }
            }
            true
        })
        .map(drop)
}

fn marks_of(axis: &Axis) -> AxisMarks {
    AxisMarks { major: axis.major_tick, minor: axis.minor_tick, labels: axis.tick_labels }
}

fn scale_of(axis: &Axis) -> AxisScale {
    AxisScale {
        minimum: axis.minimum,
        maximum: axis.maximum,
        major_unit: axis.major_unit,
        minor_unit: axis.minor_unit,
        log_base: axis.log_base,
        is_reversed: axis.is_reversed,
    }
}

/// Takes the labels of an axis away, for `TickLabels.Delete`.
pub(super) fn hide_labels(part: &ChartPart, id: u32) -> Outcome<bool> {
    part.edit(|editor, space, _| {
        space.axis(id).is_some_and(|axis| editor.set_marks(id, AxisMarks { labels: TickLabels::None, ..marks_of(axis) }))
    })
}

impl ChartPart {
    fn axis_id(&self) -> Outcome<u32> {
        match self.of {
            PartOf::Plain(Part::Axis(id) | Part::MajorGrid(id) | Part::MinorGrid(id)) | PartOf::TickLabels(id) => Ok(id),
            _ => Err(Fault::error(438)),
        }
    }

    fn axis(&self) -> Outcome<Axis> {
        let id = self.axis_id()?;
        self.space()?.axis(id).cloned().ok_or_else(|| failed("The specified axis is gone."))
    }

    /// The numbers of the axis, with those that it finds itself.
    fn numbers(&self) -> Outcome<AxisNumbers> {
        let (space, id) = (self.space()?, self.axis_id()?);
        let size = self.chart.size()?;
        let area = super::area_of(&*self.chart, Part::PlotArea, true).unwrap_or_default();
        let is_level = space.axis(id).is_some_and(|axis| axis.position.is_horizontal());
        let length = if is_level { area.width.min(size.0) } else { area.height.min(size.1) };
        // From points to pixels.
        space.axis_numbers(id, length * 96.0 / 72.0).ok_or_else(|| failed("This axis has no scale with numbers."))
    }

    fn change_scale(&self, what: &str, change: impl Fn(&mut AxisScale)) -> Outcome<()> {
        let (id, mut scale) = (self.axis_id()?, scale_of(&self.axis()?));
        change(&mut scale);
        self.set(what, |editor, _, _| editor.set_scale(id, &scale))
    }

    fn change_marks(&self, what: &str, change: impl Fn(&mut AxisMarks)) -> Outcome<()> {
        let (id, mut marks) = (self.axis_id()?, marks_of(&self.axis()?));
        change(&mut marks);
        self.set(what, |editor, _, _| editor.set_marks(id, marks))
    }

    fn set_axis_child(&self, name: &str, value: Option<&str>) -> Outcome<()> {
        self.set(name, |editor, _, part| editor.change_element(part, |axis| set_value(axis, name, value)))
    }

    fn is_primary(&self) -> Outcome<(i32, bool)> {
        let (space, id) = (self.space()?, self.axis_id()?);
        let all = [(1, false), (2, false), (3, false), (1, true), (2, true)];
        let found = all.into_iter().find(|(kind, is_secondary)| axis_of(&space, *kind, *is_secondary) == Some(id));
        Ok(found.map_or((1, true), |(kind, is_secondary)| (kind, !is_secondary)))
    }
}

pub(super) fn add(library: &mut Library) {
    library.class::<Axes>("Axes", |class| {
        fn all(this: &Axes) -> Outcome<Vec<Value>> {
            let space = this.0.space()?;
            let shown = space.chart.plot.axes.iter().filter(|axis| !axis.is_deleted);
            Ok(shown.map(|axis| object(&this.0, axis.id)).collect())
        }
        class
            .get("Application As Object", |_, this| Ok(this.0.application().into()))
            .get("Parent As Object", |_, this| Ok(this.0.object().into()))
            .get("Count As Long", |_, this| Ok(Value::Long(all(this)?.len() as i32)))
            .function("Item(Type As XlAxisType, [AxisGroup As Long = 1]) As Axis", |call, this| {
                named(&this.0, call.long(0)?, call.long_or(1, 1)?)
            })
            .is_default()
            .items(|_, this| Ok(listed(all(this)?)));
    });
    library.class::<ChartPart>("Axis", |class| {
        add_common(class);
        add_delete(class);
        add_place(class, false);
        add_scale(class);
        add_rest(class);
    });
    library.class::<ChartPart>("AxisTitle", |class| {
        add_common(class);
        add_delete(class);
        add_text(class);
        add_place(class, false);
        class.get("Name As String", |_, _| Ok(Value::text("Axis Title")));
    });
    library.class::<ChartPart>("ChartTitle", |class| {
        add_common(class);
        add_delete(class);
        add_text(class);
        add_place(class, false);
        class.get("Name As String", |_, _| Ok(Value::text("Title")));
    });
    library.class::<ChartPart>("DisplayUnitLabel", |class| {
        add_common(class);
        add_delete(class);
        add_text(class);
        add_place(class, false);
        class.get("Name As String", |_, _| Ok(Value::text("Display Unit Label")));
    });
    library.class::<ChartPart>("Gridlines", |class| {
        add_common(class);
        add_delete(class);
        class.get("Name As String", |_, this| {
            let (kind, _) = this.is_primary()?;
            Ok(Value::text(format!("{} Axis Gridlines", if kind == 1 { "Category" } else { "Value" })))
        });
    });
    library.class::<ChartPart>("TickLabels", |class| {
        add_common(class);
        add_delete(class);
        add_font(class);
        add_orientation(class);
        fn code(this: &ChartPart) -> Outcome {
            let axis = this.axis()?;
            let linked = || {
                // The numbers of the first series have the format of the cells.
                let space = this.space().ok()?;
                let (_, series) = space.series().next()?;
                series.values.format.clone()
            };
            let code = if axis.is_format_linked { linked().or(axis.number_format) } else { axis.number_format };
            Ok(Value::text(code.as_deref().unwrap_or("General")))
        }
        fn set_code(this: &ChartPart, code: Option<&str>) -> Outcome<()> {
            this.set("NumberFormat", |editor, _, part| editor.set_number_format(part, code))
        }
        class
            .get("Name As String", |_, _| Ok(Value::text("Tick Labels")))
            .get("NumberFormat As String", |_, this| code(this))
            .set("NumberFormat(Value As String)", |call, this| set_code(this, Some(&call.string(0)?)))
            .get("NumberFormatLocal As Variant", |_, this| code(this))
            .set("NumberFormatLocal(Value As Variant)", |call, this| set_code(this, Some(&call.string(0)?)))
            .get("NumberFormatLinked As Boolean", |_, this| Ok(Value::Boolean(this.axis()?.is_format_linked)))
            .set("NumberFormatLinked(Value As Boolean)", |call, this| if call.flag(0)? { set_code(this, None) } else { Ok(()) })
            .get("Offset As Long", |_, this| Ok(Value::Long(this.axis()?.label_offset as i32)))
            .set("Offset(Value As Long)", |call, this| {
                let (id, skip, offset) = (this.axis_id()?, this.axis()?.label_skip, f64::from(call.long(0)?));
                this.set("Offset", |editor, _, _| editor.set_category_labels(id, skip, offset))
            })
            .get("MultiLevel As Boolean", |_, this| Ok(Value::Boolean(!this.axis()?.has_one_level)))
            .set("MultiLevel(Value As Boolean)", |call, this| {
                this.set_axis_child("noMultiLvlLbl", Some(if call.flag(0)? { "0" } else { "1" }))
            })
            .get("Depth As Long", |_, this| {
                let space = this.space()?;
                let categories = space.series().find_map(|(_, series)| series.categories.clone());
                Ok(Value::Long(match categories {
                    Some(ferroui_openxml_charts::model::Categories::Texts(texts)) => texts.levels.len().max(1) as i32,
                    _ => 1,
                }))
            })
            .get("Alignment As Long", |_, _| Ok(Value::Long(-4108)))
            .set("Alignment(Value As Long)", |_, _| Ok(()))
            .get("ReadingOrder As Long", |_, _| Ok(Value::Long(-5002)))
            .set("ReadingOrder(Value As Long)", |_, _| Ok(()));
    });
}

/// The numbers of an axis: where it begins and ends, and how far its marks are apart.
fn add_scale(class: &mut ferroui_visualbasic_runtime::ClassBuilder<'_, ChartPart>) {
    type Number = (&'static str, fn(&AxisNumbers) -> f64, fn(&mut AxisScale) -> &mut Option<f64>);
    const NUMBERS: [Number; 4] = [
        ("MinimumScale", |own| own.minimum, |scale| &mut scale.minimum),
        ("MaximumScale", |own| own.maximum, |scale| &mut scale.maximum),
        ("MajorUnit", |own| own.major_unit, |scale| &mut scale.major_unit),
        ("MinorUnit", |own| own.minor_unit, |scale| &mut scale.minor_unit),
    ];
    for (name, read, field) in NUMBERS {
        class.member(CallKind::Get, format!("{name} As Double"), move |call| {
            let this = this(call)?;
            match *field(&mut scale_of(&this.axis()?)) {
                Some(number) => Ok(Value::Double(number)),
                None => Ok(Value::Double(read(&this.numbers()?))),
            }
        });
        class.member(CallKind::Let, format!("{name}(Value As Double)"), move |call| {
            let value = call.number(0)?;
            this(call)?.change_scale(name, |scale| *field(scale) = Some(value)).map(|()| Value::Empty)
        });
        class.member(CallKind::Get, format!("{name}IsAuto As Boolean"), move |call| {
            Ok(Value::Boolean(field(&mut scale_of(&this(call)?.axis()?)).is_none()))
        });
        class.member(CallKind::Let, format!("{name}IsAuto(Value As Boolean)"), move |call| {
            let is_automatic = call.flag(0)?;
            let this = this(call)?;
            // The number that the axis has now stays where it is no longer to be found.
            let known = read(&this.numbers()?);
            this.change_scale(name, |scale| {
                let own = field(scale);
                *own = if is_automatic { None } else { own.or(Some(known)) };
            })?;
            Ok(Value::Empty)
        });
    }
    const LOGARITHMIC: i32 = -4133;
    class
        .get("ScaleType As XlScaleType", |_, this| {
            Ok(Value::Long(if this.axis()?.log_base.is_some() { LOGARITHMIC } else { -4132 }))
        })
        .set("ScaleType(Value As XlScaleType)", |call, this| {
            let is_logarithmic = call.long(0)? == LOGARITHMIC;
            this.change_scale("ScaleType", |scale| {
                scale.log_base = is_logarithmic.then(|| scale.log_base.unwrap_or(10.0));
            })
        })
        .get("LogBase As Double", |_, this| Ok(Value::Double(this.axis()?.log_base.unwrap_or(10.0))))
        .set("LogBase(Value As Double)", |call, this| {
            let base = call.number(0)?;
            this.change_scale("LogBase", |scale| scale.log_base = Some(base))
        })
        .get("ReversePlotOrder As Boolean", |_, this| Ok(Value::Boolean(this.axis()?.is_reversed)))
        .set("ReversePlotOrder(Value As Boolean)", |call, this| {
            let is_reversed = call.flag(0)?;
            this.change_scale("ReversePlotOrder", |scale| scale.is_reversed = is_reversed)
        });
}

/// The marks, the title and the gridlines of an axis, and what categories and dates have.
fn add_rest(class: &mut ferroui_visualbasic_runtime::ClassBuilder<'_, ChartPart>) {
    class
        .get("Name As String", |_, this| {
            let (kind, is_primary) = this.is_primary()?;
            let kind = ["Category", "Value", "Series"][(kind - 1).clamp(0, 2) as usize];
            Ok(Value::text(format!("{}{kind} Axis", if is_primary { "" } else { "Secondary " })))
        })
        .get("Type As XlAxisType", |_, this| Ok(Value::Long(this.is_primary()?.0)))
        .get("AxisGroup As XlAxisGroup", |_, this| Ok(Value::Long(if this.is_primary()?.1 { 1 } else { 2 })))
        .get("HasTitle As Boolean", |_, this| Ok(Value::Boolean(this.axis()?.title.is_some())))
        .set("HasTitle(Value As Boolean)", |call, this| {
            let (is_shown, was_shown, id) = (call.flag(0)?, this.axis()?.title.is_some(), this.axis_id()?);
            if is_shown != was_shown {
                this.edit(|editor, _, _| match is_shown {
                    true => editor.set_title(Part::AxisTitle(id), Some("Axis Title")),
                    false => editor.delete(Part::AxisTitle(id)),
                })?;
            }
            Ok(())
        })
        .get("AxisTitle As AxisTitle", |_, this| {
            this.axis()?.title.ok_or_else(|| failed("Unable to get the AxisTitle property of the Axis class"))?;
            Ok(this.object(PartOf::Plain(Part::AxisTitle(this.axis_id()?))))
        })
        .get("TickLabels As TickLabels", |_, this| Ok(this.object(PartOf::TickLabels(this.axis_id()?))))
        .get("MajorTickMark As XlTickMark", |_, this| Ok(kinds::number(&kinds::TICKS, &this.axis()?.major_tick)))
        .set("MajorTickMark(Value As XlTickMark)", |call, this| {
            let mark = kinds::of_number(&kinds::TICKS, call.long(0)?)?;
            this.change_marks("MajorTickMark", |marks| marks.major = mark)
        })
        .get("MinorTickMark As XlTickMark", |_, this| Ok(kinds::number(&kinds::TICKS, &this.axis()?.minor_tick)))
        .set("MinorTickMark(Value As XlTickMark)", |call, this| {
            let mark = kinds::of_number(&kinds::TICKS, call.long(0)?)?;
            this.change_marks("MinorTickMark", |marks| marks.minor = mark)
        })
        .get("TickLabelPosition As XlTickLabelPosition", |_, this| {
            Ok(kinds::number(&kinds::TICK_LABELS, &this.axis()?.tick_labels))
        })
        .set("TickLabelPosition(Value As XlTickLabelPosition)", |call, this| {
            let labels = kinds::of_number(&kinds::TICK_LABELS, call.long(0)?)?;
            this.change_marks("TickLabelPosition", |marks| marks.labels = labels)
        })
        .get("TickLabelSpacing As Long", |_, this| Ok(Value::Long(this.axis()?.label_skip.unwrap_or(1) as i32)))
        .set("TickLabelSpacing(Value As Long)", |call, this| {
            this.set_axis_child("tickLblSkip", Some(&call.long(0)?.clamp(1, 31_999).to_string()))
        })
        .get("TickLabelSpacingIsAuto As Boolean", |_, this| Ok(Value::Boolean(this.axis()?.label_skip.is_none())))
        .set("TickLabelSpacingIsAuto(Value As Boolean)", |call, this| {
            let skip = this.axis()?.label_skip.unwrap_or(1).to_string();
            this.set_axis_child("tickLblSkip", if call.flag(0)? { None } else { Some(&skip) })
        })
        .get("TickMarkSpacing As Long", |_, this| Ok(Value::Long(this.axis()?.mark_skip.unwrap_or(1) as i32)))
        .set("TickMarkSpacing(Value As Long)", |call, this| {
            this.set_axis_child("tickMarkSkip", Some(&call.long(0)?.clamp(1, 31_999).to_string()))
        })
        .get("AxisBetweenCategories As Boolean", |_, this| {
            let (space, axis) = (this.space()?, this.axis()?);
            // The other axis says it.
            Ok(Value::Boolean(!space.axis(axis.crosses_axis).is_some_and(|other| other.crosses_in_category)))
        })
        .set("AxisBetweenCategories(Value As Boolean)", |call, this| {
            let (is_between, other) = (call.flag(0)?, this.axis()?.crosses_axis);
            this.set("AxisBetweenCategories", |editor, _, _| {
                editor.change_element(Part::Axis(other), |axis| {
                    set_value(axis, "crossBetween", Some(if is_between { "between" } else { "midCat" }));
                })
            })
        })
        .get("CategoryNames As Variant", |_, this| {
            let space = this.space()?;
            let mut data = Vec::new();
            this.chart.with_data(&mut |source| data = ferroui_openxml_charts::edit::data_of(&space, source))?;
            let names = data.into_iter().find_map(|series| series.categories);
            Ok(super::values_of(&names.map(|names| names.cells.cells).unwrap_or_default()))
        })
        .set("CategoryNames(Value)", |call, this| {
            let value = call.argument(0).clone();
            let names = super::data_of_value(&*this.chart, call.machine, &value, false)?;
            super::series::change_data(&*this.chart, |data| {
                data.iter_mut().for_each(|series| series.categories = Some(names.clone()));
            })
        });
    // The other axis says where this one is crossed: for macros it belongs to the one that is crossed.
    const AUTOMATIC: i32 = -4105;
    const CUSTOM: i32 = -4114;
    class
        .get("Crosses As XlAxisCrosses", |_, this| {
            let (space, axis) = (this.space()?, this.axis()?);
            let crossing = space.axis(axis.crosses_axis).map_or(Crossing::Automatic, |other| other.crossing);
            Ok(Value::Long(match crossing {
                Crossing::Automatic => AUTOMATIC,
                Crossing::Minimum => 4,
                Crossing::Maximum => 2,
                Crossing::At(_) => CUSTOM,
            }))
        })
        .set("Crosses(Value As XlAxisCrosses)", |call, this| {
            let crossing = match call.long(0)? {
                AUTOMATIC => Crossing::Automatic,
                2 => Crossing::Maximum,
                4 => Crossing::Minimum,
                CUSTOM => return Ok(()),
                _ => return Err(unable("Crosses", "Axis")),
            };
            let own = this.axis()?.id;
            this.set("Crosses", |editor, _, _| editor.set_crossing(own, crossing))
        })
        .get("CrossesAt As Double", |_, this| {
            let (space, axis) = (this.space()?, this.axis()?);
            Ok(Value::Double(match space.axis(axis.crosses_axis).map(|other| other.crossing) {
                Some(Crossing::At(at)) => at,
                Some(Crossing::Minimum) => this.numbers().map_or(1.0, |own| own.minimum),
                Some(Crossing::Maximum) => this.numbers().map_or(1.0, |own| own.maximum),
                _ => this.numbers().map_or(1.0, |own| own.minimum.max(0.0)),
            }))
        })
        .set("CrossesAt(Value As Double)", |call, this| {
            let (at, own) = (call.number(0)?, this.axis()?.id);
            this.set("CrossesAt", |editor, _, _| editor.set_crossing(own, Crossing::At(at)))
        })
        .get("CategoryType As XlCategoryType", |_, this| {
            let axis = this.axis()?;
            Ok(Value::Long(match axis.kind {
                _ if axis.is_automatic => AUTOMATIC,
                AxisKind::Date => 3,
                _ => 2,
            }))
        })
        .set("CategoryType(Value As XlCategoryType)", |call, this| {
            let (name, is_automatic) = match call.long(0)? {
                AUTOMATIC => (None, "1"),
                2 => (Some("catAx"), "0"),
                3 => (Some("dateAx"), "0"),
                _ => return Err(unable("CategoryType", "Axis")),
            };
            this.set("CategoryType", |editor, _, part| {
                editor.change_element(part, |axis| {
                    if let Some(name) = name.filter(|_| matches!(&*axis.local, "catAx" | "dateAx")) {
                        axis.local = name.into();
                        if name == "catAx" {
                            for gone in ["baseTimeUnit", "majorUnit", "majorTimeUnit", "minorUnit", "minorTimeUnit"] {
                                set_value(axis, gone, None);
                            }
                        } else {
                            for gone in ["lblAlgn", "tickLblSkip", "tickMarkSkip", "noMultiLvlLbl"] {
                                set_value(axis, gone, None);
                            }
                        }
                    }
                    set_value(axis, "auto", Some(is_automatic));
                })
            })
        });
    type Time = (&'static str, &'static str, fn(&Axis) -> Option<ferroui_openxml_charts::model::TimeUnit>);
    const TIMES: [Time; 3] = [
        ("BaseUnit", "baseTimeUnit", |axis| axis.base_time),
        ("MajorUnitScale", "majorTimeUnit", |axis| axis.major_time),
        ("MinorUnitScale", "minorTimeUnit", |axis| axis.minor_time),
    ];
    for (name, element, read) in TIMES {
        class.member(CallKind::Get, format!("{name} As XlTimeUnit"), move |call| {
            let unit = read(&this(call)?.axis()?).unwrap_or(ferroui_openxml_charts::model::TimeUnit::Days);
            Ok(kinds::number(&kinds::TIMES, &unit))
        });
        class.member(CallKind::Let, format!("{name}(Value As XlTimeUnit)"), move |call| {
            let unit = kinds::of_number(&kinds::TIMES, call.long(0)?)?;
            this(call)?.set_axis_child(element, Some(unit.name())).map(|()| Value::Empty)
        });
    }
    class.get("BaseUnitIsAuto As Boolean", |_, this| Ok(Value::Boolean(this.axis()?.base_time.is_none()))).set(
        "BaseUnitIsAuto(Value As Boolean)",
        |call, this| {
            if call.flag(0)? {
                this.set_axis_child("baseTimeUnit", None)
            } else {
                Ok(())
            }
        },
    );
    for (has, name, is_major) in [("HasMajorGridlines", "MajorGridlines", true), ("HasMinorGridlines", "MinorGridlines", false)] {
        let is_there = move |axis: &Axis| if is_major { axis.major_grid.is_some() } else { axis.minor_grid.is_some() };
        class.member(CallKind::Get, format!("{has} As Boolean"), move |call| Ok(Value::Boolean(is_there(&this(call)?.axis()?))));
        class.member(CallKind::Let, format!("{has}(Value As Boolean)"), move |call| {
            let is_shown = call.flag(0)?;
            let this = this(call)?;
            let id = this.axis_id()?;
            this.set(has, |editor, _, _| editor.set_grid(id, is_major, is_shown)).map(|()| Value::Empty)
        });
        class.member(CallKind::Get, format!("{name} As Gridlines"), move |call| {
            let this = this(call)?;
            let id = this.axis_id()?;
            if !is_there(&this.axis()?) {
                return Err(failed(format!("Unable to get the {name} property of the Axis class")));
            }
            Ok(this.object(PartOf::Plain(if is_major { Part::MajorGrid(id) } else { Part::MinorGrid(id) })))
        });
    }
    add_units(class);
}

/// `DisplayUnit` and its label.
fn add_units(class: &mut ferroui_visualbasic_runtime::ClassBuilder<'_, ChartPart>) {
    const NONE: i32 = -4142;
    const CUSTOM: i32 = -4114;
    fn set_unit(this: &ChartPart, unit: Option<AxisUnit>, has_label: bool) -> Outcome<()> {
        let id = this.axis_id()?;
        this.set("DisplayUnit", |editor, _, _| editor.set_display_unit(id, unit, has_label))
    }
    fn unit_of(axis: &Axis) -> Option<AxisUnit> {
        let unit = axis.display_unit.as_ref()?;
        Some(match DISPLAY_UNITS.iter().find(|known| known.1 == unit.divisor) {
            Some(known) => AxisUnit::Named(known.0),
            None => AxisUnit::Custom(unit.divisor),
        })
    }
    class
        .get("DisplayUnit As XlDisplayUnit", |_, this| {
            Ok(Value::Long(match unit_of(&this.axis()?) {
                None => NONE,
                Some(AxisUnit::Named(name)) => kinds::UNITS.iter().find(|unit| unit.0 == name).map_or(CUSTOM, |unit| unit.1),
                Some(AxisUnit::Custom(_)) => CUSTOM,
            }))
        })
        .set("DisplayUnit(Value As XlDisplayUnit)", |call, this| {
            let unit = match call.long(0)? {
                NONE => None,
                number => Some(AxisUnit::Named(kinds::of_number(&kinds::UNITS, number)?)),
            };
            set_unit(this, unit, true)
        })
        .get("DisplayUnitCustom As Double", |_, this| {
            Ok(Value::Double(this.axis()?.display_unit.map_or(1.0, |unit| unit.divisor)))
        })
        .set("DisplayUnitCustom(Value As Double)", |call, this| set_unit(this, Some(AxisUnit::Custom(call.number(0)?)), true))
        .get("HasDisplayUnitLabel As Boolean", |_, this| {
            Ok(Value::Boolean(this.axis()?.display_unit.is_some_and(|unit| unit.label.is_some())))
        })
        .set("HasDisplayUnitLabel(Value As Boolean)", |call, this| {
            let (is_shown, unit) = (call.flag(0)?, unit_of(&this.axis()?));
            if unit.is_none() {
                return Err(unable("HasDisplayUnitLabel", "Axis"));
            }
            set_unit(this, unit, is_shown)
        })
        .get("DisplayUnitLabel As DisplayUnitLabel", |_, this| {
            let label = this.axis()?.display_unit.and_then(|unit| unit.label);
            label.ok_or_else(|| failed("Unable to get the DisplayUnitLabel property of the Axis class"))?;
            Ok(this.object(PartOf::Plain(Part::AxisUnit(this.axis_id()?))))
        });
}
